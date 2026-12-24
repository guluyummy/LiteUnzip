//! Compact extraction preview view: left-aligned controls + virtualized path list.

use crate::{icons, state::Window, tone};
use eframe::egui::{self, Align, Layout, Margin, RichText, Stroke, Vec2};
use zip_names::ArchiveFormat;

const LABEL_COL_W: f32 = 46.0;

pub fn show(app: &mut Window, ui: &mut egui::Ui) {
    ui.add_enabled_ui(app.job.is_none(), |ui| controls(app, ui));
    ui.add_space(4.0);
    path_list(app, ui);
}

fn label_cell(ui: &mut egui::Ui, text: &str, color: egui::Color32) {
    ui.allocate_ui_with_layout(
        Vec2::new(LABEL_COL_W, 26.0),
        Layout::left_to_right(Align::Center),
        |ui| {
            ui.set_min_width(LABEL_COL_W);
            ui.label(
                RichText::new(text)
                    .size(tone::typography::TEXT_SM)
                    .color(color),
            );
        },
    );
}

fn controls(app: &mut Window, ui: &mut egui::Ui) {
    let ctx = ui.ctx().clone();
    let p = tone::palette(&ctx);

    // Row 1: Destination directory (strictly left-aligned on the same column as encoding selector)
    ui.horizontal(|ui| {
        label_cell(ui, "解压到", p.ink_muted);
        let btn_w = 64.0;
        let path_w = (ui.available_width() - btn_w - 8.0).max(80.0);
        let dest = app.display_dest().to_owned();
        ui.allocate_ui_with_layout(
            Vec2::new(path_w, 26.0),
            Layout::left_to_right(Align::Center),
            |ui| {
                super::path_label(
                    ui,
                    RichText::new(&dest)
                        .size(tone::typography::TEXT_CAPTION)
                        .color(p.ink),
                )
                .on_hover_text(&dest);
            },
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if ui.add(tone::secondary_button("更改", p)).clicked() {
                app.pick_destination(&ctx);
            }
        });
    });

    // Row 2: Filename encoding (ZIP selector / 7z & RAR info)
    if app.format == Some(ArchiveFormat::Zip)
        || app.plan.is_none() && !app.locked && app.job.is_none()
    {
        let before = app.encoding;
        ui.horizontal(|ui| {
            label_cell(ui, "编码", p.ink_muted);
            let auto = app
                .detected
                .map_or("自动检测".to_owned(), |s| format!("自动 · {s}"));
            egui::ComboBox::from_id_salt("encoding")
                .width(136.0)
                .selected_text(app.encoding.unwrap_or(&auto))
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut app.encoding, None, auto);
                    let mut choices = app.candidates.clone();
                    for &codec in crate::preferences::ENCODINGS {
                        if !choices.contains(&codec) {
                            choices.push(codec);
                        }
                    }
                    for code in choices {
                        ui.selectable_value(&mut app.encoding, Some(code), code);
                    }
                });

            if !app.candidates.is_empty() && app.encoding.is_none() {
                let hint = format!("编码有歧义 · {}", app.candidates.join(" / "));
                icons::warning(ui, tone::geometry::ICON_SM, p.warning_ink);
                ui.add(
                    egui::Label::new(
                        RichText::new(&hint)
                            .size(tone::typography::TEXT_XS)
                            .color(p.warning_ink),
                    )
                    .truncate(),
                )
                .on_hover_text(hint);
            }
        });
        if app.encoding != before {
            app.start(&ctx, true);
        }
    } else if app.format == Some(ArchiveFormat::SevenZ) {
        ui.horizontal(|ui| {
            label_cell(ui, "编码", p.ink_muted);
            ui.label(
                RichText::new("UTF-16LE · 7z 原生 Unicode")
                    .size(tone::typography::TEXT_XS)
                    .color(p.ink_muted),
            );
        });
    } else if app.format == Some(ArchiveFormat::Rar) {
        let vols = app.plan.as_ref().map_or(1, |pl| pl.volumes);
        let text = if vols > 1 {
            format!("UTF-8 · 分卷 RAR（共 {vols} 卷）")
        } else {
            "UTF-8 · RAR 原生 Unicode".into()
        };
        ui.horizontal(|ui| {
            label_cell(ui, "编码", p.ink_muted);
            ui.label(
                RichText::new(text)
                    .size(tone::typography::TEXT_XS)
                    .color(p.ink_muted),
            );
        });
    }

    // Row 3: Inline password input for encrypted ZIP / non-header-locked entries
    if !app.finished && app.plan.as_ref().is_some_and(|pl| pl.encrypted > 0) {
        ui.horizontal(|ui| {
            label_cell(ui, "密码", p.ink_muted);
            icons::lock(ui, tone::geometry::ICON_SM, p.ink_muted);
            ui.add(
                egui::TextEdit::singleline(&mut *app.password)
                    .password(true)
                    .hint_text("输入压缩包密码")
                    .desired_width(196.0),
            );
        });
    }
}

fn path_list(app: &mut Window, ui: &mut egui::Ui) {
    let Some(plan) = &app.plan else {
        return;
    };
    let p = tone::palette(ui.ctx());

    egui::Frame::new()
        .fill(p.bg_surface)
        .stroke(Stroke::new(1.0_f32, p.border))
        .corner_radius(tone::geometry::RADIUS_MD)
        .inner_margin(Margin::symmetric(10, 4))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            let tree = &mut app.tree;
            let editable = !app.finished && !app.extracting;
            ui.horizontal(|ui| {
                if editable {
                    let mut all = tree.count == plan.paths.len();
                    if ui
                        .add(
                            egui::Checkbox::new(&mut all, "全选")
                                .indeterminate(tree.count > 0 && tree.count < plan.paths.len()),
                        )
                        .changed()
                    {
                        tree.select(None, all);
                    }
                    ui.label(format!("{}/{}", tree.count, plan.paths.len()))
                        .on_hover_text("勾选仅作用于当前压缩包，搜索不会更改选择");
                } else {
                    ui.label(if app.finished {
                        "已解压路径"
                    } else {
                        "正在解压"
                    });
                }
                if plan.skipped > 0 {
                    ui.label(
                        RichText::new(format!("忽略 {}", plan.skipped))
                            .size(tone::typography::TEXT_XS)
                            .color(p.ink_muted),
                    )
                    .on_hover_text("已忽略系统元数据");
                }
                let response = ui.add(
                    egui::TextEdit::singleline(&mut tree.query)
                        .hint_text("搜索文件或目录")
                        .desired_width(ui.available_width()),
                );
                if ui.input(|i| i.modifiers.command && i.key_pressed(egui::Key::F)) {
                    response.request_focus();
                }
                if response.changed() {
                    tree.filter();
                }
            });
            if tree.visible.is_empty() && !plan.paths.is_empty() {
                ui.label("未找到匹配项");
                return;
            }
            let mut toggle = None;
            let mut select = None;
            ui.spacing_mut().interact_size.y = 22.0;
            egui::ScrollArea::vertical()
                .id_salt(("paths", &app.path, &tree.query))
                .auto_shrink([false, false])
                .show_rows(ui, 22.0, tree.visible.len(), |ui, range| {
                    for pos in range {
                        let i = tree.visible[pos];
                        let row = &tree.rows[i];
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 5.0;
                            ui.label(
                                RichText::new((pos + 1).to_string())
                                    .size(tone::typography::TEXT_XS)
                                    .color(p.ink_faint),
                            );
                            ui.add_space(row.depth.min(9) as f32 * 12.0);
                            if editable {
                                let mut selected = row.selected;
                                if ui
                                    .add(
                                        egui::Checkbox::without_text(&mut selected)
                                            .indeterminate(row.partial),
                                    )
                                    .changed()
                                {
                                    select = Some((i, selected));
                                }
                            }
                            if row.folder(i) {
                                let expanded = row.expanded || !tree.query.trim().is_empty();
                                if ui
                                    .add_enabled(
                                        tree.query.trim().is_empty(),
                                        egui::Button::new(if expanded { "▾" } else { "▸" })
                                            .frame(false),
                                    )
                                    .clicked()
                                {
                                    toggle = Some(i);
                                }
                                icons::folder(ui, tone::geometry::ICON_SM, p.ink_muted);
                            } else {
                                icons::file(ui, tone::geometry::ICON_SM, p.ink_muted);
                            }
                            let response = super::path_label(
                                ui,
                                RichText::new(&row.name)
                                    .size(tone::typography::TEXT_CAPTION)
                                    .color(p.ink),
                            )
                            .on_hover_ui(|ui| {
                                let path: std::path::PathBuf =
                                    plan.paths[row.source].iter().take(row.depth + 1).collect();
                                ui.label(path.display().to_string());
                            });
                            if response.interact(egui::Sense::click()).clicked() {
                                if row.folder(i) && tree.query.trim().is_empty() {
                                    toggle = Some(i);
                                } else if editable {
                                    select = Some((i, !row.selected));
                                }
                            }
                        });
                    }
                });
            if let Some(i) = toggle {
                tree.rows[i].expanded = !tree.rows[i].expanded;
                tree.filter();
            }
            if let Some((i, value)) = select {
                tree.select(Some(i), value);
            }
        });
}
