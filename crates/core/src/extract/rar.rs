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
        mut consume: impl FnMut(usize, &mut dyn Read) -> Result<()>,
    ) -> Result<()> {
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
            if item.directory {
                consume(i, &mut std::io::empty())?;
                archive = header
                    .skip()
                    .map_err(|err| map_header_error(err, has_password))?;
            } else {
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
}
