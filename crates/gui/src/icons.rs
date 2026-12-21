//! Crisp `1.35px`–`1.5px`-stroke Tone UI vector icons optically aligned to text cap-height.

use eframe::egui::{
    self, Color32, CornerRadius, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, Vec2,
};

const STROKE_SM: f32 = 1.3;
const STROKE_LG: f32 = 1.5;

fn alloc(ui: &mut egui::Ui, size: f32) -> (Rect, &egui::Painter) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    (rect, ui.painter())
}

fn pt(rect: Rect, x: f32, y: f32) -> Pos2 {
    Pos2::new(
        rect.left() + rect.width() * x,
        rect.top() + rect.height() * y,
    )
}

/// Archive box icon (header).
pub fn archive(ui: &mut egui::Ui, size: f32, color: Color32) {
    let (r, p) = alloc(ui, size);
    let s = Stroke::new(STROKE_SM, color);
    let lid = Rect::from_min_max(pt(r, 0.12, 0.18), pt(r, 0.88, 0.38));
    let body = Rect::from_min_max(pt(r, 0.18, 0.38), pt(r, 0.82, 0.84));
    p.rect_stroke(lid, CornerRadius::same(2), s, StrokeKind::Middle);
    p.rect_stroke(body, CornerRadius::same(2), s, StrokeKind::Middle);
    p.line_segment([pt(r, 0.40, 0.57), pt(r, 0.60, 0.57)], s);
}

/// Dropzone tray + downward arrow icon.
pub fn drop_archive(ui: &mut egui::Ui, size: f32, color: Color32, well: Color32) {
    let (r, p) = alloc(ui, size);
    p.circle_filled(r.center(), size * 0.48, well);
    let s = Stroke::new(STROKE_LG, color);
    p.line_segment([pt(r, 0.50, 0.28), pt(r, 0.50, 0.58)], s);
    p.add(Shape::line(
        vec![pt(r, 0.37, 0.47), pt(r, 0.50, 0.60), pt(r, 0.63, 0.47)],
        s,
    ));
    p.add(Shape::line(
        vec![
            pt(r, 0.28, 0.57),
            pt(r, 0.28, 0.72),
            pt(r, 0.72, 0.72),
            pt(r, 0.72, 0.57),
        ],
        s,
    ));
}

/// Folder icon (directory rows).
pub fn folder(ui: &mut egui::Ui, size: f32, color: Color32) {
    let (r, p) = alloc(ui, size);
    let s = Stroke::new(STROKE_SM, color);
    p.add(Shape::closed_line(
        vec![
            pt(r, 0.14, 0.22),
            pt(r, 0.42, 0.22),
            pt(r, 0.50, 0.32),
            pt(r, 0.86, 0.32),
            pt(r, 0.86, 0.78),
            pt(r, 0.14, 0.78),
        ],
        s,
    ));
}

/// File document icon (preview list rows).
pub fn file(ui: &mut egui::Ui, size: f32, color: Color32) {
    let (r, p) = alloc(ui, size);
    let s = Stroke::new(STROKE_SM, color);
    p.add(Shape::closed_line(
        vec![
            pt(r, 0.22, 0.14),
            pt(r, 0.58, 0.14),
            pt(r, 0.78, 0.34),
            pt(r, 0.78, 0.84),
            pt(r, 0.22, 0.84),
        ],
        s,
    ));
    p.add(Shape::line(
        vec![pt(r, 0.58, 0.14), pt(r, 0.58, 0.34), pt(r, 0.78, 0.34)],
        s,
    ));
}

/// Padlock icon (password unlock view & encrypted controls).
pub fn lock(ui: &mut egui::Ui, size: f32, color: Color32) {
    let (r, p) = alloc(ui, size);
    let s = Stroke::new(STROKE_SM, color);
    let body = Rect::from_min_max(pt(r, 0.20, 0.46), pt(r, 0.80, 0.84));
    p.rect_stroke(body, CornerRadius::same(2), s, StrokeKind::Middle);
    p.add(Shape::line(
        vec![
            pt(r, 0.32, 0.46),
            pt(r, 0.32, 0.30),
            pt(r, 0.40, 0.20),
            pt(r, 0.60, 0.20),
            pt(r, 0.68, 0.30),
            pt(r, 0.68, 0.46),
        ],
        s,
    ));
    p.circle_filled(pt(r, 0.50, 0.65), (size * 0.06).max(1.1), color);
}

/// Warning triangle icon (encoding ambiguity / error notice).
pub fn warning(ui: &mut egui::Ui, size: f32, color: Color32) {
    let (r, p) = alloc(ui, size);
    // Center the stroked triangle, including the apex join above the tip.
    let r = r.translate(Vec2::Y * size * 0.05);
    let s = Stroke::new(STROKE_SM, color);
    p.add(Shape::closed_line(
        vec![pt(r, 0.50, 0.16), pt(r, 0.86, 0.80), pt(r, 0.14, 0.80)],
        s,
    ));
    p.line_segment([pt(r, 0.50, 0.40), pt(r, 0.50, 0.58)], s);
    p.circle_filled(pt(r, 0.50, 0.69), (size * 0.055).max(1.0), color);
}

/// Checkmark circle icon (extraction completed).
pub fn check(ui: &mut egui::Ui, size: f32, color: Color32) {
    let (r, p) = alloc(ui, size);
    let s = Stroke::new(STROKE_SM, color);
    p.circle_stroke(r.center(), size * 0.38, s);
    p.add(Shape::line(
        vec![pt(r, 0.34, 0.50), pt(r, 0.46, 0.62), pt(r, 0.68, 0.38)],
        s,
    ));
}
