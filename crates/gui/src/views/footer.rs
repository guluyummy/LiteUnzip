//! Compact bottom action bar: progress, errors, status summary, and primary CTA.

use crate::{
    i18n::Language,
    icons,
    state::{Window, format_bytes},
    tone,
};
use eframe::egui::{self, Align, Layout, RichText};

pub fn show(app: &mut Window, ui: &mut egui::Ui) {
    let ctx = ui.ctx().clone();
    let p = tone::palette(&ctx);
    let lang = app.lang();

    let batch = app.queue.active();
    if app.extracting {
        let job = app.job.as_ref().unwrap();
        let (done, total) = job.progress();
        let timing = estimate(lang, done, total, job.elapsed().as_secs_f64());
        ctx.request_repaint_after(std::time::Duration::from_millis(200));
        ui.horizontal(|ui| {
            if batch {
                queue_menu(app, ui);
            }
            ui.label(
                RichText::new(timing)
                    .size(tone::typography::TEXT_XS)
                    .color(p.ink),
            );
        });
        ui.horizontal(|ui| {
            let remaining = if batch { 154.0 } else { 78.0 };
            let text = if total == 0 {
                lang.pick("正在准备解压…", "Preparing…").into()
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
                    .desired_width((ui.available_width() - remaining).max(90.0))
                    .desired_height(22.0)
                    .fill(p.primary)
                    .text(RichText::new(text).size(tone::typography::TEXT_XS)),
            );
            cancel_buttons(app, ui, batch);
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
            if batch || !app.queue.history.is_empty() {
                queue_menu(app, ui);
            }
            if batch {
                if app.job.is_some() {
                    ui.spinner();
                }
                cancel_buttons(app, ui, true);
            } else if let Some(plan) = &app.plan {
                if app.queue.history.is_empty() {
                    let (text, color) = if app.finished {
                        icons::check(ui, tone::geometry::ICON_SM, p.success_ink);
                        (lang.pick("解压完成", "Extracted"), p.success_ink)
                    } else if plan.paths.is_empty() {
                        (lang.pick("没有可解压的文件", "No files"), p.ink_muted)
                    } else {
                        (lang.pick("解压预览", "Preview"), p.ink)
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
                }
            } else if app.job.is_some() {
                ui.spinner();
                ui.label(
                    RichText::new(lang.pick("正在生成预览…", "Loading preview…"))
                        .size(tone::typography::TEXT_CAPTION)
                        .color(p.ink_muted),
                );
            } else if app.locked {
                icons::lock(ui, tone::geometry::ICON_SM, p.ink_muted);
                ui.label(
                    RichText::new(lang.pick("等待输入密码", "Password required"))
                        .size(tone::typography::TEXT_CAPTION)
                        .color(p.ink_muted),
                );
            }

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if app.job.is_some() {
                    if !batch {
                        cancel_buttons(app, ui, false);
                    }
                } else if app.finished {
                    #[cfg(target_os = "macos")]
                    let reveal_label = lang.pick("在 Finder 中显示", "Reveal in Finder");
                    #[cfg(not(target_os = "macos"))]
                    let reveal_label = lang.pick("打开目录", "Open Folder");
                    if ui.add(tone::primary_button(reveal_label, p)).clicked() {
                        app.reveal_output();
                    }
                    if ui
                        .add(tone::secondary_button(lang.pick("重新预览", "Refresh"), p))
                        .clicked()
                    {
                        app.start(&ctx, true);
                    }
                } else if app.locked && app.plan.is_none() {
                    // The unlock form owns the primary action.
                } else if app.plan.is_none() {
                    if ui
                        .add(tone::secondary_button(lang.pick("重新预览", "Refresh"), p))
                        .clicked()
                    {
                        app.start(&ctx, true);
                    }
                } else {
                    let ready = app.can_extract();
                    let label = if batch {
                        lang.pick("批量解压", "Extract All")
                    } else if app
                        .plan
                        .as_ref()
                        .is_some_and(|pl| app.tree.count < pl.paths.len())
                    {
                        lang.pick("解压所选", "Extract Selected")
                    } else {
                        lang.pick("智能解压", "Extract")
                    };
                    if ui
                        .add_enabled(ready, tone::primary_button(label, p))
                        .clicked()
                    {
                        app.start(&ctx, false);
                    }
                }
            });
        },
    );
}

fn cancel_buttons(app: &mut Window, ui: &mut egui::Ui, batch: bool) {
    let p = tone::palette(ui.ctx());
    let ctx = ui.ctx().clone();
    let lang = app.lang();
    let label = if app.cancelling {
        lang.pick("取消中…", "Cancelling…")
    } else if batch {
        lang.pick("取消当前", "Skip")
    } else {
        lang.pick("取消", "Cancel")
    };
    if ui
        .add_enabled(!app.cancelling, tone::secondary_button(label, p))
        .clicked()
    {
        app.cancel(&ctx, false);
    }
    if batch
        && ui
            .add_enabled(
                !app.queue.pending.is_empty(),
                tone::secondary_button(lang.pick("取消全部", "Cancel All"), p),
            )
            .clicked()
    {
        app.cancel(&ctx, true);
    }
}

fn queue_menu(app: &mut Window, ui: &mut egui::Ui) {
    use crate::queue::Status;
    let lang = app.lang();
    let q = &app.queue;
    let failed = q
        .history
        .iter()
        .filter(|(_, s)| matches!(s, Status::Failed(_)))
        .count();
    let n = q.history.len() + usize::from(q.active());
    let title = if q.active() && failed > 0 {
        format!(
            "{n}/{} · {} {failed}",
            n + q.pending.len(),
            lang.pick("失败", "Failed")
        )
    } else if q.active() {
        format!("{} {n}/{}", lang.pick("队列", "Queue"), n + q.pending.len())
    } else if failed > 0 {
        format!("{} {failed}/{n}", lang.pick("失败", "Failed"))
    } else {
        let done = q
            .history
            .iter()
            .filter(|(_, s)| matches!(s, Status::Done(_)))
            .count();
        format!("{} {done}/{n}", lang.pick("完成", "Done"))
    };
    let mut reveal = None;
    ui.menu_button(title, |ui| {
        ui.set_width(280.0);
        egui::ScrollArea::vertical()
            .max_height(145.0)
            .show(ui, |ui| {
                if q.active() {
                    ui.label(format!(
                        "{} · {}",
                        lang.pick("当前", "Active"),
                        app.display_name()
                    ));
                    if let Some(dir) = &q.destination {
                        ui.label(format!(
                            "{} {}",
                            lang.pick("统一解压到", "Extract all to"),
                            dir.display()
                        ));
                    } else {
                        ui.label(lang.pick(
                            "分别解压到各压缩包所在目录",
                            "Extract each next to its archive",
                        ));
                    }
                }
                for path in &q.pending {
                    ui.add(
                        egui::Label::new(format!(
                            "{} · {}",
                            lang.pick("等待", "Queued"),
                            path.file_name().unwrap_or_default().to_string_lossy()
                        ))
                        .truncate(),
                    )
                    .on_hover_text(path.display().to_string());
                }
                for (path, status) in q.history.iter().rev() {
                    let name = path.file_name().unwrap_or_default().to_string_lossy();
                    match status {
                        Status::Done(target) => {
                            if ui
                                .link(format!(
                                    "{} · {name} · {}",
                                    lang.pick("完成", "Done"),
                                    lang.pick("在 Finder 中显示", "Reveal in Finder")
                                ))
                                .on_hover_text(target.display().to_string())
                                .clicked()
                            {
                                reveal = Some(target.clone());
                                ui.close();
                            }
                        }
                        Status::Failed(message) => {
                            ui.label(format!(
                                "{} · {name} · {message}",
                                lang.pick("失败", "Failed")
                            ));
                        }
                        Status::Cancelled => {
                            ui.label(format!("{} · {name}", lang.pick("已取消", "Cancelled")));
                        }
                    }
                }
            });
    });
    if let Some(target) = reveal {
        app.reveal(target);
    }
}

fn estimate(lang: Language, done: u64, total: u64, seconds: f64) -> String {
    if done == 0 || seconds <= 0.0 {
        return lang
            .pick("正在估算速度和剩余时间…", "Estimating speed and time…")
            .into();
    }
    let rate = done as f64 / seconds;
    let left = (total.saturating_sub(done) as f64 / rate).ceil() as u64;
    format!(
        "{}/s · {} {}:{:02}",
        format_bytes(rate.round() as u64),
        lang.pick("剩余", "ETA"),
        left / 60,
        left % 60
    )
}

#[test]
fn estimates_time_only_after_progress() {
    assert!(estimate(Language::Zh, 0, 1024, 2.0).contains("估算"));
    assert_eq!(
        estimate(Language::Zh, 2048, 65536, 2.0),
        "1.0 KiB/s · 剩余 1:02"
    );
    assert_eq!(
        estimate(Language::En, 2048, 65536, 2.0),
        "1.0 KiB/s · ETA 1:02"
    );
}
