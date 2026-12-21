mod fonts;
#[cfg(test)]
mod gui_tests;
mod icons;
mod job;
mod state;
mod tone;
mod views;

use eframe::egui;
use state::Window;
use std::path::PathBuf;

fn main() -> eframe::Result {
    let initial = std::env::args_os()
        .skip(1)
        .map(PathBuf::from)
        .find(|p| p.is_file());
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([440., 310.])
            .with_min_inner_size([380., 260.]),
        ..Default::default()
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
            if let Some(path) = initial {
                app.open(ctx, path);
            }
            Ok(Box::new(app))
        }),
    )
}

impl eframe::App for Window {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        views::render(self, ctx);
    }
}
