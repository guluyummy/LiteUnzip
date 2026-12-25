use super::*;

const MEMORY_KIB: usize = 128 * 1024;

pub(super) struct Seven {
    selected: Vec<bool>,
    archive: Archive,
    password: Password,
}

pub(crate) fn list_seven(
    reader: &mut BufReader<ArchiveReader>,
    encoding: Option<&str>,
) -> Result<Listing> {
    let options = ExtractOptions {
        encoding,
        ..Default::default()
    };
    Ok(Seven::open(reader, &options)?.1)
}

impl Seven {
    pub(super) fn open(
        reader: &mut BufReader<ArchiveReader>,
        options: &ExtractOptions<'_>,
    ) -> Result<(Self, Listing)> {
        ensure!(
            options.encoding.is_none(),
            "7z 使用原生 Unicode 文件名，不适用 --encoding"
        );
        let password = Password::new(
            std::str::from_utf8(options.password.unwrap_or_default())
                .context("7z 密码必须是 UTF-8")?,
        );
        let archive = Archive::read_with_memory_limit(reader, &password, MEMORY_KIB).map_err(
            |err| match err {
                sevenz_rust2::Error::PasswordRequired => {
                    anyhow::Error::new(crate::HeaderPasswordRequired)
                }
                _ => anyhow::anyhow!(err).context("读取 7z 文件头失败，密码错误或文件损坏"),
            },
        )?;
        ensure!(archive.files.len() <= options.max_entries, "7z 条目过多");
        let listing = Listing {
            encoding: "UTF-16LE",
            ambiguous: vec![],
            names: archive
                .files
                .iter()
                .map(|entry| entry.name.clone())
                .collect(),
        };
        Ok((
            Self {
                selected: vec![false; archive.blocks.len()],
                archive,
                password,
            },
            listing,
        ))
    }
    pub(super) fn entry(&self, i: usize) -> Metadata {
        let file = &self.archive.files[i];
        let attributes = file.windows_attributes;
        let unix_mode = attributes >> 16;
        let kind = unix_mode & 0o170000;
        Metadata {
            size: file.size,
            encrypted: file.has_stream && self.archive.is_file_encrypted(i),
            directory: file.is_directory,
            executable: !file.is_directory && (unix_mode & 0o111) != 0,
            symlink: false,
            symlink_target: None,
            attributes,
            dangerous: file.is_anti_item
                || (file.is_directory && file.has_stream)
                || (!file.is_directory && (file.name.ends_with('/') || attributes & 0x10 != 0))
                || (kind == 0o040000 && !file.is_directory)
                || (kind == 0o100000 && file.is_directory),
        }
    }
    // Only retained streams require a decoder. A selected solid block also
    // consumes its filtered streams, which count against the same byte limit.
    pub(super) fn select_blocks(&mut self, items: &[Item], mut remaining: u64) -> Result<()> {
        let map = &self.archive.stream_map.file_block_index;
        for (i, item) in items.iter().enumerate() {
            if item.output.is_some() && self.archive.files[i].has_stream {
                self.selected[map[i].context("7z 条目缺少数据块")?] = true;
            }
        }
        for (i, item) in items.iter().enumerate() {
            if item.output.is_none() && map[i].is_some_and(|b| self.selected[b]) {
                remaining = remaining
                    .checked_sub(item.size)
                    .context("7z 解码总量超过限制")?;
            }
        }
        Ok(())
    }

    pub(super) fn stream(
        self,
        reader: &mut BufReader<ArchiveReader>,
        mut consume: impl FnMut(usize, &mut dyn Read) -> Result<()>,
    ) -> Result<()> {
        // ArchiveReader visits unowned empty entries last. Walk by index instead,
        // decoding a whole block at once, including empty entries inside its span.
        let mut i = 0;
        while i < self.archive.files.len() {
            let Some(block) = self.archive.stream_map.file_block_index[i] else {
                ensure!(!self.archive.files[i].has_stream, "7z 条目缺少数据块");
                consume(i, &mut std::io::empty())?;
                i += 1;
                continue;
            };
            if !self.selected[block] {
                // Empty files and directories can be interleaved with skipped streams.
                if !self.archive.files[i].has_stream {
                    consume(i, &mut std::io::empty())?;
                }
                i += 1;
                continue;
            }
            let decoder = BlockDecoder::new_with_memory_limit(
                1,
                MEMORY_KIB,
                block,
                &self.archive,
                &self.password,
                reader,
            );
            let end = i + decoder.entry_count();
            ensure!(
                end > i && self.archive.stream_map.block_first_file_index[block] == i,
                "7z 数据块索引不一致"
            );
            let mut result = Ok(());
            decoder
                .for_each_entries(&mut |entry, body| {
                    result = consume(i, body);
                    debug_assert!(std::ptr::eq(entry, &self.archive.files[i]));
                    i += 1;
                    Ok(result.is_ok())
                })
                .context("7z 数据块解码失败，密码错误或数据损坏")?;
            result?;
            ensure!(i == end, "7z 条目数量不一致");
        }
        Ok(())
    }
}
