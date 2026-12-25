//! Application state machine, actions, and pre-formatted display caches.

use crate::job::{Job, Outcome, Request};
use crate::{
    i18n::Language,
    preferences::{Preferences, PreferencesWindow},
    queue::{Queue, Status},
    tree::Tree,
};
use eframe::egui;
use std::path::PathBuf;
use zeroize::Zeroizing;
use zip_names::{ArchiveFormat, ExtractionPlan};

pub const ARCHIVE_EXTENSIONS: &[&str] = &[
    "zip", "7z", "rar", "tar", "gz", "xz", "bz2", "tgz", "txz", "tbz2", "tbz", "gzip", "bzip2",
];

#[derive(Default)]
pub struct Window {
    pub prefs: Preferences,
    pub editor: PreferencesWindow,
    pub close_pending: bool,
    pub custom_destination: bool,
    // Keep retries tied to the preview even if preferences change mid-extraction.
    pub preview_filter_metadata: bool,
    pub preview_collapse_duplicate_dirs: bool,
    pub path: PathBuf,
    pub destination: PathBuf,
    pub encoding: Option<&'static str>,
    pub detected: Option<&'static str>,
    pub candidates: Vec<&'static str>,
    pub password: Zeroizing<String>,
    pub locked: bool,
    pub plan: Option<ExtractionPlan>,
    pub format: Option<ArchiveFormat>,
    pub job: Option<Job>,
    pub extracting: bool,
    pub cancelling: bool,
    pub closing: bool,
    pub finished: bool,
    pub notice: String,
    // Pre-formatted strings to avoid per-frame allocations during rendering.
    pub cached_name: String,
    pub cached_path: String,
    pub cached_dest: String,
    pub tree: Tree,
    pub queue: Queue,
    pub cached_summary: String,
}

pub fn format_bytes(n: u64) -> String {
    for (unit, factor) in [("GiB", 1 << 30), ("MiB", 1 << 20), ("KiB", 1 << 10)] {
        if n >= factor {
            return format!("{:.1} {unit}", n as f64 / factor as f64);
        }
    }
    format!("{n} B")
}

impl Window {
    pub fn lang(&self) -> Language {
        self.prefs.language
    }

    pub fn is_loaded(&self) -> bool {
        !self.path.as_os_str().is_empty()
    }

    pub fn display_name(&self) -> &str {
        if self.cached_name.is_empty() && !self.path.as_os_str().is_empty() {
            return self
                .path
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or_default();
        }
        &self.cached_name
    }

    pub fn display_dest(&self) -> &str {
        if self.cached_dest.is_empty() && !self.destination.as_os_str().is_empty() {
            return self.destination.to_str().unwrap_or_default();
        }
        &self.cached_dest
    }

    pub fn format_badge(&self) -> Option<String> {
        let fmt = self.format?;
        Some(match fmt {
            ArchiveFormat::Tar => "TAR".into(),
            ArchiveFormat::Gz => "GZ".into(),
            ArchiveFormat::Xz => "XZ".into(),
            ArchiveFormat::Bz2 => "BZ2".into(),
            ArchiveFormat::TarGz => "TAR.GZ".into(),
            ArchiveFormat::TarXz => "TAR.XZ".into(),
            ArchiveFormat::TarBz2 => "TAR.BZ2".into(),
            ArchiveFormat::Zip => "ZIP".into(),
            ArchiveFormat::SevenZ => "7z".into(),
            ArchiveFormat::Rar => {
                let vols = self.plan.as_ref().map_or(1, |p| p.volumes);
                if vols > 1 {
                    if self.lang().is_en() {
                        format!("RAR · {vols} parts")
                    } else {
                        format!("RAR · {vols} 卷")
                    }
                } else {
                    "RAR".into()
                }
            }
        })
    }

    pub fn queuing(&self) -> bool {
        self.job.is_some() || self.queue.active()
    }

    pub fn open_many(&mut self, ctx: &egui::Context, paths: impl IntoIterator<Item = PathBuf>) {
        let mut paths = paths.into_iter().peekable();
        if self.closing || paths.peek().is_none() {
            return;
        }
        if self.queuing() {
            self.queue.append(paths);
            if !self.queue.pending.is_empty() {
                self.queue.in_batch = true;
                self.queue.running |= self.extracting;
            }
            return;
        }
        self.queue = Queue::default();
        self.queue.append(paths);
        if let Some(first) = self.queue.pending.pop_front() {
            self.queue.in_batch = !self.queue.pending.is_empty();
            self.open(ctx, first);
        }
    }

    pub fn open(&mut self, ctx: &egui::Context, path: PathBuf) {
        if self.extracting {
            return;
        }
        let destination = self
            .queue
            .destination
            .clone()
            .unwrap_or_else(|| self.prefs.destination_for(&path));
        let cached_name = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let cached_path = path.display().to_string();
        let cached_dest = destination.display().to_string();
        *self = Self {
            path,
            destination,
            encoding: self.prefs.encoding,
            custom_destination: self.queue.destination.is_some(),
            prefs: std::mem::take(&mut self.prefs),
            editor: std::mem::take(&mut self.editor),
            cached_name,
            cached_path,
            cached_dest,
            queue: std::mem::take(&mut self.queue),
            ..Default::default()
        };
        self.start(ctx, true);
    }

    pub fn set_destination(&mut self, ctx: &egui::Context, dir: PathBuf) {
        self.custom_destination = true;
        self.cached_dest = dir.display().to_string();
        if self.queue.active() {
            self.queue.destination = Some(dir.clone());
        }
        self.destination = dir;
        self.start(ctx, true);
    }

    pub fn preferences_changed(&mut self, ctx: &egui::Context, old: &Preferences) {
        if old.language != self.prefs.language
            && let Some(plan) = &self.plan
        {
            self.cached_summary = format_summary(self.lang(), plan.paths.len(), plan.total_bytes);
        }
        if !self.is_loaded() || self.finished || self.extracting || self.cancelling || self.closing
        {
            return;
        }
        let mut refresh = old.filter_metadata != self.prefs.filter_metadata
            || old.collapse_duplicate_dirs != self.prefs.collapse_duplicate_dirs;
        if old.encoding != self.prefs.encoding {
            self.encoding = self.prefs.encoding;
            refresh |= self.format.is_none_or(|f| f == ArchiveFormat::Zip);
        }
        if !self.custom_destination && old.default_directory != self.prefs.default_directory {
            self.destination = self.prefs.destination_for(&self.path);
            self.cached_dest = self.destination.display().to_string();
            refresh = true;
        }
        if refresh {
            self.start(ctx, true);
        }
    }

    pub fn start(&mut self, ctx: &egui::Context, preview: bool) {
        if self.closing || self.cancelling || self.extracting || self.path.as_os_str().is_empty() {
            return;
        }
        if !preview && !self.can_extract() {
            return;
        }
        if !preview && !self.queue.pending.is_empty() {
            self.queue.running = true;
        }
        self.notice.clear();
        self.finished = false;
        self.cancelling = false;
        self.extracting = !preview;
        if preview {
            self.preview_filter_metadata = self.prefs.filter_metadata;
            self.preview_collapse_duplicate_dirs = self.prefs.collapse_duplicate_dirs;
            self.plan = None;
            self.tree = Tree::default();
            self.cached_summary.clear();
        }
        self.job = Some(Job::start(
            Request {
                path: self.path.clone(),
                destination: self.destination.clone(),
                encoding: self.encoding,
                filter_metadata: self.preview_filter_metadata,
                collapse_duplicate_dirs: self.preview_collapse_duplicate_dirs,
                password: self.password.clone(),
                selected_paths: self
                    .plan
                    .as_ref()
                    .and_then(|plan| self.tree.selection(&plan.paths)),
                preview,
            },
            ctx.clone(),
        ));
    }

    pub fn receive(&mut self, ctx: &egui::Context) {
        let Some(result) = self.job.as_mut().and_then(Job::poll) else {
            return;
        };
        self.job = None;
        let extracting = std::mem::take(&mut self.extracting);
        let cancelled = std::mem::take(&mut self.cancelling);
        let result = if cancelled && !(extracting && matches!(result, Outcome::Done(..))) {
            Outcome::Cancelled
        } else {
            result
        };
        let status = match result {
            Outcome::Done(format, plan) => {
                self.format = Some(format);
                if self.encoding.is_none() {
                    self.detected = Some(plan.encoding);
                    self.candidates.clone_from(&plan.ambiguous);
                }
                self.finished = extracting;
                if extracting {
                    self.password = Zeroizing::default();
                }
                self.rebuild_plan_cache(&plan);
                let empty = plan.paths.is_empty();
                self.plan = Some(plan);
                if extracting {
                    let target = self
                        .reveal_target()
                        .unwrap_or_else(|| self.destination.clone());
                    if self.prefs.open_on_finish {
                        self.open_directory(
                            if target.is_dir() {
                                &target
                            } else {
                                &self.destination
                            }
                            .to_owned(),
                        );
                    }
                    Some(Status::Done(target))
                } else if empty {
                    self.notice = self
                        .lang()
                        .pick("没有可解压的文件", "No files to extract")
                        .into();
                    Some(Status::Failed(self.notice.clone()))
                } else {
                    None
                }
            }
            Outcome::PasswordRequired(format) => {
                self.locked = true;
                self.format = Some(format);
                self.notice = self
                    .lang()
                    .pick(
                        "文件名已加密，请输入密码后预览。",
                        "Filenames are encrypted. Enter password to preview.",
                    )
                    .into();
                None
            }
            Outcome::Cancelled => {
                self.notice = if extracting {
                    self.lang().pick("已取消解压", "Extraction cancelled")
                } else {
                    self.lang().pick("已取消预览", "Preview cancelled")
                }
                .into();
                Some(Status::Cancelled)
            }
            Outcome::Error(error) => {
                self.notice = friendly_error(self.lang(), &error);
                Some(Status::Failed(self.notice.clone()))
            }
        };
        if self.closing {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        if let Some(status) = status {
            let success = matches!(status, Status::Done(_)) && !cancelled && self.notice.is_empty();
            self.advance(ctx, status);
            self.close_pending = success
                && self.prefs.close_on_finish
                && !self.queue.active()
                && self
                    .queue
                    .history
                    .iter()
                    .all(|(_, status)| matches!(status, Status::Done(_)));
        } else if self.queue.running && self.can_extract() {
            self.start(ctx, false);
        }
    }

    fn advance(&mut self, ctx: &egui::Context, status: Status) {
        if !self.queue.active() {
            return;
        }
        self.queue.history.push((self.path.clone(), status));
        if let Some(path) = self.queue.pending.pop_front() {
            self.open(ctx, path);
        } else {
            self.queue.in_batch = false;
            self.queue.running = false;
            self.queue.destination = None;
        }
    }

    pub fn cancel(&mut self, ctx: &egui::Context, all: bool) {
        if all {
            self.queue.cancel_pending();
        }
        if let Some(job) = &self.job {
            job.cancel();
            self.cancelling = true;
        } else if self.queue.active() {
            self.notice = self
                .lang()
                .pick("已取消解压", "Extraction cancelled")
                .into();
            self.advance(ctx, Status::Cancelled);
        }
    }

    fn rebuild_plan_cache(&mut self, plan: &ExtractionPlan) {
        self.cached_summary = format_summary(self.lang(), plan.paths.len(), plan.total_bytes);
        self.tree = Tree::new(&plan.paths);
    }

    pub fn pick(&mut self, ctx: &egui::Context) {
        let lang = self.lang();
        if let Some(path) = rfd::FileDialog::new()
            .add_filter(lang.pick("压缩包", "Archives"), ARCHIVE_EXTENSIONS)
            .add_filter(lang.pick("所有文件", "All files"), &["*"])
            .pick_files()
        {
            self.open_many(ctx, path);
        }
    }

    pub fn pick_destination(&mut self, ctx: &egui::Context) {
        if let Some(dir) = rfd::FileDialog::new()
            .set_directory(&self.destination)
            .pick_folder()
        {
            self.set_destination(ctx, dir);
        }
    }

    pub fn can_extract(&self) -> bool {
        !self.finished
            && !self.extracting
            && self.job.is_none()
            && self.plan.as_ref().is_some_and(|pl| {
                self.tree.count > 0
                    && !pl.paths.is_empty()
                    && (pl.encrypted == 0
                        || !self.password.is_empty()
                        || self.tree.count < pl.paths.len())
            })
    }

    pub fn reveal_target(&self) -> Option<PathBuf> {
        let plan = self.plan.as_ref()?;
        let first = plan.paths.first()?;
        let top = first.components().next()?;
        Some(self.destination.join(top))
    }

    fn open_directory(&mut self, dir: PathBuf) {
        let command = if cfg!(target_os = "macos") {
            "open"
        } else {
            "xdg-open"
        };
        if let Err(err) = std::process::Command::new(command).arg(dir).spawn() {
            self.notice = format!("无法打开目标位置：{err}");
        }
    }

    pub fn reveal_output(&mut self) {
        let target = self
            .reveal_target()
            .unwrap_or_else(|| self.destination.clone());
        self.reveal(target);
    }

    pub fn reveal(&mut self, target: PathBuf) {
        #[cfg(target_os = "macos")]
        let spawn = std::process::Command::new("open")
            .arg("-R")
            .arg(&target)
            .spawn();
        #[cfg(not(target_os = "macos"))]
        let spawn = std::process::Command::new("xdg-open")
            .arg(target.parent().unwrap_or(&self.destination))
            .spawn();
        if let Err(err) = spawn {
            self.notice = format!("无法打开目标位置：{err}");
        }
    }
}

fn format_summary(lang: Language, count: usize, total_bytes: u64) -> String {
    if lang.is_en() {
        let unit = if count == 1 { "item" } else { "items" };
        format!("{count} {unit} · {}", format_bytes(total_bytes))
    } else {
        format!("{count} 项 · {}", format_bytes(total_bytes))
    }
}

fn friendly_error(lang: Language, error: &str) -> String {
    if error.contains("加密条目需要密码") {
        return lang
            .pick(
                "所选文件已加密，请输入密码再解压。",
                "Selected files are encrypted. Enter password to extract.",
            )
            .into();
    }
    let hint = if error.contains("分卷") {
        lang.pick(
            "请把所有分卷放在同一文件夹，再打开首卷",
            "Place all volumes in the same folder and open the first part",
        )
    } else if error.contains("密码") || error.contains("password") {
        lang.pick(
            "请检查密码和压缩包是否完整",
            "Check the password and verify the archive is intact",
        )
    } else if error.contains("Permission denied") || error.contains("Operation not permitted") {
        lang.pick(
            "请检查文件权限，或更换解压位置",
            "Check file permissions or choose another destination folder",
        )
    } else if error.contains("No space left") {
        lang.pick(
            "请释放磁盘空间，或更换解压位置",
            "Free up disk space or choose another destination folder",
        )
    } else if error.contains("No such file") {
        lang.pick(
            "找不到文件，请重新选择压缩包",
            "File not found. Please select the archive again",
        )
    } else if error.contains("无法识别") {
        lang.pick(
            "请检查文件格式，确认下载已完成",
            "Check the archive format and ensure the download is complete",
        )
    } else if error.contains("损坏") || error.contains("invalid") {
        lang.pick(
            "请重新下载压缩包后再试",
            "Archive appears corrupted. Re-download and try again",
        )
    } else {
        return error.to_owned();
    };
    if lang.is_en() {
        format!("{hint}. {error}")
    } else {
        format!("{hint}。{error}")
    }
}
