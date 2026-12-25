use crate::{ArchiveFormat, ArchiveReader, Listing, identify, list_names_with_encoding};
use anyhow::{Context, Result, ensure};
use sevenz_rust2::{Archive, BlockDecoder, Password};
use std::collections::HashMap;
#[cfg(test)]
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
pub(crate) mod streams;
mod zip_backend;
use rar::Rar;
pub(crate) use rar::list_rar;
use seven::Seven;
pub(crate) use seven::list_seven;
use zip_backend::Zip;
type Check<'a> = dyn FnMut(u64, u64) -> Result<()> + 'a;

#[derive(Clone, PartialEq, Eq)]
struct Metadata {
    size: u64,
    encrypted: bool,
    attributes: u32,
    dangerous: bool,
    directory: bool,
    executable: bool,
    symlink: bool,
    symlink_target: Option<String>,
}
struct Item {
    output: Option<usize>,
    size: u64,
    encrypted: bool,
    directory: bool,
    executable: bool,
    symlink: bool,
    symlink_target: Option<String>,
}

const MAX_BYTES: u64 = 8 << 30;
const MAX_ENTRIES: usize = 100_000;

pub struct ExtractOptions<'a> {
    pub encoding: Option<&'a str>,
    pub dry_run: bool,
    pub password: Option<&'a [u8]>,
    pub max_bytes: u64,
    pub max_entries: usize,
    /// Exact paths from the full preview. None selects all, Some(vec![]) selects none.
    pub selected_paths: Option<Vec<PathBuf>>,
    /// Collapse repeated, single-child top-level directories before selection.
    pub collapse_duplicate_dirs: bool,
    /// Skip macOS metadata entries after checking paths and entry types.
    pub filter_metadata: bool,
    /// Publish under the archive stem, reusing matching leading directories.
    pub named_folder: bool,
}

impl Default for ExtractOptions<'_> {
    fn default() -> Self {
        Self {
            encoding: None,
            dry_run: false,
            password: None,
            max_bytes: MAX_BYTES,
            max_entries: MAX_ENTRIES,
            selected_paths: None,
            collapse_duplicate_dirs: false,
            filter_metadata: true,
            named_folder: false,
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

/// Detect the archive format and preview or publish the selected entries.
/// Preview with `selected_paths: None` first. Pass exact `ExtractionPlan::paths`
/// back with the same destination, filtering and folder settings. Directories select only
/// their own entry. Missing paths fail before publication. Limits still cover
/// the full plan. TAR and standalone compression streams are scanned on preview.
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
    Streams(streams::Streams),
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
        let (source, logical_path, split_volumes) = ArchiveReader::open(path)?;
        let mut reader = BufReader::with_capacity(256 * 1024, source);
        let format = if zip_only {
            ArchiveFormat::Zip
        } else {
            identify(&logical_path, &mut reader)?
        };
        let (mut backend, listing, volumes) = match format {
            ArchiveFormat::Zip => {
                let (zip, listing) = Zip::open(&mut reader, options, &mut check)?;
                (Backend::Zip(zip), listing, split_volumes)
            }
            ArchiveFormat::SevenZ => {
                let (seven, listing) = Seven::open(&mut reader, options)?;
                (Backend::Seven(Box::new(seven)), listing, split_volumes)
            }
            ArchiveFormat::Rar => {
                let (rar, listing) = Rar::open(path, options)?;
                let volumes = rar.volumes();
                (Backend::Rar(rar), listing, volumes)
            }
            format => {
                let (streams, listing) = streams::Streams::open(
                    &logical_path,
                    &mut reader,
                    format,
                    options,
                    &mut check,
                )?;
                (Backend::Streams(streams), listing, split_volumes)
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
                executable,
                symlink,
                mut symlink_target,
                attributes,
                dangerous,
            } = match &backend {
                Backend::Zip(z) => z.entry(i, &name),
                Backend::Seven(z) => z.entry(i),
                Backend::Rar(r) => r.entry(i),
                Backend::Streams(s) => s.entry(i),
            };
            let kind = (attributes >> 16) & 0o170000;
            let allowed_kind = if symlink {
                matches!(kind, 0 | 0o120000)
            } else {
                matches!(kind, 0 | 0o040000 | 0o100000)
            };
            ensure!(
                !dangerous && attributes & 0x440 == 0 && allowed_kind,
                "不支持链接或特殊文件 {name:?}"
            );
            ensure!(!directory || size == 0, "目录含有数据 {name:?}");
            ensure!(!symlink || size <= 4096, "符号链接目标过长 {name:?}");
            let is_metadata = name
                .split('/')
                .any(|s| matches!(s, "__MACOSX" | ".DS_Store") || s.starts_with("._"));
            ensure!(
                !(is_metadata && symlink),
                "不支持元数据中的符号链接 {name:?}"
            );
            if symlink
                && symlink_target.is_none()
                && let Backend::Zip(z) = &backend
            {
                z.validate(i, &name, &mut reader)?;
                symlink_target = z.read_symlink_target(i, &mut reader)?;
            }
            items.push(Item {
                output: None,
                size,
                encrypted,
                directory,
                executable,
                symlink,
                symlink_target,
            });
            if options.filter_metadata && is_metadata {
                plan.skipped += 1;
                continue;
            }
            if !symlink && let Backend::Zip(z) = &backend {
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
        check_parents(&plan.paths, &seen, &mut check)?;
        let Some(first) = plan.paths.first() else {
            ensure!(
                options.selected_paths.as_ref().is_none_or(Vec::is_empty),
                "选择的路径不在预览中"
            );
            return Ok(plan);
        };
        let first_root = first.iter().next().unwrap();
        let archive_stem = if format == ArchiveFormat::Rar {
            rar::clean_volume_stem(path)
        } else {
            streams::stem(&logical_path, format)
        };
        // A `Foo.app.zip` packed from inside `Foo.app` has only `Contents/` at top level;
        // wrap it back into `Foo.app/Contents/...` instead of spilling a bare `Contents/` folder.
        let bare_app_contents = first_root.eq_ignore_ascii_case("Contents")
            && archive_stem
                .as_deref()
                .is_some_and(|s| output::is_macos_bundle(Path::new(s)));
        let wrap = options.named_folder
            || bare_app_contents
            || plan.paths.iter().any(|p| !p.starts_with(first_root));
        let root = if wrap {
            checked_path(archive_stem.as_deref().context("无效的压缩包文件名")?)?
        } else {
            PathBuf::from(first_root)
        };
        let single_file =
            !wrap && plan.paths.len() == 1 && seen.get(first) == Some(&false) && first == &root;
        let dest = output::destination(destination, false)?;
        let preserve_ext = single_file || output::is_macos_bundle(&root);
        let target = output::available(dest.dir.as_ref(), &root, preserve_ext)?;
        if options.named_folder {
            seen.clear();
        }
        let full = std::mem::take(&mut plan.paths);
        for item in &mut items {
            let Some(i) = item.output.take() else {
                continue;
            };
            check(0, 0)?;
            let mut tail = full[i].as_path();
            if options.named_folder {
                // Strip matching directories only. A same-named file keeps its basename.
                while let Ok(rest) = tail.strip_prefix(&root) {
                    if rest.as_os_str().is_empty() && !item.directory {
                        break;
                    }
                    tail = rest;
                }
                if tail.as_os_str().is_empty() && seen.contains_key(&target) {
                    continue;
                }
            } else if !wrap {
                tail = tail.strip_prefix(&root)?;
            }
            let relative = if tail.as_os_str().is_empty() {
                target.clone()
            } else {
                target.join(tail)
            };
            checked_path(relative.to_str().context("无效的输出路径")?)?;
            if options.named_folder {
                ensure!(
                    seen.insert(relative.clone(), item.directory).is_none(),
                    "重复输出路径 {relative:?}"
                );
            }
            item.output = Some(plan.paths.len());
            plan.paths.push(relative);
        }
        if options.named_folder {
            check_parents(&plan.paths, &seen, &mut check)?;
        }
        if options.collapse_duplicate_dirs && !wrap && !single_file {
            collapse(&mut plan.paths, &mut items, &target, &root);
        }
        // Validate every symlink's resolved target against the final extraction root before writing.
        for item in &items {
            if item.symlink
                && let Some(idx) = item.output
            {
                let rel = &plan.paths[idx];
                ensure!(rel != &target, "不支持顶层独立符号链接 {rel:?}");
                if let Some(link_target) = &item.symlink_target {
                    checked_symlink_target(rel, link_target, &target)?;
                }
            }
        }
        if let Some(selected) = &options.selected_paths {
            let mut wanted: std::collections::HashSet<_> =
                selected.iter().map(|p| p.as_os_str()).collect();
            let full = std::mem::take(&mut plan.paths);
            plan.total_bytes = 0;
            plan.encrypted = 0;
            for item in &mut items {
                check(0, 0)?;
                if let Some(i) = item.output.take()
                    && wanted.remove(full[i].as_os_str())
                {
                    item.output = Some(plan.paths.len());
                    plan.paths.push(full[i].clone());
                    plan.total_bytes += item.size;
                    plan.encrypted += usize::from(item.encrypted);
                }
            }
            ensure!(wanted.is_empty(), "选择的路径不在预览中，请重新预览");
            if plan.paths.is_empty() {
                return Ok(plan);
            }
        }
        if let Backend::Seven(seven) = &mut backend {
            seven.select_blocks(&items, options.max_bytes - plan.total_bytes)?;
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
            let mut pending_symlinks: Vec<(PathBuf, String)> = Vec::new();
            let mut consume = |i: usize, body: &mut dyn Read| -> Result<()> {
                check(done, plan.total_bytes)?;
                let item = &items[i];
                let relative = item.output.map(|j| &plan.paths[j]);
                if item.symlink {
                    let mut target_bytes = Vec::new();
                    let mut written = 0u64;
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
                        if relative.is_some() {
                            target_bytes.extend_from_slice(&buffer[..n]);
                            done += n as u64;
                        }
                        written += n as u64;
                        check(done, plan.total_bytes)?;
                    }
                    ensure!(written == item.size, "解压长度不符 {relative:?}");
                    if let Some(path) = relative {
                        let link_target = match &item.symlink_target {
                            Some(t) => t.clone(),
                            None => String::from_utf8(target_bytes)
                                .context("符号链接目标不是有效的 UTF-8")?,
                        };
                        checked_symlink_target(path, &link_target, &target)?;
                        pending_symlinks.push((path.clone(), link_target));
                    }
                    return Ok(());
                }
                let mut file = match relative {
                    Some(path) if item.directory => {
                        stage.directory(path)?;
                        None
                    }
                    Some(path) => Some(stage.file(path, item.executable)?),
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
                Backend::Streams(s) => s.stream(&mut reader, options, &mut consume)?,
            };
            ensure!(done == plan.total_bytes, "解压总量不符");
            // Create validated intra-archive symlinks only after all regular files are staged.
            for (link_path, link_target) in pending_symlinks {
                check(done, plan.total_bytes)?;
                stage.symlink(&link_path, &link_target)?;
            }
            check(done, plan.total_bytes)?;
            stage.publish(&target)?;
        }
        Ok(plan)
    }
}

fn collapse(paths: &mut Vec<PathBuf>, items: &mut [Item], target: &Path, root: &Path) {
    // Explicit directory entries on the common chain don't limit its depth.
    // A file named like its parent must always retain its own component.
    let mut deepest = 0;
    let mut limit = usize::MAX;
    for item in items.iter() {
        let Some(i) = item.output else {
            continue;
        };
        let mut parts = paths[i].iter().skip(1).peekable();
        let mut depth = 0;
        while parts.next_if_eq(&root.as_os_str()).is_some() {
            depth += 1;
        }
        deepest = deepest.max(depth);
        if parts.peek().is_some() {
            limit = limit.min(depth);
        } else if !item.directory {
            limit = limit.min(depth.saturating_sub(1));
        }
    }
    let depth = deepest.min(limit);
    if depth == 0 {
        return;
    }
    let mut prefix = target.to_owned();
    for _ in 0..depth {
        prefix.push(root);
    }
    let full = std::mem::take(paths);
    let mut root_seen = false;
    for item in items {
        let Some(i) = item.output.take() else {
            continue;
        };
        let path = &full[i];
        let mapped = if prefix.starts_with(path) {
            if root_seen {
                continue;
            }
            root_seen = true;
            target.to_owned()
        } else {
            target.join(path.strip_prefix(&prefix).unwrap())
        };
        item.output = Some(paths.len());
        paths.push(mapped);
    }
}

fn check_parents(
    paths: &[PathBuf],
    seen: &HashMap<PathBuf, bool>,
    check: &mut Check<'_>,
) -> Result<()> {
    for path in paths {
        check(0, 0)?;
        for parent in path.ancestors().skip(1) {
            ensure!(seen.get(parent) != Some(&false), "文件与目录冲突 {path:?}");
        }
    }
    Ok(())
}

fn checked_symlink_target(link_path: &Path, target_raw: &str, root: &Path) -> Result<()> {
    ensure!(
        !target_raw.is_empty() && target_raw.len() <= 4096,
        "不安全的符号链接目标 {link_path:?}"
    );
    ensure!(
        !target_raw.starts_with('/')
            && !target_raw.contains(['\\', '\0', ':'])
            && !target_raw.contains(char::is_control),
        "不安全的符号链接目标 {link_path:?}"
    );
    let inner = link_path
        .strip_prefix(root)
        .ok()
        .filter(|p| !p.as_os_str().is_empty())
        .with_context(|| format!("不支持顶层独立符号链接 {link_path:?}"))?;
    let mut depth = inner.parent().map_or(0usize, |p| p.components().count());
    let mut has_component = false;
    for seg in target_raw.split('/') {
        match seg {
            "" | "." => continue,
            ".." => {
                depth = depth
                    .checked_sub(1)
                    .with_context(|| format!("符号链接越界 {link_path:?} -> {target_raw:?}"))?;
                has_component = true;
            }
            _ => {
                depth += 1;
                has_component = true;
            }
        }
    }
    ensure!(has_component, "不安全的符号链接目标 {link_path:?}");
    Ok(())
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
