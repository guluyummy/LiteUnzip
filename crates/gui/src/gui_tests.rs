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

fn write_zip(path: &Path, names: &[&str]) {
    use std::io::Write;
    let mut zip = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
    for name in names {
        zip.start_file(*name, zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(name.as_bytes()).unwrap();
    }
    zip.finish().unwrap();
}

fn harness() -> Harness {
    let ctx = egui::Context::default();
    crate::tone::apply(&ctx);
    Harness {
        app: Window::default(),
        ctx,
    }
}

#[test]
fn picker_extensions_and_drop_preview_cover_tar_and_streams() {
    // Compressed fixtures contain either the bytes `data` or a tar with one file.
    let tmp = tempfile::tempdir_in(std::env::temp_dir().canonicalize().unwrap()).unwrap();
    let mut h = harness();
    h.app.prefs.encoding = Some("GBK");
    for (suffixes, badge, hex) in [
        (
            "gz gzip",
            "GZ",
            "1f8b080006242d6b02ff4b492c49040063f3f3ad04000000",
        ),
        (
            "xz",
            "XZ",
            "fd377a585a000004e6d6b4460200210116000000742fe5a301000364617461007f6f469d929f29c300011c046f2c9cc11fb6f37d010000000004595a",
        ),
        (
            "bz2 bzip2",
            "BZ2",
            "425a6839314159265359afe69e72000001018024000400200030cc0c7a827177245385090afe69e720",
        ),
        (
            "tar.gz tgz",
            "TAR.GZ",
            "1f8b080006242d6b02ffedcd310a83401404d07f148fb08165efb310052155a2f7cf3795d82b48de6b669866a6f935c6c94a6ab5fe321d33d55ddff6d6ca23861217583f4b7fe765fca7675f7a000000000000000000703b5ff7e3aa3500280000",
        ),
        (
            "tar.xz txz",
            "TAR.XZ",
            "fd377a585a000004e6d6b4460200210116000000742fe5a3e027ff005a5d00331a49d6b63821af01ee6e05733bc0fc815e97c59c90c6791f5e1ff8beed8f82d9885832d0a0f4e68b81684f8ae39c794ab0dad0b6b7c8c7a7c6358d9201c73d94931b6d3483c3e81c89b00ff97d4689804543c405620014000000000081e9c5f5326f9a3e00017680500000003185c564b1c467fb020000000004595a",
        ),
        (
            "tar.bz2 tbz2 tbz",
            "TAR.BZ2",
            "425a6839314159265359822dd3e000006f7b80c980000140006500000467241e000808200054348000034d049140f44d34321a63981d082b9a1089de9034e3540860628e276115745d81f6606b540c690f7d3da2912844407c5dc914e1424208b74f80",
        ),
        ("tar", "TAR", ""),
    ] {
        let bytes = if hex.is_empty() {
            let mut tar = vec![0u8; 2048];
            tar[..4].copy_from_slice(b"file");
            tar[124..135].copy_from_slice(b"00000000004");
            tar[148..156].fill(b' ');
            tar[156] = b'0';
            tar[257..262].copy_from_slice(b"ustar");
            let sum: usize = tar.iter().map(|&v| v as usize).sum();
            tar[148..155].copy_from_slice(format!("{sum:06o}\0").as_bytes());
            tar[512..516].copy_from_slice(b"data");
            tar
        } else {
            (0..hex.len())
                .step_by(2)
                .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
                .collect()
        };
        for suffix in suffixes.split_whitespace() {
            let path = tmp.path().join(format!("sample.{suffix}"));
            assert!(
                crate::state::ARCHIVE_EXTENSIONS
                    .contains(&path.extension().unwrap().to_str().unwrap())
            );
            std::fs::write(&path, &bytes).unwrap();
            h.frame(RawInput {
                dropped_files: vec![egui::DroppedFile {
                    path: Some(path),
                    ..Default::default()
                }],
                ..Default::default()
            });
            h.settle();
            assert_eq!(h.app.format_badge().as_deref(), Some(badge), "{suffix}");
            assert!(h.app.can_extract(), "{suffix}");
            assert_eq!(h.app.tree.count, 1);
        }
    }
}

#[test]
fn preferences_refresh_preview_and_extract_with_same_settings() {
    let tmp = tempfile::tempdir_in(std::env::temp_dir().canonicalize().unwrap()).unwrap();
    let path = tmp.path().join("sample.zip");
    write_zip(&path, &["folder/folder/data", "folder/folder/.DS_Store"]);
    let mut h = harness();
    h.app.open_many(&h.ctx, [path]);
    h.settle();
    assert_eq!(h.app.tree.count, 1);
    let old = h.app.prefs.clone();
    let out = tmp.path().join("out");
    std::fs::create_dir(&out).unwrap();
    h.app.prefs.default_directory = Some(out.clone());
    h.app.prefs.encoding = Some("GBK");
    h.app.prefs.filter_metadata = false;
    h.app.prefs.collapse_duplicate_dirs = true;
    h.app.preferences_changed(&h.ctx, &old);
    assert!(!h.app.can_extract());
    h.settle();
    assert_eq!(h.app.destination, out);
    assert_eq!(h.app.encoding, Some("GBK"));
    let paths = h.app.plan.as_ref().unwrap().paths.clone();
    assert_eq!(paths.len(), 2);
    assert!(paths.contains(&PathBuf::from("folder/data")), "{paths:?}");
    h.app.start(&h.ctx, false);
    h.settle();
    for path in paths {
        assert!(out.join(path).is_file());
    }
}

#[test]
fn cancelled_extraction_retries_with_original_preview_options() {
    let tmp = tempfile::tempdir_in(std::env::temp_dir().canonicalize().unwrap()).unwrap();
    let path = tmp.path().join("sample.zip");
    write_zip(&path, &["data", ".DS_Store"]);
    let mut h = harness();
    h.app.open_many(&h.ctx, [path]);
    h.settle();
    h.app.extracting = true;
    h.app.job = Some(Job::paused_for_cancel_test(h.ctx.clone()));
    let old = h.app.prefs.clone();
    h.app.prefs.filter_metadata = false;
    h.app.prefs.default_directory = Some(tmp.path().join("future"));
    h.app.preferences_changed(&h.ctx, &old);
    assert!(h.app.extracting);
    h.app.cancel(&h.ctx, false);
    let deadline = Instant::now() + Duration::from_secs(5);
    while h.app.job.is_some() {
        assert!(Instant::now() < deadline);
        h.frame(Default::default());
    }
    assert!(h.app.can_extract());
    h.app.start(&h.ctx, false);
    h.settle();
    assert!(tmp.path().join("data").is_file());
    assert!(!tmp.path().join(".DS_Store").exists());
}

#[test]
fn settings_shortcut_escape_and_compact_layout() {
    let mut h = harness();
    let _ = crate::fonts::install(&h.ctx);
    h.click("偏好设置");
    assert!(h.app.editor.is_open());
    let key = |key, modifiers| RawInput {
        modifiers,
        events: vec![Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        }],
        ..Default::default()
    };
    h.frame(key(egui::Key::Escape, egui::Modifiers::NONE));
    assert!(!h.app.editor.is_open());
    h.frame(key(egui::Key::Comma, egui::Modifiers::COMMAND));
    assert!(h.app.editor.is_open());
    let rect = Rect::from_min_size(Pos2::ZERO, vec2(380., 260.));
    for _ in 0..3 {
        let output = h.ctx.run(
            RawInput {
                screen_rect: Some(rect),
                ..Default::default()
            },
            |ctx| views::render(&mut h.app, ctx),
        );
        for label in ["保存设置", "外观", "选择…"] {
            let bounds = output
                .shapes
                .iter()
                .find_map(|s| match &s.shape {
                    egui::Shape::Text(t) if t.galley.text() == label => {
                        Some(Rect::from_min_size(t.pos, t.galley.size()))
                    }
                    _ => None,
                })
                .unwrap_or_else(|| panic!("missing {label}"));
            assert!(rect.contains_rect(bounds), "{label} {bounds:?}");
        }
    }
}

#[test]
fn auto_close_only_after_every_item_succeeds() {
    for fail in [false, true] {
        let tmp = tempfile::tempdir_in(std::env::temp_dir().canonicalize().unwrap()).unwrap();
        let [a, b, c] = ["a.zip", "b.zip", "c.zip"].map(|s| tmp.path().join(s));
        write_zip(&a, &["a"]);
        if fail {
            std::fs::write(&b, b"broken").unwrap();
        } else {
            write_zip(&b, &["b"]);
        }
        write_zip(&c, &["c"]);
        let mut h = harness();
        h.app.prefs.close_on_finish = true;
        h.app.open_many(&h.ctx, [a, b, c]);
        h.settle();
        h.app.start(&h.ctx, false);
        let deadline = Instant::now() + Duration::from_secs(10);
        let mut closed = false;
        while h.app.job.is_some() {
            assert!(Instant::now() < deadline);
            let output = h
                .ctx
                .run(Default::default(), |ctx| views::render(&mut h.app, ctx));
            if output.viewport_output[&egui::ViewportId::ROOT]
                .commands
                .iter()
                .any(|cmd| matches!(cmd, egui::ViewportCommand::Close))
            {
                assert_eq!(h.app.queue.history.len(), 3);
                assert!(!h.app.queue.active());
                closed = true;
            }
        }
        assert_eq!(closed, !fail);
    }
}

#[test]
fn multi_drop_continues_after_error_and_records_actual_outputs() {
    use crate::queue::Status;
    let tmp = tempfile::tempdir_in(std::env::temp_dir().canonicalize().unwrap()).unwrap();
    let [a, b, c] = ["first.zip", "bad.zip", "last.zip"].map(|name| tmp.path().join(name));
    write_zip(&a, &["one.txt"]);
    std::fs::write(&b, b"broken").unwrap();
    write_zip(&c, &["two.txt"]);
    let mut h = harness();
    h.frame(RawInput {
        dropped_files: [a, b, c]
            .map(|path| egui::DroppedFile {
                path: Some(path),
                ..Default::default()
            })
            .into(),
        ..Default::default()
    });
    h.settle();
    assert_eq!(h.app.queue.pending.len(), 2);
    assert!(!tmp.path().join("one.txt").exists());
    h.click("批量解压");
    h.settle();
    assert!(
        matches!(&h.app.queue.history[..], [(_,Status::Done(first)),(_,Status::Failed(msg)),(_,Status::Done(last))] if first.is_file() && last.is_file() && !msg.is_empty())
    );
    assert_eq!(h.app.reveal_target(), Some(tmp.path().join("two.txt")));
    assert!(!h.app.queue.active());
}

#[test]
fn extraction_failure_continues_in_chosen_destination() {
    use crate::queue::Status;
    let tmp = tempfile::tempdir_in(std::env::temp_dir().canonicalize().unwrap()).unwrap();
    let [a, b] = ["first.zip", "second.zip"].map(|name| tmp.path().join(name));
    write_zip(&a, &["one"]);
    write_zip(&b, &["two"]);
    let output = tmp.path().join("output");
    std::fs::create_dir(&output).unwrap();
    let mut h = harness();
    h.app.open_many(&h.ctx, [a.clone(), b]);
    h.settle();
    h.app.set_destination(&h.ctx, output.clone());
    h.settle();
    assert!(h.app.can_extract());
    // The first input disappears after a successful preview.
    std::fs::remove_file(a).unwrap();
    h.click("批量解压");
    h.settle();
    assert!(
        matches!(&h.app.queue.history[..], [(_,Status::Failed(message)),(_,Status::Done(path))] if message.contains("找不到文件") && path==&output.join("two"))
    );
    assert!(!output.join("one").exists());
    assert_eq!(std::fs::read(output.join("two")).unwrap(), b"two");
}

#[test]
fn first_error_keeps_last_preview_and_actions_inside_minimum_window() {
    let tmp = tempfile::tempdir_in(std::env::temp_dir().canonicalize().unwrap()).unwrap();
    let good = tmp.path().join("good.zip");
    write_zip(&good, &["keep.txt"]);
    let mut h = harness();
    h.app
        .open_many(&h.ctx, [tmp.path().join("missing.zip"), good]);
    h.settle();
    assert!(h.app.queue.active());
    assert!(!tmp.path().join("keep.txt").exists());
    let rect = Rect::from_min_size(Pos2::ZERO, vec2(380., 260.));
    let output = h.ctx.run(
        RawInput {
            screen_rect: Some(rect),
            ..Default::default()
        },
        |ctx| views::render(&mut h.app, ctx),
    );
    for label in [
        "偏好设置",
        "添加",
        "取消当前",
        "取消全部",
        "批量解压",
        "keep.txt",
    ] {
        let bounds = output
            .shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Text(text) if text.galley.text() == label => {
                    Some(Rect::from_min_size(text.pos, text.galley.size()))
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("missing {label}"));
        assert!(rect.contains_rect(bounds), "{label}: {bounds:?}");
    }
    h.frame(Default::default());
    h.click("批量解压");
    h.settle();
    assert!(tmp.path().join("keep.txt").is_file());
    assert_eq!(h.app.queue.history.len(), 2);
    assert!(!h.app.queue.active());
}

#[test]
fn selection_uses_original_preview_under_renamed_root() {
    let tmp = tempfile::tempdir_in(std::env::temp_dir().canonicalize().unwrap()).unwrap();
    let zip = tmp.path().join("pick.zip");
    write_zip(&zip, &["root/keep.txt", "root/skip.txt"]);
    std::fs::create_dir(tmp.path().join("root")).unwrap();
    let mut h = harness();
    h.app.open_many(&h.ctx, [zip]);
    h.settle();
    let keep = h.app.plan.as_ref().unwrap().paths[0].clone();
    h.click("全选");
    assert!(!h.app.can_extract());
    h.click("搜索文件或目录");
    h.frame(RawInput {
        events: vec![Event::Text("KEEP".into())],
        ..Default::default()
    });
    assert_eq!(h.app.tree.visible.len(), 2);
    h.click("keep.txt");
    assert_eq!(h.app.tree.count, 1);
    h.click("解压所选");
    h.settle();
    let output = tmp.path().join(keep);
    assert!(output.is_file());
    assert!(!output.with_file_name("skip.txt").exists());
    assert!(tmp.path().join("root").read_dir().unwrap().next().is_none());
}

#[test]
fn cancel_current_advances_but_cancel_all_stops_busy_additions() {
    use crate::queue::Status;
    for all in [false, true] {
        let tmp = tempfile::tempdir_in(std::env::temp_dir().canonicalize().unwrap()).unwrap();
        let [a, b] = ["first.zip", "second.zip"].map(|name| tmp.path().join(name));
        write_zip(&a, &["one"]);
        write_zip(&b, &["two"]);
        let mut h = harness();
        h.app.open_many(&h.ctx, [a]);
        h.settle();
        h.app.extracting = true;
        h.app.job = Some(Job::paused_for_cancel_test(h.ctx.clone()));
        h.app.open_many(&h.ctx, [b]);
        h.frame(Default::default());
        h.click(if all { "取消全部" } else { "取消当前" });
        let end = Instant::now() + Duration::from_secs(5);
        while h.app.job.is_some() {
            assert!(Instant::now() < end);
            h.frame(Default::default());
        }
        assert!(!h.app.queue.active());
        assert_eq!(h.app.queue.history.len(), 2);
        assert_eq!(
            h.app
                .queue
                .history
                .iter()
                .filter(|(_, s)| matches!(s, Status::Cancelled))
                .count(),
            if all { 2 } else { 1 }
        );
        assert!(!tmp.path().join("one").exists());
        assert_eq!(tmp.path().join("two").exists(), !all);
    }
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

#[test]
fn empty_settings_button_single_line_and_live_theme_and_english_switch() {
    use crate::i18n::Language;
    use eframe::egui::ThemePreference;

    let ctx = egui::Context::default();
    let _ = crate::fonts::install(&ctx);
    crate::tone::apply(&ctx);
    let mut h = Harness {
        app: Window::default(),
        ctx,
    };

    // 1. Settings button on empty view stays strictly single-line in both Zh and En.
    for (lang, expected) in [(Language::Zh, "偏好设置"), (Language::En, "Settings")] {
        h.app.prefs.language = lang;
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0., 0.), vec2(440., 310.))),
            ..Default::default()
        };
        let output = h.ctx.run(input, |ctx| views::render(&mut h.app, ctx));
        let mut found = false;
        for s in &output.shapes {
            if let egui::Shape::Text(t) = &s.shape
                && t.galley.text() == expected
            {
                assert_eq!(
                    t.galley.rows.len(),
                    1,
                    "{expected:?} must stay on a single line"
                );
                found = true;
            }
        }
        assert!(found, "missing {expected:?} button on empty view");
    }

    // 2. Switching Light/Dark in Preferences updates palette immediately and reverts on Escape.
    h.app.prefs.language = Language::Zh;
    h.app.prefs.theme = ThemePreference::Dark;
    h.ctx.set_theme(ThemePreference::Dark);
    h.frame(Default::default());
    assert_eq!(h.ctx.theme(), egui::Theme::Dark);
    assert_eq!(
        crate::tone::palette(&h.ctx).bg,
        crate::tone::TonePalette::DARK.bg
    );

    h.app.editor.open(&h.app.prefs);
    h.frame(Default::default());
    h.click("浅色");
    h.frame(Default::default());
    assert_eq!(h.ctx.theme(), egui::Theme::Light);
    assert_eq!(
        crate::tone::palette(&h.ctx).bg,
        crate::tone::TonePalette::LIGHT.bg
    );

    // Clicking English switches the preferences dialog live.
    h.click("English");
    let labels = h.frame(Default::default());
    assert!(labels.iter().any(|(s, _)| s == "Save"));

    // Escape discards edits and reverts theme back to Dark.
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
    assert!(!h.app.editor.is_open());
    assert_eq!(h.ctx.theme(), egui::Theme::Dark);
}
