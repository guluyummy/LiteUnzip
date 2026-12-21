use eframe::egui::{Context, FontData, FontDefinitions, FontFamily};
use std::path::PathBuf;

fn chinese_font() -> Option<FontData> {
    let paths = [
        "/System/Library/Fonts/PingFang.ttc",
        "/System/Library/Fonts/STHeiti Light.ttc",
        "/System/Library/Fonts/Hiragino Sans GB.ttc",
        "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
        "/usr/share/fonts/truetype/wqy/wqy-zenhei.ttc",
    ];
    for path in std::env::var_os("ZIP_GUI_FONT")
        .map(PathBuf::from)
        .into_iter()
        .chain(paths.map(PathBuf::from))
    {
        let Ok(bytes) = std::fs::read(path) else {
            continue;
        };
        let count = ttf_parser::fonts_in_collection(&bytes).unwrap_or(1);
        for index in 0..count {
            let Ok(face) = ttf_parser::Face::parse(&bytes, index) else {
                continue;
            };
            if "轻解压中文预览编码图片資料檔案"
                .chars()
                .all(|c| face.glyph_index(c).is_some())
            {
                let mut font = FontData::from_owned(bytes);
                font.index = index;
                return Some(font);
            }
        }
    }
    None
}

pub fn install(ctx: &Context) -> bool {
    let Some(font) = chinese_font() else {
        return false;
    };
    let mut defs = FontDefinitions::default();
    defs.font_data.insert("cjk".into(), font.into());
    for family in [FontFamily::Proportional, FontFamily::Monospace] {
        defs.families.entry(family).or_default().push("cjk".into());
    }
    ctx.set_fonts(defs);
    true
}

#[cfg(all(test, target_os = "macos"))]
#[test]
fn macos_font_renders_chinese_labels_and_paths() {
    use eframe::egui::{FontId, RawInput};
    let ctx = Context::default();
    assert!(install(&ctx));
    let _ = ctx.run(RawInput::default(), |ctx| {
        ctx.fonts_mut(|fonts| {
            for font in [FontId::proportional(15.), FontId::monospace(15.)] {
                for c in "轻解压智能解压选择文件拖入编码密码预览取消图片繁體中文報告歧义漏".chars()
                {
                    assert!(fonts.has_glyph(&font, c), "missing {c}");
                }
            }
        });
    });
}
