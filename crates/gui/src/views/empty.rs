//! Empty drag-and-drop landing view.

use crate::{icons, state::Window, tone};
use eframe::egui::{self, Align, Layout, RichText, Stroke, StrokeKind, Vec2};

pub fn show(app: &mut Window, ui: &mut egui::Ui, hover: bool) {
    let ctx = ui.ctx().clone();
    let p = tone::palette(&ctx);
    let lang = app.lang();
    let rect = ui.available_rect_before_wrap();

    ui.painter().rect_filled(
        rect,
        f32::from(tone::geometry::RADIUS_LG),
        if hover { p.accent_soft } else { p.bg_surface },
    );
    ui.painter().rect_stroke(
        rect,
        f32::from(tone::geometry::RADIUS_LG),
        Stroke::new(1.5_f32, if hover { p.primary } else { p.border_strong }),
        StrokeKind::Inside,
    );

    ui.vertical_centered(|ui| {
        ui.add_space((rect.height() - 168.0).max(12.0) / 2.0);
        icons::drop_archive(
            ui,
            56.0,
            if hover { p.primary } else { p.ink },
            p.bg_recessed,
        );
        ui.add_space(10.0);
        ui.label(
            RichText::new(if hover {
                lang.pick("松开即可预览 · 支持多选", "Drop to preview · Multi-file")
            } else {
                lang.pick("把压缩包拖到这里", "Drop archives here")
            })
            .size(tone::typography::TEXT_XL)
            .color(p.ink)
            .strong(),
        );
        ui.add_space(3.0);
        ui.label(
            RichText::new(lang.pick(
                "ZIP · 7z · RAR 分卷 · TAR · GZ · XZ · BZ2",
                "ZIP · 7z · Split RAR · TAR · GZ · XZ · BZ2",
            ))
            .size(tone::typography::TEXT_XS)
            .color(p.ink_muted),
        );
        ui.add_space(14.0);
        if ui
            .add(tone::primary_button(
                lang.pick("选择文件", "Choose Files"),
                p,
            ))
            .clicked()
        {
            app.pick(&ctx);
        }
    });

    // Right-aligned single-line top-right strip so "偏好设置" / "Settings" never wraps.
    let strip = egui::Rect::from_min_size(
        rect.right_top() + Vec2::new(-160.0, 8.0),
        Vec2::new(150.0, 26.0),
    );
    ui.scope_builder(
        egui::UiBuilder::new()
            .max_rect(strip)
            .layout(Layout::right_to_left(Align::Center)),
        |ui| super::settings_button(app, ui),
    );
}
