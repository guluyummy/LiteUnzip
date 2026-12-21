//! Empty drag-and-drop landing view.

use crate::{icons, state::Window, tone};
use eframe::egui::{self, RichText, Stroke, StrokeKind, Vec2};

pub fn show(app: &mut Window, ui: &mut egui::Ui, hover: bool) {
    let ctx = ui.ctx().clone();
    let p = tone::palette(&ctx);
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
                "松开即可预览"
            } else {
                "把压缩包拖到这里"
            })
            .size(tone::typography::TEXT_XL)
            .color(p.ink)
            .strong(),
        );
        ui.add_space(3.0);
        ui.label(
            RichText::new("支持 ZIP · 7z · RAR（含分卷）  ·  自动识别文件名编码")
                .size(tone::typography::TEXT_XS)
                .color(p.ink_muted),
        );
        ui.add_space(14.0);
        if ui.add(tone::primary_button("选择文件", p)).clicked() {
            app.pick(&ctx);
        }
    });

    // Reserve full rect so parent layout stays stable.
    let _ = Vec2::ZERO;
}
