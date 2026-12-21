use super::*;
use std::io::Cursor;
use unrar::{Archive as UnrarArchive, VolumeInfo, error::Code};

pub(super) struct Rar {
    open_path: PathBuf,
    password: Option<Vec<u8>>,
    entries: Vec<Metadata>,
    volumes: usize,
}

pub(crate) fn list_rar(path: &Path, encoding: Option<&str>) -> Result<Listing> {
    let options = ExtractOptions {
        encoding,
        ..Default::default()
    };
    Ok(Rar::open(path, &options)?.1)
}

fn resolve_first_volume(path: &Path) -> Result<(PathBuf, usize)> {
    let probe = UnrarArchive::new(path);
    let open_path = if let Some(first) = probe.first_part_option() {
        if first != path {
            ensure!(
                first.is_file(),
                "缺少分卷 RAR 首卷：{}",
                first.file_name().unwrap_or_default().to_string_lossy()
            );
            first
        } else {
            path.to_path_buf()
        }
    } else {
        path.to_path_buf()
    };
    let probe_open = UnrarArchive::new(&open_path);
    let volumes = if probe_open.is_multipart() {
        (1..=1000)
            .take_while(|&n| probe_open.nth_part(n).is_some_and(|p| p.is_file()))
            .count()
            .max(1)
    } else {
        1
    };
    Ok((open_path, volumes))
}

/// Strips `.part<digits>` from a multi-volume RAR stem (e.g. `demo.part1` -> `demo`).
pub(super) fn clean_volume_stem(path: &Path) -> Option<String> {
    let stem = path.file_stem()?.to_str()?;
    if let Some((base, suffix)) = stem.rsplit_once('.')
        && !base.is_empty()
        && let Some(digits) = suffix
            .strip_prefix("part")
            .or_else(|| suffix.strip_prefix("PART"))
            .or_else(|| suffix.strip_prefix("Part"))
        && !digits.is_empty()
        && digits.bytes().all(|b| b.is_ascii_digit())
    {
        return Some(base.to_owned());
    }
    Some(stem.to_owned())
}

fn open_archive<'a>(path: &'a PathBuf, password: &'a Option<Vec<u8>>) -> UnrarArchive<'a> {
    match password {
        Some(pw) => UnrarArchive::with_password(path, pw),
        None => UnrarArchive::new(path),
    }
}

fn map_header_error(err: unrar::error::UnrarError, has_password: bool) -> anyhow::Error {
    match err.code {
        Code::MissingPassword => anyhow::Error::new(crate::HeaderPasswordRequired),
        Code::BadPassword if !has_password => anyhow::Error::new(crate::HeaderPasswordRequired),
        Code::BadPassword => anyhow::anyhow!("RAR 密码错误或文件头损坏"),
        Code::EOpen => anyhow::anyhow!("无法打开 RAR 分卷，请确认所有分卷位于同一目录"),
        _ => anyhow::anyhow!(err).context("读取 RAR 文件头失败，密码错误或文件损坏"),
    }
}

impl Rar {
    pub(super) fn open(path: &Path, options: &ExtractOptions<'_>) -> Result<(Self, Listing)> {
        ensure!(
            options.encoding.is_none(),
            "RAR 使用原生 Unicode 文件名，不适用 --encoding"
        );
        let (open_path, mut volumes) = resolve_first_volume(path)?;
        let password = options.password.map(<[u8]>::to_vec);
        let has_password = password.is_some();

        let mut archive = open_archive(&open_path, &password)
            .open_for_listing()
            .map_err(|err| map_header_error(err, has_password))?;

        if matches!(
            archive.volume_info(),
            VolumeInfo::First | VolumeInfo::Subsequent
        ) && volumes < 2
        {
            // Keep accurate count of discovered volumes; single-file part still flags multipart.
            volumes = volumes.max(1);
        }

        let mut names = Vec::new();
        let mut entries = Vec::new();

        while let Some(header) = archive
            .read_header()
            .map_err(|err| map_header_error(err, has_password))?
        {
            ensure!(entries.len() < options.max_entries, "RAR 条目过多");
            let entry = header.entry();
            let raw_name = entry.filename.to_string_lossy().replace('\\', "/");
            let is_dir = entry.is_directory();
            let normalized = if is_dir && !raw_name.ends_with('/') {
                format!("{raw_name}/")
            } else {
                raw_name
            };
            entries.push(Metadata {
                size: if is_dir { 0 } else { entry.unpacked_size },
                encrypted: entry.is_encrypted(),
                attributes: 0,
                dangerous: !entry.is_file() && !is_dir,
                directory: is_dir,
            });
            names.push(normalized);
            archive = header
                .skip()
                .map_err(|err| map_header_error(err, has_password))?;
        }

        let listing = Listing {
            encoding: "UTF-8",
            ambiguous: vec![],
            names,
        };
        Ok((
            Self {
                open_path,
                password,
                entries,
                volumes,
            },
            listing,
        ))
    }

    pub(super) fn volumes(&self) -> usize {
        self.volumes
    }

    pub(super) fn entry(&self, i: usize) -> Metadata {
        let m = &self.entries[i];
        Metadata {
            size: m.size,
            encrypted: m.encrypted,
            attributes: m.attributes,
            dangerous: m.dangerous,
            directory: m.directory,
        }
    }

    pub(super) fn stream(
        self,
        items: &[Item],
        mut consume: impl FnMut(usize, &mut dyn Read) -> Result<()>,
    ) -> Result<()> {
        const MAX_RAR_ENTRY_BYTES: u64 = 1 << 30;
        let has_password = self.password.is_some();
        let mut archive = open_archive(&self.open_path, &self.password)
            .open_for_processing()
            .map_err(|err| map_header_error(err, has_password))?;

        let mut i = 0;
        while let Some(header) = archive
            .read_header()
            .map_err(|err| map_header_error(err, has_password))?
        {
            ensure!(i < self.entries.len(), "RAR 条目数量不一致");
            let item = &self.entries[i];
            // Skip filtered metadata entries (__MACOSX, .DS_Store, ._*) without decompressing.
            if items[i].output.is_none() {
                archive = header
                    .skip()
                    .map_err(|err| map_header_error(err, has_password))?;
                i += 1;
                continue;
            }
            if item.directory {
                consume(i, &mut std::io::empty())?;
                archive = header
                    .skip()
                    .map_err(|err| map_header_error(err, has_password))?;
            } else {
                ensure!(
                    item.size <= MAX_RAR_ENTRY_BYTES,
                    "单个 RAR 条目超过 1 GiB 内存安全上限"
                );
                let (data, next) = header.read().map_err(|err| match err.code {
                    Code::BadPassword | Code::MissingPassword => {
                        anyhow::anyhow!("密码错误或加密数据损坏")
                    }
                    Code::EOpen => anyhow::anyhow!("缺少后续 RAR 分卷，请确认所有分卷完整"),
                    _ => anyhow::anyhow!(err).context("读取 RAR 压缩条目失败"),
                })?;
                let mut cursor = Cursor::new(data);
                consume(i, &mut cursor)?;
                archive = next;
            }
            i += 1;
        }
        ensure!(i == self.entries.len(), "RAR 条目数量不一致");
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clean_volume_stem_strips_part_suffix() {
        assert_eq!(
            clean_volume_stem(Path::new("/tmp/archive.part1.rar")).as_deref(),
            Some("archive")
        );
        assert_eq!(
            clean_volume_stem(Path::new("/tmp/archive.PART02.rar")).as_deref(),
            Some("archive")
        );
        assert_eq!(
            clean_volume_stem(Path::new("/tmp/archive.rar")).as_deref(),
            Some("archive")
        );
        assert_eq!(
            clean_volume_stem(Path::new("/tmp/my.backup.rar")).as_deref(),
            Some("my.backup")
        );
    }

    #[test]
    fn broken_rar_signature_is_detected_and_rejected_cleanly() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("broken.rar");
        std::fs::write(
            &path,
            b"Rar!\x1a\x07\x01\x00\xff\xff\xff\xff\xff\xff\xff\xff",
        )
        .unwrap();
        assert_eq!(crate::detect_format(&path).unwrap(), ArchiveFormat::Rar);
        let err = crate::list_archive(&path, None).unwrap_err();
        assert!(!err.to_string().is_empty());
    }

    #[test]
    fn missing_first_volume_reports_clear_error() {
        let tmp = tempfile::tempdir().unwrap();
        let part2 = tmp.path().join("bundle.part2.rar");
        std::fs::write(&part2, b"Rar!\x1a\x07\x01\x00\x00\x00").unwrap();
        let err = resolve_first_volume(&part2).unwrap_err();
        assert!(
            err.to_string().contains("缺少分卷 RAR 首卷"),
            "unexpected error: {err}"
        );
    }

    fn rar5_vint(mut v: u64, out: &mut Vec<u8>) {
        loop {
            let mut b = (v & 0x7f) as u8;
            v >>= 7;
            if v != 0 {
                b |= 0x80;
            }
            out.push(b);
            if v == 0 {
                break;
            }
        }
    }

    fn rar5_block(block_type: u64, flags: u64, data_size: Option<u64>, body: &[u8]) -> Vec<u8> {
        let mut inner = Vec::new();
        rar5_vint(block_type, &mut inner);
        rar5_vint(flags, &mut inner);
        if let Some(sz) = data_size {
            rar5_vint(sz, &mut inner);
        }
        inner.extend_from_slice(body);

        let mut framed = Vec::new();
        rar5_vint(inner.len() as u64, &mut framed);
        framed.extend_from_slice(&inner);

        let crc = crc32fast::hash(&framed);
        let mut out = Vec::with_capacity(4 + framed.len());
        out.extend_from_slice(&crc.to_le_bytes());
        out.extend_from_slice(&framed);
        out
    }

    fn rar5_file_block(
        name: &str,
        payload: &[u8],
        full_unpacked_size: u64,
        full_crc: u32,
        split_before: bool,
        split_after: bool,
    ) -> Vec<u8> {
        let mut header_flags = 0x0002; // has data area
        if split_before {
            header_flags |= 0x0008;
        }
        if split_after {
            header_flags |= 0x0010;
        }
        let mut body = Vec::new();
        rar5_vint(0x0004, &mut body); // file flags: CRC32 present
        rar5_vint(full_unpacked_size, &mut body);
        rar5_vint(0x20, &mut body); // regular file attributes
        body.extend_from_slice(&full_crc.to_le_bytes());
        rar5_vint(0, &mut body); // compression info: RAR5 stored (method 0)
        rar5_vint(0, &mut body); // host OS: Windows/generic
        rar5_vint(name.len() as u64, &mut body);
        body.extend_from_slice(name.as_bytes());

        let mut out = rar5_block(2, header_flags, Some(payload.len() as u64), &body);
        out.extend_from_slice(payload);
        out
    }

    fn rar5_main_block(archive_flags: u64, volume_number: Option<u64>) -> Vec<u8> {
        let mut body = Vec::new();
        rar5_vint(archive_flags, &mut body);
        if let Some(num) = volume_number {
            rar5_vint(num, &mut body);
        }
        rar5_block(1, 0, None, &body)
    }

    fn rar5_end_block(next_volume: bool) -> Vec<u8> {
        let mut body = Vec::new();
        rar5_vint(u64::from(next_volume), &mut body);
        rar5_block(5, 0, None, &body)
    }

    #[test]
    fn rar5_extracts_unicode_entries_and_skips_macos_metadata() {
        let target_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target");
        std::fs::create_dir_all(&target_dir).unwrap();
        let tmp = tempfile::tempdir_in(target_dir.canonicalize().unwrap()).unwrap();
        let archive = tmp.path().join("sample.rar");

        let mut bytes = Vec::from(&b"Rar!\x1a\x07\x01\x00"[..]);
        bytes.extend_from_slice(&rar5_main_block(0, None));
        let content = "轻解压 RAR5 中文内容".as_bytes();
        bytes.extend_from_slice(&rar5_file_block(
            "报告/摘要.txt",
            content,
            content.len() as u64,
            crc32fast::hash(content),
            false,
            false,
        ));
        let junk = b"metadata";
        bytes.extend_from_slice(&rar5_file_block(
            "__MACOSX/._摘要.txt",
            junk,
            junk.len() as u64,
            crc32fast::hash(junk),
            false,
            false,
        ));
        bytes.extend_from_slice(&rar5_end_block(false));
        std::fs::write(&archive, bytes).unwrap();

        assert_eq!(crate::detect_format(&archive).unwrap(), ArchiveFormat::Rar);
        let out = tmp.path().join("out");
        let plan = crate::extract_archive(&archive, &out, &ExtractOptions::default(), |_, _| true)
            .unwrap();
        assert_eq!(plan.volumes, 1);
        assert_eq!(plan.skipped, 1);
        assert_eq!(plan.paths, [PathBuf::from("报告/摘要.txt")]);
        assert_eq!(std::fs::read(out.join("报告/摘要.txt")).unwrap(), content);
        assert!(!out.join("__MACOSX").exists());
    }

    #[test]
    fn multivolume_rar5_opens_from_part2_and_strips_part_suffix() {
        let target_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target");
        std::fs::create_dir_all(&target_dir).unwrap();
        let tmp = tempfile::tempdir_in(target_dir.canonicalize().unwrap()).unwrap();
        let part1 = tmp.path().join("bundle.part1.rar");
        let part2 = tmp.path().join("bundle.part2.rar");

        let full_a = b"hello-from-part1-and-part2";
        let (a1, a2) = full_a.split_at(12);
        let full_b = b"second-top-level-file";

        let mut p1 = Vec::from(&b"Rar!\x1a\x07\x01\x00"[..]);
        // archive_flags: 0x0001 = volume
        p1.extend_from_slice(&rar5_main_block(0x0001, None));
        p1.extend_from_slice(&rar5_file_block(
            "a.txt",
            a1,
            full_a.len() as u64,
            crc32fast::hash(full_a),
            false,
            true,
        ));
        p1.extend_from_slice(&rar5_end_block(true));
        std::fs::write(&part1, p1).unwrap();

        let mut p2 = Vec::from(&b"Rar!\x1a\x07\x01\x00"[..]);
        // archive_flags: 0x0001 = volume | 0x0002 = volume number present (vol #1 = 2nd part)
        p2.extend_from_slice(&rar5_main_block(0x0003, Some(1)));
        p2.extend_from_slice(&rar5_file_block(
            "a.txt",
            a2,
            full_a.len() as u64,
            crc32fast::hash(full_a),
            true,
            false,
        ));
        p2.extend_from_slice(&rar5_file_block(
            "b.txt",
            full_b,
            full_b.len() as u64,
            crc32fast::hash(full_b),
            false,
            false,
        ));
        p2.extend_from_slice(&rar5_end_block(false));
        std::fs::write(&part2, p2).unwrap();

        let out = tmp.path().join("out");
        let plan =
            crate::extract_archive(&part2, &out, &ExtractOptions::default(), |_, _| true).unwrap();
        assert_eq!(plan.volumes, 2);
        assert_eq!(
            plan.paths,
            [PathBuf::from("bundle/a.txt"), PathBuf::from("bundle/b.txt")]
        );
        assert_eq!(std::fs::read(out.join("bundle/a.txt")).unwrap(), full_a);
        assert_eq!(std::fs::read(out.join("bundle/b.txt")).unwrap(), full_b);
    }
}
