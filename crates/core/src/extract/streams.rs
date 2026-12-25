use super::*;
use ArchiveFormat::*;
use std::io::BufRead;
use xz2::stream::{CONCATENATED, Stream};

fn decoder(
    format: ArchiveFormat,
    input: &mut BufReader<ArchiveReader>,
) -> Result<Box<dyn Read + '_>> {
    Ok(match format {
        Tar => Box::new(input),
        Gz | TarGz => Box::new(flate2::bufread::MultiGzDecoder::new(input)),
        Bz2 | TarBz2 => Box::new(bzip2::bufread::MultiBzDecoder::new(input)),
        Xz | TarXz => Box::new(xz2::bufread::XzDecoder::new_stream(
            input,
            Stream::new_stream_decoder(128 << 20, CONCATENATED)?,
        )),
        _ => anyhow::bail!("未知压缩流"),
    })
}

fn valid_header(block: &[u8]) -> bool {
    let sum: u32 = block
        .iter()
        .enumerate()
        .map(|(i, b)| {
            if (148..156).contains(&i) {
                32
            } else {
                u32::from(*b)
            }
        })
        .sum();
    tar::Header::from_byte_slice(block).cksum().ok() == Some(sum)
}

pub(crate) fn detect(
    path: &Path,
    reader: &mut BufReader<ArchiveReader>,
) -> Result<Option<ArchiveFormat>> {
    let prefix = reader.fill_buf()?;
    let (plain, packed, extensions): (_, _, &[&str]) = if prefix.starts_with(b"\x1f\x8b") {
        (Gz, TarGz, &[".tgz", ".tar.gz", ".tar.gzip"])
    } else if prefix.starts_with(b"BZh") {
        (
            Bz2,
            TarBz2,
            &[".tbz", ".tbz2", ".tb2", ".tar.bz2", ".tar.bzip2"],
        )
    } else if prefix.starts_with(b"\xfd7zXZ\0") {
        (Xz, TarXz, &[".txz", ".tar.xz"])
    } else {
        return Ok(prefix
            .get(..512)
            .filter(|b| valid_header(b) || b.iter().all(|&v| v == 0))
            .map(|_| Tar));
    };
    let name = path
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .to_ascii_lowercase();
    if extensions.iter().any(|ext| name.ends_with(ext)) {
        return Ok(Some(packed));
    }
    let mut block = Vec::with_capacity(512);
    decoder(plain, reader)?.take(512).read_to_end(&mut block)?;
    reader.rewind()?;
    Ok(Some(if block.len() == 512 && valid_header(&block) {
        packed
    } else {
        plain
    }))
}

pub(super) fn stem(path: &Path, format: ArchiveFormat) -> Option<String> {
    let mut stem = path.file_stem()?.to_str()?;
    if matches!(format, TarGz | TarXz | TarBz2) && stem.to_ascii_lowercase().ends_with(".tar") {
        stem = &stem[..stem.len() - 4];
    }
    Some(stem.to_owned())
}

pub(crate) fn list(
    path: &Path,
    reader: &mut BufReader<ArchiveReader>,
    format: ArchiveFormat,
    encoding: Option<&str>,
) -> Result<Listing> {
    let options = ExtractOptions {
        encoding,
        ..Default::default()
    };
    Ok(Streams::open(path, reader, format, &options, &mut |_, _| Ok(()))?.1)
}

pub(super) struct Streams {
    format: ArchiveFormat,
    entries: Vec<(String, Metadata)>,
}

impl Streams {
    pub(super) fn open(
        path: &Path,
        reader: &mut BufReader<ArchiveReader>,
        format: ArchiveFormat,
        options: &ExtractOptions<'_>,
        check: &mut Check<'_>,
    ) -> Result<(Self, Listing)> {
        ensure!(options.encoding.is_none(), "压缩流不适用 --encoding");
        let mut entries = Vec::new();
        let mut input = decoder(format, reader)?;
        if matches!(format, Gz | Xz | Bz2) {
            ensure!(options.max_entries > 0, "条目过多");
            let name = stem(path, format).context("无效的压缩包文件名")?;
            checked_path(&name)?;
            let size = drain(&mut input, options.max_bytes, check)?;
            entries.push((name, metadata(size, false, false, None)));
        } else if format == Tar {
            drop(input);
            let file_len = reader.get_ref().len()?;
            walk_tar_seek(reader, file_len, options, check, |name, meta| {
                entries.push((name, meta));
                Ok(())
            })?;
        } else {
            walk(&mut input, options, |name, meta, body| {
                check(0, 0)?;
                ensure!(
                    drain(body, meta.size, check)? == meta.size,
                    "TAR 数据不完整"
                );
                entries.push((name, meta));
                Ok(())
            })?;
        }
        let listing = Listing {
            encoding: "UTF-8",
            ambiguous: vec![],
            names: entries.iter().map(|e| e.0.clone()).collect(),
        };
        Ok((Self { format, entries }, listing))
    }

    pub(super) fn entry(&self, i: usize) -> Metadata {
        self.entries[i].1.clone()
    }

    pub(super) fn stream(
        self,
        reader: &mut BufReader<ArchiveReader>,
        options: &ExtractOptions<'_>,
        mut consume: impl FnMut(usize, &mut dyn Read) -> Result<()>,
    ) -> Result<()> {
        reader.rewind()?;
        let mut input = decoder(self.format, reader)?;
        if matches!(self.format, Gz | Xz | Bz2) {
            return consume(0, &mut input);
        }
        let mut i = 0;
        walk(&mut input, options, |name, meta, body| {
            ensure!(
                self.entries.get(i) == Some(&(name, meta)),
                "TAR 条目发生变化"
            );
            consume(i, body)?;
            i += 1;
            Ok(())
        })?;
        ensure!(i == self.entries.len(), "TAR 条目数量不符");
        Ok(())
    }
}

fn metadata(
    size: u64,
    directory: bool,
    executable: bool,
    symlink_target: Option<String>,
) -> Metadata {
    Metadata {
        size,
        directory,
        executable,
        symlink: symlink_target.is_some(),
        symlink_target,
        attributes: 0,
        dangerous: false,
        encrypted: false,
    }
}

fn drain(input: &mut dyn Read, limit: u64, check: &mut Check<'_>) -> Result<u64> {
    let mut remaining = limit;
    let mut buf = vec![0; 256 * 1024];
    loop {
        check(0, 0)?;
        let n = input.read(&mut buf)?;
        if n == 0 {
            return Ok(limit - remaining);
        }
        remaining = remaining
            .checked_sub(n as u64)
            .context("解压总量超过限制")?;
    }
}

fn walk_tar_seek(
    reader: &mut BufReader<ArchiveReader>,
    file_len: u64,
    options: &ExtractOptions<'_>,
    check: &mut Check<'_>,
    mut visit: impl FnMut(String, Metadata) -> Result<()>,
) -> Result<()> {
    let mut budget = options.max_bytes;
    let mut count = 0;
    let mut extended = None;
    let mut extended_link = None;
    let mut pax_size = None;
    let mut pending = false;
    let mut block = [0; 512];
    loop {
        check(0, 0)?;
        reader.read_exact(&mut block).context("TAR 头不完整")?;
        if block == [0; 512] {
            ensure!(!pending, "缺少 TAR 条目");
            reader.read_exact(&mut block).context("TAR 结束块不完整")?;
            ensure!(block == [0; 512], "无效的 TAR 结束块");
            let mut padding = [0; 8192];
            let mut remaining = 1024 * 1024usize;
            loop {
                let n = reader.read(&mut padding)?;
                if n == 0 {
                    break;
                }
                ensure!(padding[..n].iter().all(|&b| b == 0), "无效的 TAR 尾部");
                remaining = remaining.checked_sub(n).context("TAR 填充过长")?;
            }
            return Ok(());
        }
        ensure!(valid_header(&block), "TAR 头校验失败");
        let header = tar::Header::from_byte_slice(&block);
        let kind = header.entry_type();
        let mut size = header.entry_size()?;
        if kind.is_gnu_longname() || kind.is_gnu_longlink() || kind.is_pax_local_extensions() {
            ensure!(!pending && size <= 65536, "无效或过大的 TAR 扩展头");
            pending = true;
            let mut data = vec![0; size as usize];
            reader.read_exact(&mut data)?;
            if kind.is_gnu_longname() {
                extended =
                    Some(std::str::from_utf8(data.strip_suffix(&[0]).unwrap_or(&data))?.to_owned());
            } else if kind.is_gnu_longlink() {
                extended_link =
                    Some(std::str::from_utf8(data.strip_suffix(&[0]).unwrap_or(&data))?.to_owned());
            } else {
                for record in tar::PaxExtensions::new(&data) {
                    let record = record?;
                    match record.key()? {
                        "path" => extended = Some(record.value()?.to_owned()),
                        "linkpath" => extended_link = Some(record.value()?.to_owned()),
                        "size" => pax_size = Some(record.value()?.parse::<u64>()?),
                        key => ensure!(
                            !key.starts_with("GNU.sparse")
                                && !matches!(key, "SCHILY.filetype" | "SCHILY.realsize"),
                            "不支持链接或特殊文件"
                        ),
                    }
                }
            }
        } else {
            pending = false;
            count += 1;
            ensure!(count <= options.max_entries, "TAR 条目过多");
            let directory = kind.is_dir();
            let symlink = kind.is_symlink();
            ensure!(
                directory || kind.is_file() || symlink,
                "不支持链接或特殊文件"
            );
            size = pax_size.take().unwrap_or(size);
            ensure!(
                (!directory && !symlink) || size == 0,
                "目录或符号链接含有数据"
            );
            let symlink_target = if symlink {
                let target = match extended_link.take() {
                    Some(t) => t,
                    None => String::from_utf8(
                        header
                            .link_name_bytes()
                            .context("缺少 TAR 符号链接目标")?
                            .into_owned(),
                    )?,
                };
                Some(target)
            } else {
                ensure!(extended_link.take().is_none(), "不支持硬链接或特殊链接");
                None
            };
            let executable =
                !directory && !symlink && header.mode().is_ok_and(|mode| (mode & 0o111) != 0);
            budget = budget.checked_sub(size).context("解压总量超过限制")?;
            let name = match extended.take() {
                Some(name) => name,
                None => String::from_utf8(header.path_bytes().into_owned())?,
            };
            let original = name.as_str();
            let name = original.trim_start_matches("./");
            if !(directory && !original.is_empty() && matches!(name, "" | ".")) {
                checked_path(name)?;
                ensure!(directory || !name.ends_with('/'), "无效的 TAR 文件名");
                visit(
                    name.to_owned(),
                    metadata(size, directory, executable, symlink_target),
                )?;
            }
            if size > 0 {
                let pos = reader.stream_position()?;
                ensure!(
                    pos.checked_add(size).is_some_and(|end| end <= file_len),
                    "TAR 数据不完整"
                );
                let skip = i64::try_from(size).context("TAR 条目过大")?;
                reader.seek_relative(skip)?;
            }
        }
        let padding = (512 - size % 512) % 512;
        if padding > 0 {
            reader.read_exact(&mut block[..padding as usize])?;
        }
    }
}

// Read physical headers so extension data is bounded before allocation and
// sparse maps are never expanded. Only the common consumer can write files.
fn walk(
    input: &mut dyn Read,
    options: &ExtractOptions<'_>,
    mut visit: impl FnMut(String, Metadata, &mut dyn Read) -> Result<()>,
) -> Result<()> {
    let mut budget = options.max_bytes;
    let mut count = 0;
    let mut extended = None;
    let mut extended_link = None;
    let mut pax_size = None;
    let mut pending = false;
    let mut block = [0; 512];
    loop {
        input.read_exact(&mut block).context("TAR 头不完整")?;
        if block == [0; 512] {
            ensure!(!pending, "缺少 TAR 条目");
            // Drain through the compression trailer, bounding zero padding.
            input.read_exact(&mut block).context("TAR 结束块不完整")?;
            ensure!(block == [0; 512], "无效的 TAR 结束块");
            let mut padding = [0; 8192];
            let mut remaining = 1024 * 1024usize;
            loop {
                let n = input.read(&mut padding)?;
                if n == 0 {
                    break;
                }
                ensure!(padding[..n].iter().all(|&b| b == 0), "无效的 TAR 尾部");
                remaining = remaining.checked_sub(n).context("TAR 填充过长")?;
            }
            return Ok(());
        }
        ensure!(valid_header(&block), "TAR 头校验失败");
        let header = tar::Header::from_byte_slice(&block);
        let kind = header.entry_type();
        let mut size = header.entry_size()?;
        if kind.is_gnu_longname() || kind.is_gnu_longlink() || kind.is_pax_local_extensions() {
            ensure!(!pending && size <= 65536, "无效或过大的 TAR 扩展头");
            pending = true;
            let mut data = vec![0; size as usize];
            input.read_exact(&mut data)?;
            if kind.is_gnu_longname() {
                extended =
                    Some(std::str::from_utf8(data.strip_suffix(&[0]).unwrap_or(&data))?.to_owned());
            } else if kind.is_gnu_longlink() {
                extended_link =
                    Some(std::str::from_utf8(data.strip_suffix(&[0]).unwrap_or(&data))?.to_owned());
            } else {
                for record in tar::PaxExtensions::new(&data) {
                    let record = record?;
                    match record.key()? {
                        "path" => extended = Some(record.value()?.to_owned()),
                        "linkpath" => extended_link = Some(record.value()?.to_owned()),
                        "size" => pax_size = Some(record.value()?.parse::<u64>()?),
                        key => ensure!(
                            !key.starts_with("GNU.sparse")
                                && !matches!(key, "SCHILY.filetype" | "SCHILY.realsize"),
                            "不支持链接或特殊文件"
                        ),
                    }
                }
            }
        } else {
            pending = false;
            count += 1;
            ensure!(count <= options.max_entries, "TAR 条目过多");
            let directory = kind.is_dir();
            let symlink = kind.is_symlink();
            ensure!(
                directory || kind.is_file() || symlink,
                "不支持链接或特殊文件"
            );
            size = pax_size.take().unwrap_or(size);
            ensure!(
                (!directory && !symlink) || size == 0,
                "目录或符号链接含有数据"
            );
            let symlink_target = if symlink {
                let target = match extended_link.take() {
                    Some(t) => t,
                    None => String::from_utf8(
                        header
                            .link_name_bytes()
                            .context("缺少 TAR 符号链接目标")?
                            .into_owned(),
                    )?,
                };
                Some(target)
            } else {
                ensure!(extended_link.take().is_none(), "不支持硬链接或特殊链接");
                None
            };
            let executable =
                !directory && !symlink && header.mode().is_ok_and(|mode| (mode & 0o111) != 0);
            budget = budget.checked_sub(size).context("解压总量超过限制")?;
            let name = match extended.take() {
                Some(name) => name,
                None => String::from_utf8(header.path_bytes().into_owned())?,
            };
            let original = name.as_str();
            let name = original.trim_start_matches("./");
            if !(directory && !original.is_empty() && matches!(name, "" | ".")) {
                checked_path(name)?;
                ensure!(directory || !name.ends_with('/'), "无效的 TAR 文件名");
                visit(
                    name.to_owned(),
                    metadata(size, directory, executable, symlink_target),
                    &mut input.take(size),
                )?;
            }
        }
        let padding = (512 - size % 512) % 512;
        input.read_exact(&mut block[..padding as usize])?;
    }
}
