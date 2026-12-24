//! Keep the preferences and editor across Window::open resets. Call show each frame.
use crate::tone;
use eframe::egui::{self, ThemePreference};
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

pub const ENCODINGS: &[&str] = &[
    "UTF-8",
    "GBK",
    "GB18030",
    "Big5",
    "Shift_JIS",
    "windows-1252",
];
const HEADER: &str = "zip-gui-preferences-v1";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Preferences {
    pub theme: ThemePreference,
    pub default_directory: Option<PathBuf>,
    pub open_on_finish: bool,
    pub close_on_finish: bool,
    pub filter_metadata: bool,
    pub encoding: Option<&'static str>,
    pub collapse_duplicate_dirs: bool,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            theme: ThemePreference::System,
            default_directory: None,
            open_on_finish: false,
            close_on_finish: false,
            filter_metadata: true,
            encoding: None,
            collapse_duplicate_dirs: false,
        }
    }
}

fn settings_path() -> io::Result<PathBuf> {
    std::env::home_dir()
        .map(|home| home.join("Library/Application Support/local.zipnames.gui/preferences"))
        .ok_or_else(|| io::Error::other("找不到用户主目录"))
}

fn invalid() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "偏好设置格式无效或版本不兼容")
}

impl Preferences {
    pub fn destination_for(&self, archive: &Path) -> PathBuf {
        self.default_directory
            .as_deref()
            .or_else(|| archive.parent().filter(|p| !p.as_os_str().is_empty()))
            .unwrap_or(Path::new("."))
            .to_owned()
    }

    pub fn load() -> io::Result<Self> {
        Self::load_from(&settings_path()?)
    }

    pub fn save(&self) -> io::Result<()> {
        self.save_to(&settings_path()?)
    }

    fn load_from(path: &Path) -> io::Result<Self> {
        let data = match fs::read_to_string(path) {
            Ok(data) => data,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(e) => return Err(e),
        };
        // The entire remainder is the directory, including any newlines or spaces.
        let (fields, directory) = data.split_once('\n').ok_or_else(invalid)?;
        let mut fields = fields.split(' ');
        if fields.next() != Some(HEADER) {
            return Err(invalid());
        }
        let theme = match fields.next() {
            Some("system") => ThemePreference::System,
            Some("light") => ThemePreference::Light,
            Some("dark") => ThemePreference::Dark,
            _ => return Err(invalid()),
        };
        let encoding = match fields.next() {
            Some("auto") => None,
            Some(name) => Some(
                ENCODINGS
                    .iter()
                    .copied()
                    .find(|&s| s == name)
                    .ok_or_else(invalid)?,
            ),
            None => return Err(invalid()),
        };
        let mut flag = || {
            fields
                .next()
                .and_then(|s| s.parse::<bool>().ok())
                .ok_or_else(invalid)
        };
        let prefs = Self {
            theme,
            encoding,
            open_on_finish: flag()?,
            close_on_finish: flag()?,
            filter_metadata: flag()?,
            collapse_duplicate_dirs: flag()?,
            default_directory: (!directory.is_empty()).then(|| PathBuf::from(directory)),
        };
        if fields.next().is_some()
            || directory.contains('\0')
            || prefs
                .default_directory
                .as_ref()
                .is_some_and(|p| !p.is_absolute())
        {
            return Err(invalid());
        }
        Ok(prefs)
    }

    fn save_to(&self, path: &Path) -> io::Result<()> {
        let theme = match self.theme {
            ThemePreference::System => "system",
            ThemePreference::Light => "light",
            ThemePreference::Dark => "dark",
        };
        let directory = match &self.default_directory {
            None => "",
            Some(dir) if dir.is_absolute() => dir.to_str().ok_or_else(invalid)?,
            _ => return Err(invalid()),
        };
        if directory.contains('\0') || self.encoding.is_some_and(|s| !ENCODINGS.contains(&s)) {
            return Err(invalid());
        }
        fs::create_dir_all(path.parent().ok_or_else(invalid)?)?;
        // Refuse to replace an unrelated file or preferences from a newer app.
        Self::load_from(path)?;
        let temp = path.with_extension(format!("{}.tmp", std::process::id()));
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&temp)?;
        let result = (|| {
            write!(
                file,
                "{HEADER} {theme} {} {} {} {} {}\n{directory}",
                self.encoding.unwrap_or("auto"),
                self.open_on_finish,
                self.close_on_finish,
                self.filter_metadata,
                self.collapse_duplicate_dirs
            )?;
            file.sync_all()?;
            fs::rename(&temp, path)
        })();
        if result.is_err() {
            let _ = fs::remove_file(temp);
        }
        result
    }
}

#[derive(Default)]
pub struct PreferencesWindow {
    draft: Option<Preferences>,
    error: Option<String>,
}

impl PreferencesWindow {
    pub fn is_open(&self) -> bool {
        self.draft.is_some()
    }

    pub fn open(&mut self, prefs: &Preferences) {
        self.draft = Some(prefs.clone());
        self.error = None;
    }

    /// Returns true on successful save. Escape and the close button discard edits.
    pub fn show(&mut self, ctx: &egui::Context, prefs: &mut Preferences) -> bool {
        let Some(draft) = self.draft.as_mut() else {
            return false;
        };
        let p = tone::palette(ctx);
        let mut open = true;
        let mut save = false;
        egui::Window::new("偏好设置")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .default_width(310.0)
            .show(ctx, |ui| {
                let height = (ctx.content_rect().height() - 124.0).max(80.0);
                egui::ScrollArea::vertical()
                    .max_height(height)
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label("外观");
                            for (theme, label) in [
                                (ThemePreference::System, "跟随系统"),
                                (ThemePreference::Light, "浅色"),
                                (ThemePreference::Dark, "深色"),
                            ] {
                                ui.selectable_value(&mut draft.theme, theme, label);
                            }
                        });
                        ui.horizontal(|ui| {
                            ui.label("默认目录");
                            if ui.add(tone::secondary_button("选择…", p)).clicked()
                                && let Some(dir) = rfd::FileDialog::new().pick_folder()
                            {
                                draft.default_directory = Some(dir);
                            }
                            if draft.default_directory.is_some() && ui.button("恢复默认").clicked()
                            {
                                draft.default_directory = None;
                            }
                        });
                        let path = draft
                            .default_directory
                            .as_deref()
                            .and_then(Path::to_str)
                            .unwrap_or("压缩包所在目录");
                        ui.add(
                            egui::Label::new(egui::RichText::new(path).color(p.ink_muted))
                                .truncate(),
                        )
                        .on_hover_text(path);
                        ui.horizontal(|ui| {
                            ui.label("ZIP 文件名编码");
                            egui::ComboBox::from_id_salt("preferred_encoding")
                                .selected_text(draft.encoding.unwrap_or("自动检测"))
                                .show_ui(ui, |ui| {
                                    ui.selectable_value(&mut draft.encoding, None, "自动检测");
                                    for &code in ENCODINGS {
                                        ui.selectable_value(&mut draft.encoding, Some(code), code);
                                    }
                                });
                        });
                        ui.checkbox(&mut draft.filter_metadata, "过滤 macOS 元数据");
                        ui.checkbox(&mut draft.collapse_duplicate_dirs, "折叠连续同名目录");
                        ui.checkbox(&mut draft.open_on_finish, "解压成功后打开目录");
                        ui.checkbox(&mut draft.close_on_finish, "解压成功后关闭窗口");
                        if let Some(error) = &self.error {
                            ui.colored_label(p.danger_ink, error);
                        }
                    });
                save = ui.add(tone::primary_button("保存设置", p)).clicked();
            });
        if !open || ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
            self.draft = None;
        } else if save {
            match draft.save() {
                Ok(()) => {
                    ctx.set_theme(draft.theme);
                    *prefs = self.draft.take().unwrap();
                    return true;
                }
                Err(e) => self.error = Some(format!("无法保存设置：{e}")),
            }
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn persists_preferences_without_trimming_paths() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("prefs");
        let mut prefs = Preferences::load_from(&path).unwrap();
        assert_eq!(prefs, Preferences::default());
        assert_eq!(prefs.destination_for(Path::new("a.zip")), Path::new("."));
        prefs.save_to(&path).unwrap();
        prefs = Preferences {
            theme: ThemePreference::Dark,
            default_directory: Some(dir.path().join("中文\n = ")),
            encoding: Some("GBK"),
            open_on_finish: true,
            close_on_finish: true,
            filter_metadata: false,
            collapse_duplicate_dirs: true,
        };
        prefs.save_to(&path).unwrap();
        assert_eq!(Preferences::load_from(&path).unwrap(), prefs);
        fs::write(&path, "unknown").unwrap();
        assert!(prefs.save_to(&path).is_err());
        assert_eq!(fs::read_to_string(path).unwrap(), "unknown");
    }

    #[test]
    fn renders_in_compact_window() {
        let ctx = egui::Context::default();
        tone::apply(&ctx);
        let mut prefs = Preferences::default();
        let mut editor = PreferencesWindow::default();
        editor.open(&prefs);
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(380., 260.),
            )),
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| assert!(!editor.show(ctx, &mut prefs)));
    }
}
