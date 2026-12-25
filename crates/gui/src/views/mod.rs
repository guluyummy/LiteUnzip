//! Compact Tone UI views: empty dropzone, unlock card, preview workspace, and footer.

mod empty;
mod footer;
mod preview;
mod unlock;

use crate::{icons, state::Window, tone};
use eframe::egui::{self, Align, Layout, Margin, RichText, Stroke, Vec2};

// Filenames can be all caps, lowercase with descenders, or mixed scripts.
// Center the rendered run inside its original line, keeping Label selection,
// truncation and hit testing. Never mutate egui's cached galley.
fn path_label(ui: &mut egui::Ui, text: RichText) -> egui::Response {
    let mut galley = egui::WidgetText::from(text).into_galley(
        ui,
        Some(egui::TextWrapMode::Truncate),
        ui.available_width(),
        egui::TextStyle::Body,
    );
    if galley.rows.len() == 1 && galley.mesh_bounds.is_positive() {
        let dy = galley.rect.center().y - galley.mesh_bounds.center().y;
        let shift = (dy * ui.pixels_per_point()).round() / ui.pixels_per_point();
        if shift != 0.0 {
            let line = std::sync::Arc::make_mut(&mut galley);
            line.rows[0].pos.y += shift;
            line.mesh_bounds = line.mesh_bounds.translate(Vec2::Y * shift);
        }
    }
    ui.add(egui::Label::new(galley))
}

pub fn render(app: &mut Window, ctx: &egui::Context) {
    #[cfg(target_os = "macos")]
    crate::mac_open::dispatch(app, ctx);
    let p = tone::palette(ctx);

    if app.job.is_some() && ctx.input(|i| i.viewport().close_requested()) {
        ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
        app.closing = true;
        app.cancel(ctx, true);
    }

    let hover = ctx.input(|i| !i.raw.hovered_files.is_empty()) && !app.closing;
    let dropped = ctx.input(|i| {
        i.raw
            .dropped_files
            .iter()
            .filter_map(|f| f.path.clone())
            .collect::<Vec<_>>()
    });
    app.open_many(ctx, dropped);
    app.receive(ctx);
    if !app.editor.is_open() && !app.closing {
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::Comma)) {
            app.editor.open(&app.prefs);
        } else {
            handle_shortcuts(app, ctx);
        }
    }
    let editing = app.editor.is_open();

    let loaded = app.is_loaded();
    if loaded {
        egui::TopBottomPanel::bottom("actions")
            .show_separator_line(true)
            .frame(
                egui::Frame::new()
                    .fill(p.bg_surface)
                    .inner_margin(Margin::symmetric(14, 10)),
            )
            .show(ctx, |ui| {
                if editing {
                    ui.disable();
                }
                footer::show(app, ui);
            });
    }

    egui::CentralPanel::default()
        .frame(
            egui::Frame::new()
                .fill(p.bg_subtle)
                .inner_margin(Margin::symmetric(14, 12)),
        )
        .show(ctx, |ui| {
            if editing {
                ui.disable();
            }
            if !loaded {
                empty::show(app, ui, hover);
                return;
            }

            header(app, ui, ctx);
            ui.add_space(6.0);

            if hover {
                egui::Frame::new()
                    .fill(p.accent_soft)
                    .stroke(Stroke::new(1.0_f32, p.primary))
                    .corner_radius(tone::geometry::RADIUS_SM)
                    .inner_margin(Margin::symmetric(10, 5))
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.label(
                            RichText::new(if app.queuing() {
                                app.lang().pick("松开以加入队列", "Drop to add to queue")
                            } else {
                                app.lang().pick(
                                    "松开以预览压缩包 · 支持多选",
                                    "Drop to preview · Multi-file",
                                )
                            })
                            .size(tone::typography::TEXT_XS)
                            .color(p.ink),
                        );
                    });
                ui.add_space(4.0);
            }

            if app.locked && app.plan.is_none() {
                ui.add_enabled_ui(app.job.is_none(), |ui| unlock::show(app, ui));
            } else {
                preview::show(app, ui);
            }
        });
    if app.editor.is_open() {
        let old = app.prefs.clone();
        if app.editor.show(ctx, &mut app.prefs) {
            app.preferences_changed(ctx, &old);
        }
    }
    if !app.editor.is_open() && std::mem::take(&mut app.close_pending) && app.prefs.close_on_finish
    {
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }
}

fn settings_button(app: &mut Window, ui: &mut egui::Ui) {
    let p = tone::palette(ui.ctx());
    let lang = app.lang();
    if ui
        .add_enabled(
            !app.closing,
            tone::secondary_button(lang.pick("偏好设置", "Settings"), p),
        )
        .on_hover_text(lang.pick("偏好设置  ⌘,", "Preferences  ⌘,"))
        .clicked()
    {
        app.editor.open(&app.prefs);
    }
}

fn handle_shortcuts(app: &mut Window, ctx: &egui::Context) {
    let (cmd_o, cmd_enter, esc) = ctx.input(|i| {
        (
            i.modifiers.command && i.key_pressed(egui::Key::O),
            i.modifiers.command && i.key_pressed(egui::Key::Enter),
            i.key_pressed(egui::Key::Escape),
        )
    });
    if esc && (app.job.is_some() || app.queue.active()) && !app.cancelling {
        app.cancel(ctx, false);
        return;
    }
    if cmd_o && !app.closing {
        app.pick(ctx);
        return;
    }
    if cmd_enter && app.can_extract() {
        app.start(ctx, false);
    }
}

fn header(app: &mut Window, ui: &mut egui::Ui, ctx: &egui::Context) {
    let p = tone::palette(ctx);
    let lang = app.lang();
    let badge = app.format_badge();
    let btn_w = 144.0 + ui.spacing().item_spacing.x;
    let badge_w = badge
        .as_ref()
        .map_or(0.0, |b| (b.chars().count() as f32 * 7.5 + 16.0).max(34.0));
    let left_w = (ui.available_width() - btn_w - badge_w - 14.0).max(80.0);

    ui.horizontal(|ui| {
        ui.allocate_ui_with_layout(
            Vec2::new(left_w, 26.0),
            Layout::left_to_right(Align::Center),
            |ui| {
                icons::archive(ui, tone::geometry::ICON_MD, p.ink_secondary);
                let name = app.display_name().to_owned();
                let full = if app.cached_path.is_empty() {
                    app.path.display().to_string()
                } else {
                    app.cached_path.clone()
                };
                path_label(ui, RichText::new(&name).size(16.0).color(p.ink).strong())
                    .on_hover_text(full);
            },
        );

        if let Some(badge) = badge {
            let galley = ui.painter().layout_no_wrap(
                badge,
                egui::FontId::proportional(tone::typography::TEXT_XS),
                p.ink_muted,
            );
            let pill_size = Vec2::new(galley.size().x + 12.0, 20.0);
            let (pill_rect, _) = ui.allocate_exact_size(pill_size, egui::Sense::hover());
            ui.painter().rect(
                pill_rect,
                egui::CornerRadius::same(tone::geometry::RADIUS_SM),
                p.bg_recessed,
                Stroke::new(1.0_f32, p.border),
                egui::StrokeKind::Inside,
            );
            let text_pos = pill_rect.center() - galley.size() / 2.0;
            ui.painter().galley(text_pos, galley, p.ink_muted);
        }

        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if ui
                .add_enabled(
                    !app.closing,
                    tone::secondary_button(
                        if app.queuing() {
                            lang.pick("添加", "Add")
                        } else {
                            lang.pick("换文件", "Open")
                        },
                        p,
                    ),
                )
                .clicked()
            {
                app.pick(ctx);
            }
            settings_button(app, ui);
        });
    });
}
