use crate::{job::Job, state::Window, views};
use eframe::egui;
use egui::{Event, Pos2, RawInput, Rect, pos2, vec2};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use zeroize::Zeroizing;

struct Harness {
    app: Window,
    ctx: egui::Context,
}

impl Harness {
    fn frame(&mut self, mut input: RawInput) -> Vec<(String, Pos2)> {
        input.screen_rect = Some(Rect::from_min_size(pos2(0., 0.), vec2(440., 310.)));
        let output = self.ctx.run(input, |ctx| views::render(&mut self.app, ctx));
        output
            .shapes
            .into_iter()
            .filter_map(|s| match s.shape {
                egui::Shape::Text(t) => {
                    Some((t.galley.text().to_string(), t.pos + t.galley.size() / 2.))
                }
                _ => None,
            })
            .collect()
    }
    fn settle(&mut self) {
        let end = Instant::now() + Duration::from_secs(10);
        while self.app.job.is_some() {
            assert!(Instant::now() < end, "background job timed out");
            std::thread::sleep(Duration::from_millis(3));
            self.frame(Default::default());
        }
        assert!(self.app.notice.is_empty(), "{}", self.app.notice);
        self.frame(Default::default());
    }
    fn click(&mut self, label: &str) {
        let labels = self.frame(Default::default());
        let pos = labels
            .iter()
            .find(|(s, _)| s == label)
            .unwrap_or_else(|| panic!("missing {label}: {labels:?}"))
            .1;
        for pressed in [true, false] {
            self.frame(RawInput {
                events: vec![
                    Event::PointerMoved(pos),
                    Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: Default::default(),
                    },
                ],
                ..Default::default()
            });
        }
    }
}

#[test]
fn masked_password_and_cancel_button() {
    let ctx = egui::Context::default();
    let mut h = Harness {
        app: Window {
            path: PathBuf::from("test.7z"),
            locked: true,
            password: Zeroizing::new("sample-entry".to_owned()),
            ..Default::default()
        },
        ctx,
    };
    let labels = h.frame(Default::default());
    assert!(labels.iter().any(|(s, _)| s == "密码"));
    assert!(labels.iter().all(|(s, _)| !s.contains("sample-entry")));
    assert!(
        labels
            .iter()
            .any(|(s, _)| s.chars().count() == 12 && s.chars().all(|c| c == '•'))
    );
    h.app.extracting = true;
    h.app.job = Some(Job::paused_for_cancel_test(h.ctx.clone()));
    let end = Instant::now() + Duration::from_secs(5);
    while h.app.job.as_ref().unwrap().progress().0 == 0 {
        assert!(Instant::now() < end);
        std::thread::sleep(Duration::from_millis(2));
    }
    h.frame(Default::default());
    h.click("取消");
    while h.app.job.is_some() {
        assert!(Instant::now() < end);
        h.frame(Default::default());
    }
    assert_eq!(h.app.notice, "已取消解压");
    assert!(!h.app.extracting);
}

#[test]
fn drop_switch_encoding_and_click_extract() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap();
    let temp = tempfile::tempdir_in(root.join("target")).unwrap();
    let path = temp.path().join("歧义.zip");
    std::fs::copy(root.join("tests/corpus/ambiguous_gbk.zip"), &path).unwrap();
    let mut h = Harness {
        app: Window::default(),
        ctx: egui::Context::default(),
    };
    h.frame(RawInput {
        dropped_files: vec![egui::DroppedFile {
            path: Some(path),
            ..Default::default()
        }],
        ..Default::default()
    });
    h.settle();
    assert!(h.app.candidates.contains(&"GBK"));
    assert_eq!(h.app.plan.as_ref().unwrap().paths, [PathBuf::from("©.txt")]);
    h.click("自动 · UTF-8");
    h.frame(Default::default());
    h.click("GBK");
    h.settle();
    assert_eq!(
        h.app.plan.as_ref().unwrap().paths,
        [PathBuf::from("漏.txt")]
    );
    assert_eq!(std::fs::read_dir(temp.path()).unwrap().count(), 1);
    h.click("智能解压");
    h.settle();
    assert!(h.app.finished);
    assert_eq!(h.app.reveal_target(), Some(temp.path().join("漏.txt")));
    assert!(temp.path().join("漏.txt").is_file());
    assert!(!temp.path().join("©.txt").exists());
}

#[test]
fn keyboard_shortcuts_trigger_extract_and_cancel() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap();
    let temp = tempfile::tempdir_in(root.join("target")).unwrap();
    let path = temp.path().join("short.zip");
    std::fs::copy(root.join("tests/corpus/ambiguous_gbk.zip"), &path).unwrap();
    let mut h = Harness {
        app: Window::default(),
        ctx: egui::Context::default(),
    };
    h.app.open(&h.ctx, path);
    h.settle();
    assert!(h.app.can_extract());

    // Command+Enter triggers extraction.
    h.frame(RawInput {
        modifiers: egui::Modifiers::COMMAND,
        events: vec![Event::Key {
            key: egui::Key::Enter,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::COMMAND,
        }],
        ..Default::default()
    });
    assert!(h.app.extracting);
    h.settle();
    assert!(h.app.finished);
    assert_eq!(h.app.reveal_target(), Some(temp.path().join("©.txt")));

    // Escape cancels an active extraction job.
    h.app.extracting = true;
    h.app.cancelling = false;
    h.app.job = Some(Job::paused_for_cancel_test(h.ctx.clone()));
    h.frame(RawInput {
        events: vec![Event::Key {
            key: egui::Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Default::default(),
        }],
        ..Default::default()
    });
    assert!(h.app.cancelling);
    let end = Instant::now() + Duration::from_secs(5);
    while h.app.job.is_some() {
        assert!(Instant::now() < end);
        h.frame(Default::default());
    }
    assert_eq!(h.app.notice, "已取消解压");
}

#[test]
fn layout_alignment_audit() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap();
    let ctx = egui::Context::default();
    let _ = crate::fonts::install(&ctx);
    crate::tone::apply(&ctx);
    let mut h = Harness {
        app: Window::default(),
        ctx,
    };
    h.app
        .open(&h.ctx, root.join("tests/corpus/ambiguous_gbk.zip"));
    h.settle();
    let input = RawInput {
        screen_rect: Some(Rect::from_min_size(pos2(0., 0.), vec2(440., 310.))),
        ..Default::default()
    };
    let output = h.ctx.run(input, |ctx| views::render(&mut h.app, ctx));

    let mut texts: Vec<(String, Rect)> = Vec::new();
    let mut rects: Vec<Rect> = Vec::new();
    for shape in &output.shapes {
        match &shape.shape {
            egui::Shape::Text(t) => {
                texts.push((
                    t.galley.text().to_string(),
                    Rect::from_min_size(t.pos, t.galley.size()),
                ));
            }
            egui::Shape::Rect(r) if r.rect.width() < 200.0 && r.rect.height() < 40.0 => {
                rects.push(r.rect);
            }
            _ => {}
        }
    }

    let find_text = |needle: &str| {
        texts
            .iter()
            .find(|(s, _)| s.contains(needle))
            .unwrap_or_else(|| panic!("missing text {needle:?}"))
            .1
    };
    let find_box = |text_rect: Rect| {
        rects
            .iter()
            .copied()
            .find(|r| r.contains(text_rect.center()))
            .unwrap_or_else(|| panic!("missing enclosing rect for {text_rect:?}"))
    };

    // 1. Footer vertical centering: "解压预览", "1 项 · 0 B", and "智能解压" share the exact same center Y.
    let preview_lbl = find_text("解压预览");
    let summary_lbl = find_text("1 项");
    let cta_btn = find_box(find_text("智能解压"));
    assert!((preview_lbl.center().y - cta_btn.center().y).abs() <= 0.5);
    assert!((summary_lbl.center().y - cta_btn.center().y).abs() <= 0.5);

    // 2. Right-side secondary buttons ("换文件" & "更改") have identical width (64px) and right edge,
    //    and align with the primary CTA right edge.
    let swap_btn = find_box(find_text("换文件"));
    let change_btn = find_box(find_text("更改"));
    assert!((swap_btn.width() - 64.0).abs() <= 0.5);
    assert!((change_btn.width() - 64.0).abs() <= 0.5);
    assert!((swap_btn.left() - change_btn.left()).abs() <= 0.5);
    assert!((swap_btn.right() - change_btn.right()).abs() <= 0.5);
    assert!((swap_btn.right() - cta_btn.right()).abs() <= 0.5);

    // 3. "解压到" and "编码" share the exact same left column; destination path & ComboBox align on left X.
    let dest_lbl = find_text("解压到");
    let enc_lbl = find_text("编码");
    let dest_val = find_text("tests/corpus");
    let combo_box = find_box(find_text("自动 · UTF-8"));
    assert!((dest_lbl.left() - enc_lbl.left()).abs() <= 0.5);
    assert!(
        (dest_val.left() - combo_box.left()).abs() <= 0.5,
        "dest_val.left={} vs combo_box.left={}",
        dest_val.left(),
        combo_box.left()
    );

    // 4. Primary title ("ambiguous_gbk.zip") is visually larger than metadata rows.
    let title = find_text("ambiguous_gbk.zip");
    assert!(title.height() > dest_val.height());
}

#[cfg(target_os = "macos")]
#[test]
fn preview_ink_tracks_controls_at_display_scales() {
    let ctx = egui::Context::default();
    assert!(crate::fonts::install(&ctx));
    crate::tone::apply(&ctx);
    let mut h = Harness {
        app: Window::default(),
        ctx,
    };
    h.app.open(
        &h.ctx,
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/corpus/ambiguous_gbk.zip"),
    );
    h.settle();
    for encoding in [None, Some("GBK")] {
        if encoding.is_some() {
            h.click("自动 · UTF-8");
            h.click("GBK");
            h.settle();
        }
        for scale in [1., 1.5, 2., 2.5, 3.] {
            let mut input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(440., 310.))),
                ..Default::default()
            };
            input
                .viewports
                .get_mut(&input.viewport_id)
                .unwrap()
                .native_pixels_per_point = Some(scale);
            let output = h.ctx.run(input, |ctx| views::render(&mut h.app, ctx));
            assert_eq!(h.ctx.pixels_per_point(), scale);
            // Layout rectangles alone miss a shifted baseline. Inspect the glyph quads.
            let ink = |label: &str| {
                output
                    .shapes
                    .iter()
                    .find_map(|s| match &s.shape {
                        egui::Shape::Text(t)
                            if t.galley.text() == label
                                || (label == "编码有歧义"
                                    && t.galley.text().starts_with(label)) =>
                        {
                            Some(t.galley.mesh_bounds.translate(t.pos.to_vec2()).center())
                        }
                        _ => None,
                    })
                    .unwrap_or_else(|| panic!("missing {label}"))
            };
            let check = |label: &str, y: f32| {
                let delta = ink(label).y - y;
                assert!(
                    delta.abs() <= 0.65 + 1.0 / scale,
                    "{label} at {scale}x: {delta} pt"
                );
            };
            let combo = encoding.unwrap_or("自动 · UTF-8");
            for label in ["换文件", "更改", "智能解压", "ZIP", combo] {
                let center = ink(label);
                let control = output
                    .shapes
                    .iter()
                    .find_map(|s| match &s.shape {
                        egui::Shape::Rect(r)
                            if r.rect.height() < 40. && r.rect.contains(center) =>
                        {
                            Some(r.rect)
                        }
                        _ => None,
                    })
                    .unwrap();
                check(label, control.center().y);
                if label == combo && encoding.is_none() {
                    check("编码有歧义", control.center().y);
                }
                if label == "ZIP" {
                    check("ambiguous_gbk.zip", control.center().y);
                }
            }
            check(
                if encoding.is_some() {
                    "漏.txt"
                } else {
                    "©.txt"
                },
                ink("1").y,
            );
        }
    }
}
