//! AppKit callbacks and eframe updates run on the main thread.
use crate::Window;
#[cfg(target_os = "macos")]
use eframe::egui;
use std::path::PathBuf;

#[derive(Default)]
struct Inbox {
    pending: Option<PathBuf>,
    #[cfg(target_os = "macos")]
    context: Option<egui::Context>,
}

impl Inbox {
    fn take_ready(&mut self, window: &Window) -> Option<PathBuf> {
        if window.extracting || window.closing {
            return None;
        }
        self.pending.take()
    }
}

#[cfg(target_os = "macos")]
mod native {
    use super::*;
    use std::{
        cell::RefCell,
        ffi::{CStr, OsStr, c_char},
        os::unix::ffi::OsStrExt,
    };

    thread_local! {
        static INBOX: RefCell<Inbox> = RefCell::new(Inbox::default());
    }

    #[unsafe(no_mangle)]
    unsafe extern "C" fn zip_gui_open(path: *const c_char) {
        // NSURL owns the NUL-terminated bytes for the duration of the callback.
        let path = OsStr::from_bytes(unsafe { CStr::from_ptr(path) }.to_bytes()).to_owned();
        let ctx = INBOX.with_borrow_mut(|inbox| {
            inbox.pending = Some(path.into());
            inbox.context.clone()
        });
        if let Some(ctx) = ctx {
            ctx.request_repaint();
        }
    }

    #[test]
    fn callback_copies_path_before_appkit_releases_it() {
        let name = std::ffi::CString::new("/tmp/中文 100%.7z").unwrap();
        unsafe { zip_gui_open(name.as_ptr()) };
        drop(name);
        let received = INBOX.with_borrow_mut(|inbox| inbox.pending.take());
        assert_eq!(received, Some("/tmp/中文 100%.7z".into()));
    }

    pub fn listen() {
        unsafe extern "C" {
            fn zip_gui_listen();
        }
        // Called once on the main thread before starting winit.
        unsafe { zip_gui_listen() };
    }

    pub fn dispatch(window: &mut Window, ctx: &egui::Context) {
        let path = INBOX.with_borrow_mut(|inbox| {
            inbox.context.get_or_insert_with(|| ctx.clone());
            inbox.take_ready(window)
        });
        if let Some(path) = path {
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
            window.open(ctx, path);
        }
    }
}
#[cfg(target_os = "macos")]
pub use native::*;

#[test]
fn cold_open_and_latest_busy_request_are_consumed_once() {
    let mut inbox = Inbox {
        pending: Some("cold.zip".into()),
        ..Default::default()
    };
    let mut window = Window::default();
    assert_eq!(inbox.take_ready(&window), Some("cold.zip".into()));
    window.extracting = true;
    for name in ["a.rar", "中文 b.7z"] {
        inbox.pending = Some(name.into());
        assert_eq!(inbox.take_ready(&window), None);
    }
    window.extracting = false;
    assert_eq!(inbox.take_ready(&window), Some("中文 b.7z".into()));
    assert_eq!(inbox.take_ready(&window), None);
    window.closing = true;
    inbox.pending = Some("ignored.zip".into());
    assert!(inbox.take_ready(&window).is_none());
}
