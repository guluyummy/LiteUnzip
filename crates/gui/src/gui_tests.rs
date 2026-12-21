use super::*;
use egui::{Event, Pos2, RawInput, Rect, pos2, vec2};
use std::time::{Duration, Instant};

struct Harness {
    app: Window,
    ctx: egui::Context,
}

impl Harness {
    fn frame(&mut self, mut input: RawInput) -> Vec<(String, Pos2)> {
        input.screen_rect = Some(Rect::from_min_size(pos2(0., 0.), vec2(620., 530.)));
        let output = self.ctx.run(input, |ctx| self.app.render(ctx));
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
    assert!(temp.path().join("漏.txt").is_file());
    assert!(!temp.path().join("©.txt").exists());
}
