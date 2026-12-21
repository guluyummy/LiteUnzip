//! Tone UI self-hosted / zero-CDN bilingual font loader for `egui`.
//!
//! Optimized for fast cold startup and harmonious CJK/Latin baseline alignment:
//! - Self-hosted Tone UI fonts (`MiSans`, `Inter`, `IBM Plex Mono`) in local asset dirs
//!   or explicit env overrides are loaded first (zero remote hotlinking).
//! - On macOS system-native fallback (`fonts-system`), `PingFang.ttc` serves both CJK and
//!   harmonized Latin glyphs in Proportional (avoiding dual-font baseline jitter and cutting
//!   startup I/O), paired with `SFNSMono.ttf` / `Menlo.ttc` for Monospace metrics/indices.

use eframe::egui::{Context, FontData, FontDefinitions, FontFamily};
use std::path::PathBuf;

const CJK_SAMPLE: &str = "轻解压中文预览编码图片資料檔案";
const LATIN_SAMPLE: &str = "ABCabc0123456789.-_/·%";
const MONO_SAMPLE: &str = "0123456789abcdefABCDEF/._-:";

fn local_font_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(dir) = std::env::var_os("ZIP_GUI_FONT_DIR") {
        dirs.push(PathBuf::from(dir));
    }
    if let Ok(exe) = std::env::current_exe()
        && let Some(macos_dir) = exe.parent()
    {
        dirs.push(macos_dir.join("../Resources/fonts"));
        dirs.push(macos_dir.join("fonts"));
    }
    dirs.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets/fonts"));
    if let Some(home) = std::env::var_os("HOME") {
        let home = PathBuf::from(home);
        dirs.push(home.join("Library/Fonts"));
        dirs.push(home.join(".local/share/fonts"));
    }
    dirs.push(PathBuf::from("/Library/Fonts"));
    dirs
}

// epaint centers the full line (including the gap below the baseline).
// Font coordinates grow upwards, while FontTweak moves the ink down in ems.
// Use the median ink center so punctuation and descenders don't skew the face.
fn optical_offset(face: &ttf_parser::Face<'_>, sample: &str) -> f32 {
    let mut centers: Vec<_> = sample
        .chars()
        .filter_map(|c| {
            let bounds = face.glyph_bounding_box(face.glyph_index(c)?)?;
            Some((f32::from(bounds.y_min) + f32::from(bounds.y_max)) * 0.5)
        })
        .collect();
    if centers.is_empty() {
        return 0.0;
    }
    centers.sort_unstable_by(f32::total_cmp);
    let ink = centers[centers.len() / 2];
    let line = (f32::from(face.ascender()) + f32::from(face.descender())
        - f32::from(face.line_gap()))
        * 0.5;
    (ink - line) / f32::from(face.units_per_em())
}

fn load_matching_font(
    env_override: &str,
    self_hosted_names: &[&str],
    system_paths: &[&str],
    sample: &str,
) -> Option<FontData> {
    let mut candidates = Vec::new();
    if let Some(path) = std::env::var_os(env_override) {
        candidates.push(PathBuf::from(path));
    }
    for dir in local_font_dirs() {
        for name in self_hosted_names {
            let p = dir.join(name);
            if p.is_file() {
                candidates.push(p);
            }
        }
    }
    candidates.extend(system_paths.iter().map(PathBuf::from));

    for path in candidates {
        let Ok(bytes) = std::fs::read(&path) else {
            continue;
        };
        let count = ttf_parser::fonts_in_collection(&bytes).unwrap_or(1);
        for index in 0..count {
            let Ok(face) = ttf_parser::Face::parse(&bytes, index) else {
                continue;
            };
            if sample.chars().all(|c| face.glyph_index(c).is_some()) {
                let offset = optical_offset(&face, sample);
                let mut font = FontData::from_owned(bytes);
                font.index = index;
                font.tweak.y_offset_factor = offset;
                return Some(font);
            }
        }
    }
    None
}

/// Only loads an explicit/self-hosted Latin font (e.g. Inter / Instrument Sans).
/// When absent, the primary CJK font (e.g. PingFang SC) handles both Latin and CJK
/// with unified x-height and baseline.
fn self_hosted_latin_font() -> Option<FontData> {
    load_matching_font(
        "ZIP_GUI_LATIN_FONT",
        &[
            "InterVariable.ttf",
            "Inter-Variable.ttf",
            "Inter-Regular.ttf",
            "Inter-Regular.otf",
            "InstrumentSans-Variable.ttf",
            "InstrumentSans-Regular.ttf",
        ],
        &[],
        LATIN_SAMPLE,
    )
}

fn mono_font() -> Option<FontData> {
    load_matching_font(
        "ZIP_GUI_MONO_FONT",
        &[
            "IBMPlexMono-Regular.ttf",
            "IBMPlexMono-Text.ttf",
            "IBMPlexMono-Regular.otf",
        ],
        &[
            "/System/Library/Fonts/SFNSMono.ttf",
            "/System/Library/Fonts/Menlo.ttc",
            "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf",
        ],
        MONO_SAMPLE,
    )
}

fn chinese_font() -> Option<FontData> {
    load_matching_font(
        "ZIP_GUI_FONT",
        &[
            "MiSans-VF.ttf",
            "MiSans-Regular.ttf",
            "MiSans-Normal.ttf",
            "MiSans-Regular.otf",
            "HarmonyOS_Sans_SC_Regular.ttf",
            "OPPOSans-R.ttf",
        ],
        &[
            "/System/Library/Fonts/PingFang.ttc",
            "/System/Library/Fonts/Hiragino Sans GB.ttc",
            "/System/Library/Fonts/STHeiti Light.ttc",
            "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
            "/usr/share/fonts/truetype/wqy/wqy-zenhei.ttc",
        ],
        CJK_SAMPLE,
    )
}

pub fn install(ctx: &Context) -> bool {
    let Some(cjk) = chinese_font() else {
        return false;
    };
    let mut defs = FontDefinitions::default();

    defs.font_data.insert("tone-cjk".into(), cjk.into());

    let prop = defs.families.entry(FontFamily::Proportional).or_default();
    if let Some(latin) = self_hosted_latin_font() {
        defs.font_data.insert("tone-latin".into(), latin.into());
        prop.insert(0, "tone-latin".into());
        prop.insert(1, "tone-cjk".into());
    } else {
        prop.insert(0, "tone-cjk".into());
    }

    let mono = defs.families.entry(FontFamily::Monospace).or_default();
    if let Some(m) = mono_font() {
        defs.font_data.insert("tone-mono".into(), m.into());
        mono.insert(0, "tone-mono".into());
        mono.insert(1, "tone-cjk".into());
    } else {
        mono.insert(0, "tone-cjk".into());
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
            for font in [FontId::proportional(13.5), FontId::monospace(12.0)] {
                for c in
                    "轻解压智能解压选择文件拖入编码密码预览取消图片繁體中文報告歧义漏ZIP7zRAR0123456789/._-·%"
                        .chars()
                {
                    assert!(fonts.has_glyph(&font, c), "missing {c}");
                }
            }
        });
    });
}
