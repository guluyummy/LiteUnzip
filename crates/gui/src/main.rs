mod fonts;
#[cfg(test)]
mod gui_tests;
mod job;

use eframe::egui::{self, Color32, RichText, Vec2};
use job::{Job, Outcome, Request};
use std::path::{Path, PathBuf};
use zeroize::Zeroizing;
use zip_names::{ArchiveFormat, ExtractionPlan};

const TEAL: Color32 = Color32::from_rgb(0, 105, 98);
const MUTED: Color32 = Color32::from_rgb(79, 98, 112);
const RED: Color32 = Color32::from_rgb(169, 54, 38);
const BG: Color32 = Color32::from_rgb(244, 247, 249);

fn main() -> eframe::Result {
    let initial = std::env::args_os()
        .skip(1)
        .map(PathBuf::from)
        .find(|p| p.is_file());
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([620., 530.])
            .with_min_inner_size([510., 460.]),
        ..Default::default()
    };
    eframe::run_native(
        "轻解压",
        options,
        Box::new(move |cc| {
            let ctx = &cc.egui_ctx;
            if !fonts::install(ctx) {
                let msg =
                    "No Chinese font found. Set ZIP_GUI_FONT to a Chinese TTF, OTF or TTC file.";
                rfd::MessageDialog::new()
                    .set_title("Zip GUI")
                    .set_description(msg)
                    .show();
                return Err(std::io::Error::other(msg).into());
            }
            ctx.set_visuals(egui::Visuals::light());
            ctx.style_mut(|style| {
                style.spacing.item_spacing = Vec2::new(9., 8.);
                style.spacing.button_padding = Vec2::new(12., 7.);
                style.visuals.panel_fill = BG;
                style.visuals.selection.bg_fill = Color32::from_rgb(173, 222, 216);
                style.visuals.override_text_color = Some(Color32::from_rgb(29, 49, 61));
                for (kind, size) in &mut style.text_styles {
                    size.size = if *kind == egui::TextStyle::Heading {
                        22.
                    } else {
                        15.
                    };
                }
            });
            let mut app = Window::default();
            if let Some(path) = initial {
                app.open(ctx, path);
            }
            Ok(Box::new(app))
        }),
    )
}

#[derive(Default)]
struct Window {
    path: PathBuf,
    destination: PathBuf,
    encoding: Option<&'static str>,
    detected: Option<&'static str>,
    candidates: Vec<&'static str>,
    password: Zeroizing<String>,
    locked: bool,
    plan: Option<ExtractionPlan>,
    format: Option<ArchiveFormat>,
    job: Option<Job>,
    extracting: bool,
    cancelling: bool,
    closing: bool,
    finished: bool,
    notice: String,
}

fn bytes(n: u64) -> String {
    for (unit, factor) in [("GiB", 1 << 30), ("MiB", 1 << 20), ("KiB", 1 << 10)] {
        if n >= factor {
            return format!("{:.1} {unit}", n as f64 / factor as f64);
        }
    }
    format!("{n} B")
}

fn primary(label: &str) -> egui::Button<'_> {
    egui::Button::new(RichText::new(label).color(Color32::WHITE).strong())
        .fill(TEAL)
        .corner_radius(8)
        .min_size(Vec2::new(110., 36.))
}

impl Window {
    fn open(&mut self, ctx: &egui::Context, path: PathBuf) {
        if self.extracting {
            return;
        }
        let destination = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."))
            .to_owned();
        *self = Self {
            path,
            destination,
            ..Default::default()
        };
        self.start(ctx, true);
    }

    fn start(&mut self, ctx: &egui::Context, preview: bool) {
        if self.extracting || self.path.as_os_str().is_empty() {
            return;
        }
        self.notice.clear();
        self.finished = false;
        self.cancelling = false;
        self.extracting = !preview;
        if preview {
            self.plan = None;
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

    fn receive(&mut self, ctx: &egui::Context) {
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
                self.plan = Some(plan);
            }
            Outcome::PasswordRequired => {
                self.locked = true;
                self.format = Some(ArchiveFormat::SevenZ);
                self.notice = "文件名已加密，请输入密码后预览。".into();
            }
            Outcome::Cancelled => self.notice = "已取消解压".into(),
            Outcome::Error(error) => self.notice = error,
        }
        if self.closing {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    fn pick(&mut self, ctx: &egui::Context) {
        if let Some(path) = rfd::FileDialog::new()
            .add_filter("ZIP / 7z", &["zip", "7z"])
            .add_filter("所有文件", &["*"])
            .pick_file()
        {
            self.open(ctx, path);
        }
    }

    fn empty(&mut self, ui: &mut egui::Ui, hover: bool) {
        let ctx = ui.ctx().clone();
        ui.add_space(10.);
        let rect = ui.available_rect_before_wrap().shrink2(Vec2::new(0., 12.));
        let tint = Color32::from_rgb(223, 244, 239);
        ui.painter()
            .rect_filled(rect, 16., if hover { tint } else { Color32::WHITE });
        ui.painter().rect_stroke(
            rect,
            16.,
            egui::Stroke::new(
                1.5_f32,
                if hover {
                    TEAL
                } else {
                    Color32::from_rgb(194, 213, 215)
                },
            ),
            egui::StrokeKind::Inside,
        );
        ui.vertical_centered(|ui| {
            ui.add_space((rect.height() - 202.).max(0.) / 2.);
            let (box_rect, _) = ui.allocate_exact_size(Vec2::splat(78.), egui::Sense::hover());
            let p = ui.painter();
            let c = box_rect.center();
            p.circle_filled(c, 38., tint);
            let stroke = egui::Stroke::new(3_f32, TEAL);
            let pt = |x, y| c + Vec2::new(x, y);
            p.line_segment([pt(0., -19.), pt(0., 6.)], stroke);
            p.add(egui::Shape::line(
                vec![pt(-10., -4.), pt(0., 6.), pt(10., -4.)],
                stroke,
            ));
            p.add(egui::Shape::line(
                vec![pt(-19., 4.), pt(-19., 17.), pt(19., 17.), pt(19., 4.)],
                stroke,
            ));
            ui.heading(if hover {
                "松开即可预览"
            } else {
                "把压缩包拖到这里"
            });
            ui.colored_label(MUTED, "支持 ZIP 和 7z  ·  自动识别文件名编码");
            ui.add_space(10.);
            if ui.add(primary("选择文件")).clicked() {
                self.pick(&ctx);
            }
        });
    }

    fn controls(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        ui.horizontal(|ui| {
            ui.colored_label(MUTED, "解压到");
            let dest = self.destination.display().to_string();
            ui.add_sized(
                [ui.available_width() - 85., 30.],
                egui::Label::new(&dest).truncate(),
            )
            .on_hover_text(&dest);
            if ui.button("更改").clicked()
                && let Some(dir) = rfd::FileDialog::new()
                    .set_directory(&self.destination)
                    .pick_folder()
            {
                self.destination = dir;
                self.start(&ctx, true);
            }
        });
        if self.format == Some(ArchiveFormat::Zip)
            || self.plan.is_none() && !self.locked && self.job.is_none()
        {
            let before = self.encoding;
            ui.horizontal(|ui| {
                ui.colored_label(MUTED, "文件名");
                let auto = self
                    .detected
                    .map_or("自动检测".to_owned(), |s| format!("自动 · {s}"));
                egui::ComboBox::from_id_salt("encoding")
                    .width(150.)
                    .selected_text(self.encoding.unwrap_or(&auto))
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut self.encoding, None, auto);
                        let mut choices = self.candidates.clone();
                        for codec in ["UTF-8", "GBK", "GB18030", "Big5", "Shift_JIS"] {
                            if !choices.contains(&codec) {
                                choices.push(codec);
                            }
                        }
                        for code in choices {
                            ui.selectable_value(&mut self.encoding, Some(code), code);
                        }
                    });
                if !self.candidates.is_empty() && self.encoding.is_none() {
                    let hint = format!("编码有歧义 · {}", self.candidates.join(" / "));
                    ui.add(
                        egui::Label::new(RichText::new(&hint).color(Color32::from_rgb(153, 85, 0)))
                            .truncate(),
                    )
                    .on_hover_text(hint);
                }
            });
            if self.encoding != before {
                self.start(&ctx, true);
            }
        } else if self.format == Some(ArchiveFormat::SevenZ) {
            ui.colored_label(MUTED, "文件名编码    UTF-16LE  ·  7z 原生 Unicode");
        }
        if !self.finished && (self.locked || self.plan.as_ref().is_some_and(|p| p.encrypted > 0)) {
            ui.horizontal(|ui| {
                ui.colored_label(MUTED, "密码");
                let response = ui.add(
                    egui::TextEdit::singleline(&mut *self.password)
                        .password(true)
                        .hint_text("输入压缩包密码")
                        .desired_width(220.),
                );
                if self.locked && response.changed() {
                    self.plan = None;
                    self.job = None;
                    self.finished = false;
                    self.notice.clear();
                }
                if self.locked && self.plan.is_none() {
                    let enter =
                        response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    if ui
                        .add_enabled(
                            !self.password.is_empty() && self.job.is_none(),
                            egui::Button::new("解锁预览"),
                        )
                        .clicked()
                        || enter && !self.password.is_empty()
                    {
                        self.start(&ctx, true);
                    }
                }
            });
        }
    }

    fn footer(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        if self.extracting {
            let job = self.job.as_ref().unwrap();
            let (done, total) = job.progress();
            ui.horizontal(|ui| {
                let text = if total == 0 {
                    "正在准备解压…".to_owned()
                } else {
                    format!(
                        "{} / {}   ·   {}%",
                        bytes(done),
                        bytes(total),
                        u128::from(done) * 100 / u128::from(total)
                    )
                };
                ui.add(
                    egui::ProgressBar::new(done as f32 / total.max(1) as f32)
                        .desired_width(ui.available_width() - 105.)
                        .desired_height(23.)
                        .fill(TEAL)
                        .text(text),
                );
                if ui
                    .add_enabled(
                        !self.cancelling,
                        egui::Button::new(if self.cancelling {
                            "取消中…"
                        } else {
                            "取消"
                        }),
                    )
                    .clicked()
                {
                    job.cancel();
                    self.cancelling = true;
                }
            });
            return;
        }
        if !self.notice.is_empty() {
            egui::ScrollArea::vertical()
                .id_salt("notice")
                .max_height(55.)
                .show(ui, |ui| {
                    ui.colored_label(RED, &self.notice);
                });
        }
        ui.horizontal(|ui| {
            if let Some(p) = &self.plan {
                let text = if self.finished {
                    "解压完成"
                } else if p.paths.is_empty() {
                    "没有可解压的文件"
                } else {
                    "解压预览"
                };
                ui.label(RichText::new(text).strong().color(TEAL));
                ui.colored_label(
                    MUTED,
                    format!("{} 项  ·  {}", p.paths.len(), bytes(p.total_bytes)),
                );
            } else if self.job.is_some() {
                ui.spinner();
                ui.label("正在生成预览…");
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if self.finished || (self.plan.is_none() && self.job.is_none() && !self.locked) {
                    if ui.button("重新预览").clicked() {
                        self.start(&ctx, true);
                    }
                } else {
                    let ready = self.job.is_none()
                        && self.plan.as_ref().is_some_and(|p| {
                            !p.paths.is_empty() && (p.encrypted == 0 || !self.password.is_empty())
                        });
                    if ui.add_enabled(ready, primary("智能解压")).clicked() {
                        self.start(&ctx, false);
                    }
                }
            });
        });
    }

    fn render(&mut self, ctx: &egui::Context) {
        self.receive(ctx);
        if self.extracting && ctx.input(|i| i.viewport().close_requested()) {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.closing = true;
            self.cancelling = true;
            self.job.as_ref().unwrap().cancel();
        }
        let hover = ctx.input(|i| !i.raw.hovered_files.is_empty()) && !self.extracting;
        if !self.extracting
            && let Some(path) =
                ctx.input(|i| i.raw.dropped_files.iter().find_map(|f| f.path.clone()))
        {
            self.open(ctx, path);
        }
        let loaded = !self.path.as_os_str().is_empty();
        if loaded {
            egui::TopBottomPanel::bottom("actions")
                .frame(egui::Frame::new().fill(Color32::WHITE).inner_margin(16))
                .show(ctx, |ui| self.footer(ui));
        }
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(BG).inner_margin(20))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.heading(RichText::new("轻解压").strong());
                    if loaded {
                        let name = self.path.file_name().unwrap_or_default().to_string_lossy();
                        ui.add_sized(
                            [ui.available_width() - 110., 32.],
                            egui::Label::new(name.as_ref()).truncate(),
                        )
                        .on_hover_text(self.path.display().to_string());
                        if ui
                            .add_enabled(!self.extracting, egui::Button::new("换文件"))
                            .clicked()
                        {
                            self.pick(ctx);
                        }
                    } else {
                        ui.colored_label(MUTED, "ZIP  /  7z");
                    }
                });
                if !loaded {
                    self.empty(ui, hover);
                    return;
                }
                ui.add_enabled_ui(!self.extracting, |ui| self.controls(ui));
                if hover {
                    ui.colored_label(TEAL, "松开以更换压缩包");
                }
                if let Some(plan) = &self.plan {
                    egui::Frame::new()
                        .fill(Color32::WHITE)
                        .corner_radius(10)
                        .inner_margin(12)
                        .show(ui, |ui| {
                            ui.set_min_width(ui.available_width());
                            ui.horizontal(|ui| {
                                ui.strong(if self.finished {
                                    "已解压路径"
                                } else {
                                    "预计输出路径"
                                });
                                if plan.skipped > 0 {
                                    ui.colored_label(
                                        MUTED,
                                        format!("已忽略 {} 项元数据", plan.skipped),
                                    );
                                }
                            });
                            ui.separator();
                            egui::ScrollArea::vertical()
                                .id_salt("paths")
                                .auto_shrink([false, false])
                                .show_rows(ui, 22., plan.paths.len(), |ui, range| {
                                    for i in range {
                                        let path = plan.paths[i].display().to_string();
                                        ui.horizontal(|ui| {
                                            ui.add_sized(
                                                [40., 22.],
                                                egui::Label::new(
                                                    RichText::new((i + 1).to_string()).color(MUTED),
                                                ),
                                            );
                                            ui.add(egui::Label::new(&path).truncate())
                                                .on_hover_text(path);
                                        });
                                    }
                                });
                        });
                }
            });
    }
}

impl eframe::App for Window {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        self.render(ctx);
    }
}
