//! Compact bottom action bar: progress, errors, status summary, and primary CTA.

use crate::{
    icons,
    state::{Window, format_bytes},
    tone,
};
use eframe::egui::{self, Align, Layout, RichText};

pub fn show(app: &mut Window, ui: &mut egui::Ui) {
    let ctx = ui.ctx().clone();
    let p = tone::palette(&ctx);

    if app.extracting {
        let job = app.job.as_ref().unwrap();
        let (done, total) = job.progress();
        ui.horizontal(|ui| {
            let text = if total == 0 {
                "正在准备解压…".to_owned()
            } else {
                format!(
                    "{} / {} · {}%",
                    format_bytes(done),
                    format_bytes(total),
                    u128::from(done) * 100 / u128::from(total)
                )
            };
            ui.add(
                egui::ProgressBar::new(done as f32 / total.max(1) as f32)
                    .desired_width((ui.available_width() - 78.0).max(120.0))
                    .desired_height(22.0)
                    .fill(p.primary)
                    .text(
                        RichText::new(text)
                            .size(tone::typography::TEXT_XS)
                            .color(p.ink_on_primary)
                            .monospace(),
                    ),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui
                    .add_enabled(
                        !app.cancelling,
                        tone::secondary_button(
                            if app.cancelling {
                                "取消中…"
                            } else {
                                "取消"
                            },
                            p,
                        ),
                    )
                    .clicked()
                {
                    job.cancel();
                    app.cancelling = true;
                }
            });
        });
        return;
    }

    if !app.notice.is_empty() {
        egui::ScrollArea::vertical()
            .id_salt("notice")
            .max_height(42.0)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    icons::warning(ui, tone::geometry::ICON_SM, p.danger_ink);
                    ui.label(
                        RichText::new(&app.notice)
                            .size(tone::typography::TEXT_XS)
                            .color(p.danger_ink),
                    );
                });
            });
        ui.add_space(4.0);
    }

    ui.allocate_ui_with_layout(
        egui::Vec2::new(ui.available_width(), 30.0),
        Layout::left_to_right(Align::Center),
        |ui| {
            if let Some(plan) = &app.plan {
                let (text, color) = if app.finished {
                    icons::check(ui, tone::geometry::ICON_SM, p.success_ink);
                    ("解压完成", p.success_ink)
                } else if plan.paths.is_empty() {
                    ("没有可解压的文件", p.ink_muted)
                } else {
                    ("解压预览", p.ink)
                };
                ui.label(
                    RichText::new(text)
                        .size(tone::typography::TEXT_CAPTION)
                        .strong()
                        .color(color),
                );
                ui.label(
                    RichText::new(&app.cached_summary)
                        .size(tone::typography::TEXT_CAPTION)
                        .color(p.ink_muted),
                );
            } else if app.job.is_some() {
                ui.spinner();
                ui.label(
                    RichText::new("正在生成预览…")
                        .size(tone::typography::TEXT_CAPTION)
                        .color(p.ink_muted),
                );
            } else if app.locked {
                icons::lock(ui, tone::geometry::ICON_SM, p.ink_muted);
                ui.label(
                    RichText::new("等待输入密码")
                        .size(tone::typography::TEXT_CAPTION)
                        .color(p.ink_muted),
                );
            }

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if app.finished {
                    #[cfg(target_os = "macos")]
                    let reveal_label = "在 Finder 中显示";
                    #[cfg(not(target_os = "macos"))]
                    let reveal_label = "打开目录";
                    if ui.add(tone::primary_button(reveal_label, p)).clicked() {
                        app.reveal_output();
                    }
                    if ui.add(tone::secondary_button("重新预览", p)).clicked() {
                        app.start(&ctx, true);
                    }
                } else if app.plan.is_none() && app.job.is_none() && !app.locked {
                    if ui.add(tone::secondary_button("重新预览", p)).clicked() {
                        app.start(&ctx, true);
                    }
                } else {
                    let ready = app.can_extract();
                    if ui
                        .add_enabled(ready, tone::primary_button("智能解压", p))
                        .clicked()
                    {
                        app.start(&ctx, false);
                    }
                }
            });
        },
    );
}
