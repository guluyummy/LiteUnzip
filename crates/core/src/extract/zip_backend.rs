use super::*;

pub(super) struct Zip {
    entries: Vec<OwnedZipFileEntry>,
    start: u64,
}
impl Zip {
    pub(super) fn open(
        mut reader: &mut BufReader<ArchiveReader>,
        options: &ExtractOptions<'_>,
        check: &mut Check<'_>,
    ) -> Result<(Self, Listing)> {
        let mut archive = ZipIterable::try_new(&mut reader, Default::default())?;
        ensure!(archive.len() <= options.max_entries, "ZIP 条目过多");
        let central = archive.files()?.reader_mut();
        let start = central.stream_position()?;
        ensure!(
            central
                .get_ref()
                .len()?
                .checked_sub(start)
                .is_some_and(|n| n <= 64 << 20),
            "中央目录越界或超过 64 MiB"
        );
        let mut entries = Vec::new();
        for entry in archive.files()? {
            check(0, 0)?;
            entries.push(OwnedZipFileEntry::from(entry?));
        }
        check(0, 0)?;
        reader.rewind()?;
        let listing = list_names_with_encoding(&mut reader, options.encoding)?;
        ensure!(entries.len() == listing.names.len(), "ZIP 条目数量不一致");

        Ok((Self { entries, start }, listing))
    }
    pub(super) fn validate(
        &self,
        i: usize,
        name: &str,
        mut reader: &mut BufReader<ArchiveReader>,
    ) -> Result<()> {
        let entry = &self.entries[i];
        let start = self.start;
        let metadata = entry.get_metadata();
        let aes = metadata.aes_settings();
        ensure!(aes.is_none() || entry.encrypted(), "AES 加密标志不一致");
        let overhead = if entry.encrypted() {
            // ZipCrypto has a 12-byte header. AES uses salt, a 2-byte
            // password verifier and a 10-byte authentication code.
            aes.map_or(12, |(mode, _)| mode.salt_length() as u64 + 2 + 10)
        } else {
            0
        };
        let payload = entry
            .compressed_size()
            .checked_sub(overhead)
            .context("加密条目长度不足")?;
        match entry.compression() {
            CompressionMethod::Stored => {
                ensure!(entry.size() == payload, "Stored 长度不一致")
            }
            CompressionMethod::Deflated => (),
            _ => anyhow::bail!("不支持的压缩方式 {name:?}"),
        }
        // Validate the local header without opening an AES decryptor.
        ensure!(
            metadata
                .data_start(&mut reader)?
                .checked_add(entry.compressed_size())
                .is_some_and(|end| end <= start),
            "数据越界 {name:?}"
        );

        Ok(())
    }
    pub(super) fn entry(&self, i: usize, name: &str) -> Metadata {
        let entry = &self.entries[i];
        let attributes = entry.external_attributes();
        let symlink = entry.is_symlink();
        let unix_mode = attributes >> 16;
        let directory = !symlink
            && (name.ends_with('/')
                || attributes & 0x10 != 0
                || (unix_mode & 0o170000) == 0o040000);
        let executable = !directory && !symlink && (unix_mode & 0o111) != 0;
        Metadata {
            size: entry.size(),
            encrypted: entry.encrypted(),
            directory,
            executable,
            symlink,
            symlink_target: None,
            attributes,
            dangerous: false,
        }
    }

    pub(super) fn read_symlink_target(
        &self,
        i: usize,
        reader: &mut BufReader<ArchiveReader>,
    ) -> Result<Option<String>> {
        let entry = &self.entries[i];
        if !entry.is_symlink() || entry.encrypted() {
            return Ok(None);
        }
        ensure!(entry.size() <= 4096, "符号链接目标过长");
        let settings = ZipReadOptions::new().enforce_header_consistency(false);
        let body = entry
            .as_ref()
            .with_reader(&mut *reader, settings)
            .context("读取 ZIP 符号链接失败")?;
        let mut buf = Vec::with_capacity(entry.size() as usize);
        body.take(4097).read_to_end(&mut buf)?;
        ensure!(buf.len() as u64 == entry.size(), "符号链接长度不符");
        let target = String::from_utf8(buf).context("符号链接目标不是有效的 UTF-8")?;
        Ok(Some(target))
    }
    pub(super) fn stream(
        self,
        reader: &mut BufReader<ArchiveReader>,
        options: &ExtractOptions<'_>,
        items: &[Item],
        mut consume: impl FnMut(usize, &mut dyn Read) -> Result<()>,
    ) -> Result<()> {
        for (i, entry) in self.entries.into_iter().enumerate() {
            if items[i].output.is_none() {
                continue;
            }
            let encrypted = entry.encrypted();
            let read_error = || {
                if encrypted {
                    "密码错误或加密数据损坏"
                } else {
                    "读取 ZIP 条目失败"
                }
            };
            let settings = ZipReadOptions::new()
                .password(options.password)
                .enforce_header_consistency(encrypted);
            let mut body = entry
                .as_ref()
                .with_reader(&mut *reader, settings)
                .with_context(read_error)?;

            consume(i, &mut body)?;
        }
        Ok(())
    }
}
