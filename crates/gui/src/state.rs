//! Application state machine, actions, and pre-formatted display caches.

use crate::job::{Job, Outcome, Request};
use eframe::egui;
use std::path::{Path, PathBuf};
use zeroize::Zeroizing;
use zip_names::{ArchiveFormat, ExtractionPlan};

#[derive(Default)]
pub struct Window {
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
    pub cached_rows: Vec<(String, bool)>,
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
            ArchiveFormat::Zip => "ZIP".into(),
            ArchiveFormat::SevenZ => "7z".into(),
            ArchiveFormat::Rar => {
                let vols = self.plan.as_ref().map_or(1, |p| p.volumes);
                if vols > 1 {
                    format!("RAR · {vols} 卷")
                } else {
                    "RAR".into()
                }
            }
        })
    }

    pub fn open(&mut self, ctx: &egui::Context, path: PathBuf) {
        if self.extracting {
            return;
        }
        let destination = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."))
            .to_owned();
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
            cached_name,
            cached_path,
            cached_dest,
            ..Default::default()
        };
        self.start(ctx, true);
    }

    pub fn set_destination(&mut self, ctx: &egui::Context, dir: PathBuf) {
        self.cached_dest = dir.display().to_string();
        self.destination = dir;
        self.start(ctx, true);
    }

    pub fn start(&mut self, ctx: &egui::Context, preview: bool) {
        if self.extracting || self.path.as_os_str().is_empty() {
            return;
        }
        self.notice.clear();
        self.finished = false;
        self.cancelling = false;
        self.extracting = !preview;
        if preview {
            self.plan = None;
            self.cached_rows.clear();
            self.cached_summary.clear();
        }
        self.job = Some(Job::start(
            Request {
                path: self.path.clone(),
                destination: self.destination.clone(),
                encoding: self.encoding,
                password: self.password.clone(),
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
        self.cancelling = false;
        match result {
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
                self.plan = Some(plan);
            }
            Outcome::PasswordRequired(format) => {
                self.locked = true;
                self.format = Some(format);
                self.notice = "文件名已加密，请输入密码后预览。".into();
            }
            Outcome::Cancelled => self.notice = "已取消解压".into(),
            Outcome::Error(error) => self.notice = error,
        }
        if self.closing {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    fn rebuild_plan_cache(&mut self, plan: &ExtractionPlan) {
        self.cached_summary = format!(
            "{} 项 · {}",
            plan.paths.len(),
            format_bytes(plan.total_bytes)
        );
        self.cached_rows = plan
            .paths
            .iter()
            .enumerate()
            .map(|(idx, p)| {
                let is_dir = plan
                    .paths
                    .get(idx + 1)
                    .is_some_and(|next| next.starts_with(p));
                (p.display().to_string(), is_dir)
            })
            .collect();
    }

    pub fn pick(&mut self, ctx: &egui::Context) {
        if let Some(path) = rfd::FileDialog::new()
            .add_filter("ZIP / 7z / RAR", &["zip", "7z", "rar"])
            .add_filter("所有文件", &["*"])
            .pick_file()
        {
            self.open(ctx, path);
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
                !pl.paths.is_empty() && (pl.encrypted == 0 || !self.password.is_empty())
            })
    }

    pub fn reveal_target(&self) -> Option<PathBuf> {
        let plan = self.plan.as_ref()?;
        let first = plan.paths.first()?;
        let top = first.components().next()?;
        Some(self.destination.join(top))
    }

    pub fn reveal_output(&mut self) {
        let target = self
            .reveal_target()
            .unwrap_or_else(|| self.destination.clone());
        #[cfg(target_os = "macos")]
        let spawn = std::process::Command::new("open")
            .arg("-R")
            .arg(&target)
            .spawn();
        #[cfg(not(target_os = "macos"))]
        let spawn = std::process::Command::new("xdg-open")
            .arg(&self.destination)
            .spawn();
        if let Err(err) = spawn {
            self.notice = format!("无法打开目标位置：{err}");
        }
    }
}
