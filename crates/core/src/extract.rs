use crate::{ArchiveFormat, Listing, identify, list_names_with_encoding};
use anyhow::{Context, Result, ensure};
use sevenz_rust2::{Archive, BlockDecoder, Password};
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
    /// Retained archive entries, relative to the output directory.
    pub paths: Vec<PathBuf>,
    pub skipped: usize,
    /// Number of retained encrypted entries.
    pub encrypted: usize,
    pub total_bytes: u64,
    /// Number of archive volumes (1 for single-file archives, >1 for multi-volume RAR).
    pub volumes: usize,
}

mod rar;
mod seven;
mod zip_backend;
use rar::Rar;
pub(crate) use rar::list_rar;
use seven::Seven;
pub(crate) use seven::list_seven;
use zip_backend::Zip;
type Check<'a> = dyn FnMut(u64, u64) -> Result<()> + 'a;

struct Metadata {
    size: u64,
    encrypted: bool,
    attributes: u32,
    dangerous: bool,
    directory: bool,
}
struct Item {
    output: Option<usize>,
    size: u64,
    encrypted: bool,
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
    progress: impl FnMut(u64, u64) -> bool,
) -> Result<ExtractionPlan> {
    run(path, destination, options, progress, true)
}

/// Like extract_with_options, with format detection and support for 7z.
/// Encrypted 7z headers require a UTF-8 password even for preview.
pub fn extract_archive(
    path: &Path,
    destination: &Path,
    options: &ExtractOptions<'_>,
    progress: impl FnMut(u64, u64) -> bool,
) -> Result<ExtractionPlan> {
    run(path, destination, options, progress, false)
}

enum Backend {
    Zip(Zip),
    Seven(Box<Seven>),
    Rar(Rar),
}
fn run(
    path: &Path,
    destination: &Path,
    options: &ExtractOptions<'_>,
    mut progress: impl FnMut(u64, u64) -> bool,
    zip_only: bool,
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
        let format = if zip_only {
            ArchiveFormat::Zip
        } else {
            identify(&mut reader)?
        };
        let (mut backend, listing, volumes) = match format {
            ArchiveFormat::Zip => {
                let (zip, listing) = Zip::open(&mut reader, options, &mut check)?;
                (Backend::Zip(zip), listing, 1)
            }
            ArchiveFormat::SevenZ => {
                let (seven, listing) = Seven::open(&mut reader, options)?;
                (Backend::Seven(Box::new(seven)), listing, 1)
            }
            ArchiveFormat::Rar => {
                let (rar, listing) = Rar::open(path, options)?;
                let volumes = rar.volumes();
                (Backend::Rar(rar), listing, volumes)
            }
        };
        let mut budget = options.max_bytes;
        let mut plan = ExtractionPlan {
            encoding: listing.encoding,
            ambiguous: listing.ambiguous,
            paths: Vec::new(),
            skipped: 0,
            encrypted: 0,
            total_bytes: 0,
            volumes,
        };
        let mut items = Vec::new();
        let mut seen = HashMap::new();
        for (i, name) in listing.names.into_iter().enumerate() {
            check(0, 0)?;
            let relative = checked_path(&name)?;
            let Metadata {
                size,
                encrypted,
                directory,
                attributes,
                dangerous,
            } = match &backend {
                Backend::Zip(z) => z.entry(i, &name),
                Backend::Seven(z) => z.entry(i),
                Backend::Rar(r) => r.entry(i),
            };
            let kind = (attributes >> 16) & 0o170000;
            ensure!(
                !dangerous && attributes & 0x440 == 0 && matches!(kind, 0 | 0o040000 | 0o100000),
                "不支持链接或特殊文件 {name:?}"
            );
            ensure!(!directory || size == 0, "目录含有数据 {name:?}");
            items.push(Item {
                output: None,
                size,
                encrypted,
                directory,
            });
            if name
                .split('/')
                .any(|s| matches!(s, "__MACOSX" | ".DS_Store") || s.starts_with("._"))
            {
                plan.skipped += 1;
                continue;
            }
            if let Backend::Zip(z) = &backend {
                z.validate(i, &name, &mut reader)?;
            }
            budget = budget
                .checked_sub(size)
                .with_context(|| format!("解压总量超过限制（{} 字节）", options.max_bytes))?;
            plan.total_bytes += size;
            plan.encrypted += usize::from(encrypted);
            items[i].output = Some(plan.paths.len());
            ensure!(
                seen.insert(relative.clone(), directory).is_none(),
                "重复路径 {name:?}"
            );
            plan.paths.push(relative);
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
        if let Backend::Seven(seven) = &mut backend {
            seven.select_blocks(&items, budget)?;
        }
        let first_root = first.iter().next().unwrap();
        let wrap = plan.paths.iter().any(|p| !p.starts_with(first_root));
        let root = if wrap {
            let stem = if format == ArchiveFormat::Rar {
                rar::clean_volume_stem(path)
            } else {
                path.file_stem().and_then(|s| s.to_str()).map(str::to_owned)
            };
            checked_path(stem.as_deref().context("无效的压缩包文件名")?)?
        } else {
            PathBuf::from(first_root)
        };
        let single_file =
            !wrap && plan.paths.len() == 1 && seen.get(first) == Some(&false) && first == &root;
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
            let mut consume = |i: usize, body: &mut dyn Read| -> Result<()> {
                check(done, plan.total_bytes)?;
                let item = &items[i];
                let relative = item.output.map(|j| &plan.paths[j]);
                let mut file = match relative {
                    Some(path) if item.directory => {
                        stage.directory(path)?;
                        None
                    }
                    Some(path) => Some(stage.file(path)?),
                    None => None,
                };
                let mut written = 0;
                // Read through EOF, including zero-length entries, for CRC and authentication.
                loop {
                    let n = body.read(&mut buffer).context(if item.encrypted {
                        "密码错误或加密数据损坏"
                    } else {
                        "读取压缩条目失败"
                    })?;
                    if n == 0 {
                        break;
                    }
                    ensure!(n as u64 <= item.size - written, "解压长度越界 {relative:?}");
                    if let Some(output) = &mut file {
                        output.write_all(&buffer[..n])?;
                        done += n as u64;
                    }
                    written += n as u64;
                    check(done, plan.total_bytes)?;
                }
                ensure!(written == item.size, "解压长度不符 {relative:?}");
                Ok(())
            };
            match backend {
                Backend::Zip(z) => z.stream(&mut reader, options, &items, &mut consume)?,
                Backend::Seven(z) => z.stream(&mut reader, &mut consume)?,
                Backend::Rar(r) => r.stream(&items, &mut consume)?,
            };
            ensure!(done == plan.total_bytes, "解压总量不符");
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
