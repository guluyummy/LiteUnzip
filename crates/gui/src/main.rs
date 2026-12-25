mod fonts;
#[cfg(test)]
mod gui_tests;
mod i18n;
mod icons;
mod job;
#[cfg(any(target_os = "macos", test))]
mod mac_open;
mod preferences;
mod queue;
mod state;
mod tone;
mod tree;
mod views;

use eframe::egui;
use state::Window;
use std::path::PathBuf;

fn main() -> eframe::Result {
    #[cfg(target_os = "macos")]
    mac_open::listen();
    let initial = std::env::args_os()
        .skip(1)
        .map(PathBuf::from)
        .filter(|p| p.is_file());
    #[cfg(target_os = "macos")]
    let icon = std::env::current_exe()
        .ok()
        .and_then(|exe| Some(exe.parent()?.parent()?.join("Resources/AppIcon.png")))
        .and_then(|path| std::fs::read(path).ok())
        .and_then(|bytes| eframe::icon_data::from_png_bytes(&bytes).ok());
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([440., 310.])
            .with_min_inner_size([380., 260.]),
        ..Default::default()
    };
    #[cfg(target_os = "macos")]
    let options = if let Some(icon) = icon {
        eframe::NativeOptions {
            viewport: options.viewport.with_icon(icon),
            ..options
        }
    } else {
        options
    };
    eframe::run_native(
        "轻解压",
        options,
        Box::new(move |cc| {
            let ctx = &cc.egui_ctx;
            if !fonts::install(ctx) {
                let msg =
                    "No Chinese font found. Set ZIP_GUI_FONT to a Chinese TTF, OTF or TTC file.";
                rfd::MessageDialog::new()
                    .set_title("Zip GUI")
                    .set_description(msg)
                    .show();
                return Err(std::io::Error::other(msg).into());
            }
            tone::apply(ctx);
            let mut app = Window::default();
            match preferences::Preferences::load() {
                Ok(prefs) => {
                    ctx.set_theme(prefs.theme);
                    ctx.send_viewport_cmd(egui::ViewportCommand::Title(
                        prefs.language.window_title().into(),
                    ));
                    app.prefs = prefs;
                }
                Err(err) => {
                    rfd::MessageDialog::new()
                        .set_title("无法读取偏好设置")
                        .set_description(format!("将使用默认设置。{err}"))
                        .show();
                }
            }
            app.open_many(ctx, initial);
            Ok(Box::new(app))
        }),
    )
}

impl eframe::App for Window {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        views::render(self, ctx);
    }
}
