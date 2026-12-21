use crate::list_names_with_encoding;
use anyhow::{Context, Result, ensure};
use std::collections::HashMap;
use std::fs::File;
use std::io::{BufReader, Read, Seek, Write};
use std::path::{Path, PathBuf};
use zip::{CompressionMethod, read::OwnedZipFileEntry, unstable::read::ZipIterable};
use zip::{HasZipMetadata, ZipReadOptions};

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
    /// Number of retained encrypted entries.
    pub encrypted: usize,
    pub total_bytes: u64,
}

struct Item {
    entry: OwnedZipFileEntry,
    directory: bool,
}

const MAX_BYTES: u64 = 8 << 30;
const MAX_ENTRIES: usize = 100_000;

pub struct ExtractOptions<'a> {
    pub encoding: Option<&'a str>,
    pub dry_run: bool,
    pub password: Option<&'a [u8]>,
    pub max_bytes: u64,
    pub max_entries: usize,
}

impl Default for ExtractOptions<'_> {
    fn default() -> Self {
        Self {
            encoding: None,
            dry_run: false,
            password: None,
            max_bytes: MAX_BYTES,
            max_entries: MAX_ENTRIES,
        }
    }
}

/// Preview or publish one top-level file or directory. Preview checks headers
/// and paths. Only extraction reads payloads and verifies their checksums.
pub fn extract_zip(
    path: &Path,
    destination: &Path,
    encoding: Option<&str>,
    dry_run: bool,
) -> Result<ExtractionPlan> {
    extract_with_options(
        path,
        destination,
        &ExtractOptions {
            encoding,
            dry_run,
            ..Default::default()
        },
        |_, _| true,
    )
}

/// Progress reports (0, 0) while planning, then (bytes written, total bytes).
/// Returning false cancels, including at the final call before publication.
/// Preview never decrypts entries or checks passwords.
pub fn extract_with_options(
    path: &Path,
    destination: &Path,
    options: &ExtractOptions<'_>,
    mut progress: impl FnMut(u64, u64) -> bool,
) -> Result<ExtractionPlan> {
    #[cfg(not(any(target_os = "linux", target_vendor = "apple")))]
    anyhow::bail!("当前平台不支持安全发布");
    #[cfg(any(target_os = "linux", target_vendor = "apple"))]
    {
        let mut check = |done, total| -> Result<()> {
            ensure!(progress(done, total), "已取消解压");
            Ok(())
        };
        check(0, 0)?;
        let mut reader = BufReader::new(File::open(path)?);
        let mut archive = ZipIterable::try_new(&mut reader, Default::default())?;
        ensure!(archive.len() <= options.max_entries, "ZIP 条目过多");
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
            check(0, 0)?;
            entries.push(OwnedZipFileEntry::from(entry?));
        }
        check(0, 0)?;
        reader.rewind()?;
        let listing = list_names_with_encoding(&mut reader, options.encoding)?;
        ensure!(entries.len() == listing.names.len(), "ZIP 条目数量不一致");
        let mut plan = ExtractionPlan {
            encoding: listing.encoding,
            ambiguous: listing.ambiguous,
            paths: Vec::new(),
            skipped: 0,
            encrypted: 0,
            total_bytes: 0,
        };
        let mut items = Vec::new();
        let mut seen = HashMap::new();
        for (entry, name) in entries.into_iter().zip(listing.names) {
            check(0, 0)?;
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
            let metadata = entry.get_metadata();
            let aes = metadata.aes_settings();
            ensure!(aes.is_none() || entry.encrypted(), "AES 加密标志不一致");
            let overhead = if entry.encrypted() {
                plan.encrypted += 1;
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
            ensure!(
                entry.size() <= options.max_bytes - plan.total_bytes,
                "解压总量超过限制（{} 字节）",
                options.max_bytes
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
            check(0, 0)?;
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
            check(0, 0)?;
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
        check(0, plan.total_bytes)?;
        if !options.dry_run {
            ensure!(
                plan.encrypted == 0 || options.password.is_some(),
                "加密条目需要密码，请使用 --password 或 --password-stdin"
            );
            let dest = if dest.dir.is_some() {
                dest
            } else {
                output::destination(destination, true)?
            };
            let mut stage = output::Stage::new(dest.dir.as_ref().context("目标目录不存在")?)?;
            let mut buffer = [0; 64 * 1024];
            let mut done = 0;
            for (item, relative) in items.into_iter().zip(&plan.paths) {
                check(done, plan.total_bytes)?;
                let encrypted = item.entry.encrypted();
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
                let mut body = item
                    .entry
                    .as_ref()
                    .with_reader(&mut reader, settings)
                    .with_context(read_error)?;
                let mut file = if item.directory {
                    stage.directory(relative)?;
                    None
                } else {
                    Some(stage.file(relative)?)
                };
                let mut written = 0;
                // Read through EOF even for empty entries: zip checks CRC/AES authentication there.
                loop {
                    let n = body.read(&mut buffer).with_context(read_error)?;
                    if n == 0 {
                        break;
                    }
                    ensure!(
                        n as u64 <= item.entry.size() - written,
                        "解压长度越界 {relative:?}"
                    );
                    if let Some(output) = &mut file {
                        output.write_all(&buffer[..n])?;
                    }
                    written += n as u64;
                    done += n as u64;
                    check(done, plan.total_bytes)?;
                }
                ensure!(written == item.entry.size(), "解压长度不符 {relative:?}");
            }
            check(done, plan.total_bytes)?;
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
