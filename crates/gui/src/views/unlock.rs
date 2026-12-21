//! Dedicated password unlock view for encrypted-header 7z and RAR archives.

use crate::{icons, state::Window, tone};
use eframe::egui::{self, Margin, RichText, Stroke};

pub fn show(app: &mut Window, ui: &mut egui::Ui) {
    let ctx = ui.ctx().clone();
    let p = tone::palette(&ctx);
    let rect = ui.available_rect_before_wrap();

    egui::Frame::new()
        .fill(p.bg_surface)
        .stroke(Stroke::new(1.0_f32, p.border))
        .corner_radius(tone::geometry::RADIUS_MD)
        .inner_margin(Margin::symmetric(20, 18))
        .show(ui, |ui| {
            ui.set_min_size(egui::vec2(
                ui.available_width(),
                (rect.height() - 4.0).max(160.0),
            ));
            ui.vertical_centered(|ui| {
                ui.add_space(((rect.height() - 178.0) / 2.0).max(8.0));
                let (well_rect, _) =
                    ui.allocate_exact_size(egui::vec2(44.0, 44.0), egui::Sense::hover());
                ui.painter()
                    .circle_filled(well_rect.center(), 22.0, p.bg_recessed);
                let mut child = ui.new_child(egui::UiBuilder::new().max_rect(
                    egui::Rect::from_center_size(well_rect.center(), egui::vec2(20.0, 20.0)),
                ));
                icons::lock(&mut child, 20.0, p.ink);

                ui.add_space(8.0);
                ui.label(
                    RichText::new("文件名已加密")
                        .size(tone::typography::TEXT_LG)
                        .color(p.ink)
                        .strong(),
                );
                ui.label(
                    RichText::new("输入密码解锁文件列表与预览路径")
                        .size(tone::typography::TEXT_XS)
                        .color(p.ink_muted),
                );
                ui.add_space(12.0);

                ui.horizontal(|ui| {
                    let row_w = 270.0_f32.min(ui.available_width());
                    let pad = ((ui.available_width() - row_w) / 2.0).max(0.0);
                    ui.add_space(pad);
                    ui.label(
                        RichText::new("密码")
                            .size(tone::typography::TEXT_SM)
                            .color(p.ink_muted),
                    );
                    let response = ui.add(
                        egui::TextEdit::singleline(&mut *app.password)
                            .password(true)
                            .hint_text("输入压缩包密码")
                            .desired_width((row_w - 118.0).max(120.0)),
                    );
                    if response.changed() {
                        app.plan = None;
                        app.job = None;
                        app.finished = false;
                        app.notice.clear();
                    }
                    let enter =
                        response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    if ui
                        .add_enabled(
                            !app.password.is_empty() && app.job.is_none(),
                            tone::primary_button("解锁预览", p),
                        )
                        .clicked()
                        || enter && !app.password.is_empty()
                    {
                        app.start(&ctx, true);
                    }
                });
            });
        });
}
