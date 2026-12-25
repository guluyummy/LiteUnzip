//! Keep the preferences and editor across Window::open resets. Call show each frame.
use crate::{i18n::Language, tone};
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
    pub language: Language,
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
            language: Language::Zh,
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
        let open_on_finish = flag()?;
        let close_on_finish = flag()?;
        let filter_metadata = flag()?;
        let collapse_duplicate_dirs = flag()?;
        let language = match fields.next() {
            None => Language::Zh,
            Some(code) => Language::parse(code).ok_or_else(invalid)?,
        };
        let prefs = Self {
            theme,
            language,
            encoding,
            open_on_finish,
            close_on_finish,
            filter_metadata,
            collapse_duplicate_dirs,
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
                "{HEADER} {theme} {} {} {} {} {} {}\n{directory}",
                self.encoding.unwrap_or("auto"),
                self.open_on_finish,
                self.close_on_finish,
                self.filter_metadata,
                self.collapse_duplicate_dirs,
                self.language.as_str(),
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
        let lang = draft.language;
        let p = tone::palette(ctx);
        let prev_theme = draft.theme;
        let prev_lang = draft.language;
        let mut open = true;
        let mut save = false;

        const PAD: f32 = 24.0;
        const ROW_H: f32 = 36.0;
        const ROW_GAP: f32 = 12.0;
        const COL_GAP: f32 = 16.0;
        const BODY_SIZE: f32 = 14.0;
        const TITLE_SIZE: f32 = 17.0;

        // Track viewport width dynamically up to 520px so resizing the window resizes the panel.
        let vp = ctx.content_rect();
        let compact = vp.width() < 544.0 || vp.height() < 420.0;
        let pad = if compact { 16.0 } else { PAD };
        let row_h = if compact { 30.0 } else { ROW_H };
        let row_gap = if compact { 8.0 } else { ROW_GAP };
        let outer_w = 520.0_f32.min((vp.width() - 24.0).max(320.0));
        let inner_w = (outer_w - pad * 2.0).max(272.0);
        let label_w = if inner_w >= 380.0 { 150.0 } else { 96.0 };
        let control_w = (inner_w - label_w - COL_GAP).max(140.0);

        let frame = egui::Frame::window(&ctx.style())
            .fill(p.bg_popover)
            .stroke(egui::Stroke::new(1.0_f32, p.border))
            .corner_radius(tone::geometry::RADIUS_MD)
            .inner_margin(egui::Margin::same(pad as i8));

        egui::Window::new(lang.pick("偏好设置", "Preferences"))
            .id(egui::Id::new("preferences_window"))
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .frame(frame)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .min_width(inner_w)
            .max_width(inner_w)
            .show(ctx, |ui| {
                ui.set_width(inner_w);
                ui.spacing_mut().item_spacing = egui::vec2(8.0, row_gap);

                // Header: 17px bold title + close button
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(lang.pick("偏好设置", "Preferences"))
                            .size(TITLE_SIZE)
                            .color(p.ink)
                            .strong(),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let close_btn = egui::Button::new(
                            egui::RichText::new("×").size(16.0).color(p.ink_muted),
                        )
                        .fill(egui::Color32::TRANSPARENT)
                        .stroke(egui::Stroke::NONE)
                        .min_size(egui::vec2(26.0, 26.0));
                        if ui.add(close_btn).clicked() {
                            open = false;
                        }
                    });
                });

                let max_scroll_h = (vp.height() - pad * 2.0 - 94.0).max(80.0);
                egui::ScrollArea::vertical()
                    .max_height(max_scroll_h)
                    .show(ui, |ui| {
                        ui.set_width(inner_w);
                        ui.spacing_mut().item_spacing.y = row_gap;

                        // Row 1: Theme segmented control
                        pref_row(
                            ui,
                            label_w,
                            COL_GAP,
                            control_w,
                            row_h,
                            lang.pick("外观", "Theme"),
                            BODY_SIZE,
                            p,
                            |ui| {
                                segmented(
                                    ui,
                                    control_w,
                                    &mut draft.theme,
                                    &[
                                        (ThemePreference::System, lang.pick("跟随系统", "System")),
                                        (ThemePreference::Light, lang.pick("浅色", "Light")),
                                        (ThemePreference::Dark, lang.pick("深色", "Dark")),
                                    ],
                                    BODY_SIZE,
                                    p,
                                );
                            },
                        );

                        // Row 2: Language segmented control
                        pref_row(
                            ui,
                            label_w,
                            COL_GAP,
                            control_w,
                            row_h,
                            lang.pick("语言", "Language"),
                            BODY_SIZE,
                            p,
                            |ui| {
                                segmented(
                                    ui,
                                    control_w,
                                    &mut draft.language,
                                    &[(Language::Zh, "中文"), (Language::En, "English")],
                                    BODY_SIZE,
                                    p,
                                );
                            },
                        );

                        // Row 3: Default directory
                        pref_row(
                            ui,
                            label_w,
                            COL_GAP,
                            control_w,
                            row_h,
                            lang.pick("默认目录", "Default folder"),
                            BODY_SIZE,
                            p,
                            |ui| {
                                let path = draft
                                    .default_directory
                                    .as_deref()
                                    .and_then(Path::to_str)
                                    .unwrap_or_else(|| {
                                        lang.pick("压缩包所在目录", "Same folder as archive")
                                    });
                                let reset_w = if draft.default_directory.is_some() {
                                    68.0
                                } else {
                                    0.0
                                };
                                let choose_w = 72.0;
                                let text_w = (control_w - choose_w - reset_w - 12.0).max(60.0);
                                ui.allocate_ui_with_layout(
                                    egui::vec2(text_w, row_h),
                                    egui::Layout::left_to_right(egui::Align::Center),
                                    |ui| {
                                        ui.add(
                                            egui::Label::new(
                                                egui::RichText::new(path)
                                                    .size(BODY_SIZE)
                                                    .color(p.ink_muted),
                                            )
                                            .truncate(),
                                        )
                                        .on_hover_text(path);
                                    },
                                );
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if draft.default_directory.is_some()
                                            && ui
                                                .add(
                                                    tone::secondary_button(
                                                        lang.pick("恢复", "Reset"),
                                                        p,
                                                    )
                                                    .min_size(egui::vec2(56.0, 28.0)),
                                                )
                                                .clicked()
                                        {
                                            draft.default_directory = None;
                                        }
                                        if ui
                                            .add(
                                                tone::secondary_button(
                                                    lang.pick("选择…", "Choose…"),
                                                    p,
                                                )
                                                .min_size(egui::vec2(64.0, 28.0)),
                                            )
                                            .clicked()
                                            && let Some(dir) = rfd::FileDialog::new().pick_folder()
                                        {
                                            draft.default_directory = Some(dir);
                                        }
                                    },
                                );
                            },
                        );

                        // Row 4: ZIP encoding
                        pref_row(
                            ui,
                            label_w,
                            COL_GAP,
                            control_w,
                            row_h,
                            lang.pick("ZIP 文件名编码", "ZIP encoding"),
                            BODY_SIZE,
                            p,
                            |ui| {
                                let auto_label = lang.pick("自动检测", "Auto-detect");
                                egui::ComboBox::from_id_salt("preferred_encoding")
                                    .width(control_w)
                                    .selected_text(
                                        egui::RichText::new(draft.encoding.unwrap_or(auto_label))
                                            .size(BODY_SIZE),
                                    )
                                    .show_ui(ui, |ui| {
                                        ui.selectable_value(
                                            &mut draft.encoding,
                                            None,
                                            egui::RichText::new(auto_label).size(BODY_SIZE),
                                        );
                                        for &code in ENCODINGS {
                                            ui.selectable_value(
                                                &mut draft.encoding,
                                                Some(code),
                                                egui::RichText::new(code).size(BODY_SIZE),
                                            );
                                        }
                                    });
                            },
                        );

                        // Row 5-8: Boolean options aligned on the exact same right column
                        for (label, value, desc) in [
                            (
                                lang.pick("元数据过滤", "Metadata"),
                                &mut draft.filter_metadata,
                                lang.pick("过滤 macOS 元数据", "Skip macOS metadata"),
                            ),
                            (
                                lang.pick("目录整理", "Folders"),
                                &mut draft.collapse_duplicate_dirs,
                                lang.pick("折叠连续同名目录", "Collapse duplicate folders"),
                            ),
                            (
                                lang.pick("完成后打开", "After extract"),
                                &mut draft.open_on_finish,
                                lang.pick("解压成功后打开目录", "Open folder after extraction"),
                            ),
                            (
                                lang.pick("完成后关闭", "Auto close"),
                                &mut draft.close_on_finish,
                                lang.pick("解压成功后关闭窗口", "Close window after extraction"),
                            ),
                        ] {
                            pref_row(
                                ui,
                                label_w,
                                COL_GAP,
                                control_w,
                                row_h,
                                label,
                                BODY_SIZE,
                                p,
                                |ui| {
                                    ui.checkbox(
                                        value,
                                        egui::RichText::new(desc).size(BODY_SIZE).color(p.ink),
                                    );
                                },
                            );
                        }

                        if let Some(error) = &self.error {
                            ui.colored_label(
                                p.danger_ink,
                                egui::RichText::new(error).size(BODY_SIZE),
                            );
                        }
                    });

                // Footer: Save button bottom-right, 120px wide
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    save = ui
                        .add(
                            egui::Button::new(
                                egui::RichText::new(lang.pick("保存设置", "Save"))
                                    .size(BODY_SIZE)
                                    .color(p.ink_on_primary)
                                    .strong(),
                            )
                            .wrap_mode(egui::TextWrapMode::Extend)
                            .fill(p.primary)
                            .stroke(egui::Stroke::NONE)
                            .corner_radius(tone::geometry::RADIUS_SM)
                            .min_size(egui::vec2(120.0, 36.0)),
                        )
                        .clicked();
                });
            });
        // Live-preview theme and window title immediately while editing.
        if draft.theme != prev_theme {
            ctx.set_theme(draft.theme);
            ctx.request_repaint();
        }
        if draft.language != prev_lang {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(
                draft.language.window_title().into(),
            ));
            ctx.request_repaint();
        }
        if !open || ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
            // Revert any live-previewed theme/title changes when discarding edits.
            ctx.set_theme(prefs.theme);
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(
                prefs.language.window_title().into(),
            ));
            ctx.request_repaint();
            self.draft = None;
        } else if save {
            match draft.save() {
                Ok(()) => {
                    ctx.set_theme(draft.theme);
                    ctx.send_viewport_cmd(egui::ViewportCommand::Title(
                        draft.language.window_title().into(),
                    ));
                    ctx.request_repaint();
                    *prefs = self.draft.take().unwrap();
                    return true;
                }
                Err(e) => {
                    self.error = Some(format!(
                        "{}{e}",
                        draft
                            .language
                            .pick("无法保存设置：", "Failed to save settings: ")
                    ))
                }
            }
        }
        false
    }
}

#[allow(clippy::too_many_arguments)]
fn pref_row(
    ui: &mut egui::Ui,
    label_w: f32,
    col_gap: f32,
    control_w: f32,
    row_h: f32,
    label: &str,
    font_size: f32,
    p: &tone::TonePalette,
    content: impl FnOnce(&mut egui::Ui),
) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = col_gap;
        ui.allocate_ui_with_layout(
            egui::vec2(label_w, row_h),
            egui::Layout::right_to_left(egui::Align::Center),
            |ui| {
                ui.set_min_width(label_w);
                ui.label(
                    egui::RichText::new(label)
                        .size(font_size)
                        .color(p.ink_secondary),
                );
            },
        );
        ui.allocate_ui_with_layout(
            egui::vec2(control_w, row_h),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.set_min_width(control_w);
                content(ui);
            },
        );
    });
}

fn segmented<T: Copy + PartialEq>(
    ui: &mut egui::Ui,
    width: f32,
    current: &mut T,
    options: &[(T, &str)],
    font_size: f32,
    p: &tone::TonePalette,
) {
    let height = 32.0;
    let pad = 2.0;
    let (track_rect, _) = ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::hover());
    let painter = ui.painter();
    painter.rect(
        track_rect,
        egui::CornerRadius::same(tone::geometry::RADIUS_SM),
        p.bg_recessed,
        egui::Stroke::new(1.0_f32, p.border),
        egui::StrokeKind::Inside,
    );

    let inner = track_rect.shrink(pad);
    let count = options.len().max(1) as f32;
    let seg_w = inner.width() / count;
    for (idx, &(value, label)) in options.iter().enumerate() {
        let seg_rect = egui::Rect::from_min_size(
            egui::pos2(inner.left() + seg_w * idx as f32, inner.top()),
            egui::vec2(seg_w, inner.height()),
        );
        let resp = ui.interact(
            seg_rect,
            ui.id().with(("seg", idx, label)),
            egui::Sense::click(),
        );
        let selected = *current == value;
        if resp.clicked() {
            *current = value;
        }
        if selected {
            painter.rect(
                seg_rect,
                egui::CornerRadius::same(4),
                p.bg_surface,
                egui::Stroke::new(1.0_f32, p.border_strong),
                egui::StrokeKind::Inside,
            );
        } else if resp.hovered() {
            painter.rect_filled(seg_rect, egui::CornerRadius::same(4), p.bg_hover);
        }
        let color = if selected { p.ink } else { p.ink_muted };
        let galley = painter.layout_no_wrap(
            label.to_owned(),
            egui::FontId::proportional(font_size),
            color,
        );
        let pos = seg_rect.center() - galley.size() / 2.0;
        painter.galley(pos, galley, color);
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
            language: Language::En,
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
