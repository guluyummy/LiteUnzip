use crate::list_names_with_encoding;
use anyhow::{Context, Result, ensure};
use std::collections::HashMap;
use std::fs::File;
use std::io::{self, BufReader, Seek};
use std::path::{Path, PathBuf};
use zip::{CompressionMethod, read::OwnedZipFileEntry, unstable::read::ZipIterable};

#[cfg(any(target_os = "linux", target_vendor = "apple"))]
mod output;
#[cfg(all(test, any(target_os = "linux", target_vendor = "apple")))]
mod tests;

#[derive(Debug, PartialEq, Eq)]
pub struct ExtractionPlan {
    pub encoding: &'static str,
    pub ambiguous: Vec<&'static str>,
    /// Retained central-directory entries, relative to the output directory.
    pub paths: Vec<PathBuf>,
    pub skipped: usize,
    pub total_bytes: u64,
}

struct Item {
    entry: OwnedZipFileEntry,
    directory: bool,
}

const MAX_BYTES: u64 = 8 << 30;
const MAX_ENTRIES: usize = 100_000;

/// Preview or publish one top-level file or directory. Preview checks headers
/// and paths. Only extraction reads payloads and verifies their checksums.
pub fn extract_zip(
    path: &Path,
    destination: &Path,
    encoding: Option<&str>,
    dry_run: bool,
) -> Result<ExtractionPlan> {
    #[cfg(not(any(target_os = "linux", target_vendor = "apple")))]
    anyhow::bail!("当前平台不支持安全发布");
    #[cfg(any(target_os = "linux", target_vendor = "apple"))]
    {
        let mut reader = BufReader::new(File::open(path)?);
        let mut archive = ZipIterable::try_new(&mut reader, Default::default())?;
        ensure!(archive.len() <= MAX_ENTRIES, "ZIP 条目过多");
        let central = archive.files()?.reader_mut();
        let start = central.stream_position()?;
        ensure!(
            central
                .get_ref()
                .metadata()?
                .len()
                .checked_sub(start)
                .is_some_and(|n| n <= 64 << 20),
            "中央目录越界或超过 64 MiB"
        );
        let mut entries = Vec::new();
        for entry in archive.files()? {
            entries.push(OwnedZipFileEntry::from(entry?));
        }
        reader.rewind()?;
        let listing = list_names_with_encoding(&mut reader, encoding)?;
        ensure!(entries.len() == listing.names.len(), "ZIP 条目数量不一致");
        let mut plan = ExtractionPlan {
            encoding: listing.encoding,
            ambiguous: listing.ambiguous,
            paths: Vec::new(),
            skipped: 0,
            total_bytes: 0,
        };
        let mut items = Vec::new();
        let mut seen = HashMap::new();
        for (entry, name) in entries.into_iter().zip(listing.names) {
            let relative = checked_path(&name)?;
            let kind = (entry.external_attributes() >> 16) & 0o170000;
            ensure!(
                matches!(kind, 0 | 0o040000 | 0o100000) && !entry.is_symlink(),
                "不支持链接或特殊文件 {name:?}"
            );
            let directory =
                name.ends_with('/') || kind == 0o040000 || entry.external_attributes() & 0x10 != 0;
            ensure!(!directory || entry.size() == 0, "目录含有数据 {name:?}");
            if name
                .split('/')
                .any(|s| matches!(s, "__MACOSX" | ".DS_Store") || s.starts_with("._"))
            {
                plan.skipped += 1;
                continue;
            }
            ensure!(!entry.encrypted(), "不支持加密条目 {name:?}");
            match entry.compression() {
                CompressionMethod::Stored => {
                    ensure!(entry.size() == entry.compressed_size(), "Stored 长度不一致")
                }
                CompressionMethod::Deflated => (),
                _ => anyhow::bail!("不支持的压缩方式 {name:?}"),
            }
            let body = entry
                .as_ref()
                .with_reader(&mut reader, Default::default())?;
            ensure!(
                body.data_start()
                    .and_then(|p| p.checked_add(entry.compressed_size()))
                    .is_some_and(|end| end <= start),
                "数据越界 {name:?}"
            );
            drop(body);
            ensure!(
                entry.size() <= MAX_BYTES - plan.total_bytes,
                "解压总量超过 8 GiB"
            );
            plan.total_bytes += entry.size();
            ensure!(
                seen.insert(relative.clone(), directory).is_none(),
                "重复路径 {name:?}"
            );
            plan.paths.push(relative);
            items.push(Item { entry, directory });
        }
        for path in &plan.paths {
            for parent in path.ancestors().skip(1) {
                ensure!(seen.get(parent) != Some(&false), "文件与目录冲突 {path:?}");
            }
        }
        let Some(first) = plan.paths.first() else {
            return Ok(plan);
        };
        let first_root = first.iter().next().unwrap();
        let wrap = plan.paths.iter().any(|p| !p.starts_with(first_root));
        let root = if wrap {
            checked_path(
                path.file_stem()
                    .and_then(|s| s.to_str())
                    .context("无效的 ZIP 文件名")?,
            )?
        } else {
            PathBuf::from(first_root)
        };
        let single_file = !wrap && items.len() == 1 && !items[0].directory && first == &root;
        let dest = output::destination(destination, false)?;
        let target = output::available(dest.dir.as_ref(), &root, single_file)?;
        for relative in &mut plan.paths {
            let tail = if wrap {
                relative.as_path()
            } else {
                relative.strip_prefix(&root)?
            };
            *relative = if tail.as_os_str().is_empty() {
                target.clone()
            } else {
                target.join(tail)
            };
            checked_path(relative.to_str().context("无效的输出路径")?)?;
        }
        if !dry_run {
            let dest = if dest.dir.is_some() {
                dest
            } else {
                output::destination(destination, true)?
            };
            let mut stage = output::Stage::new(dest.dir.as_ref().context("目标目录不存在")?)?;
            for (item, relative) in items.into_iter().zip(&plan.paths) {
                let mut body = item
                    .entry
                    .as_ref()
                    .with_reader(&mut reader, Default::default())?;
                // zip's bounded reader rejects excess bytes and checks CRC at EOF.
                let written = if item.directory {
                    stage.directory(relative)?;
                    io::copy(&mut body, &mut io::sink())?
                } else {
                    io::copy(&mut body, &mut stage.file(relative)?)?
                };
                ensure!(written == item.entry.size(), "解压长度不符 {relative:?}");
            }
            stage.publish(&target)?;
        }
        Ok(plan)
    }
}

fn checked_path(name: &str) -> Result<PathBuf> {
    let path = name.strip_suffix('/').unwrap_or(name);
    ensure!(
        !path.contains(['\\', '\u{fffd}', ':'])
            && !path.contains(char::is_control)
            && path.split('/').all(|s| !matches!(s, "" | "." | "..")),
        "不安全的路径 {name:?}"
    );
    ensure!(
        path.len() <= 4096
            && path.split('/').count() <= 128
            && path.split('/').all(|s| s.len() <= 255),
        "路径过长"
    );
    Ok(path.into())
}
