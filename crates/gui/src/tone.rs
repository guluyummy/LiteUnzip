//! Tone UI (TN-BRAND-111 v1.3) native theme bridge for `eframe`/`egui`.
//!
//! Maps Tone UI's single-source tokens (`colors`, `geometry`, `typography`, `elevation`)
//! directly to `egui::Visuals` and `egui::Style` for native desktop rendering without
//! a WebView or CSS runtime.

use eframe::egui::{self, Color32, CornerRadius, FontId, Shadow, Stroke, TextStyle, Vec2};

/// Tone UI G² geometry, spacing, and control dimensions (`tokens --slice geometry`).
#[allow(dead_code)]
pub mod geometry {
    pub const RADIUS_SM: u8 = 6;
    pub const RADIUS_MD: u8 = 10;
    pub const RADIUS_LG: u8 = 14;
    pub const RADIUS_XL: u8 = 20;

    pub const CONTROL_H_SM: f32 = 28.0;
    pub const CONTROL_H: f32 = 32.0;
    pub const CONTROL_H_LG: f32 = 36.0;

    pub const SPACE_1: f32 = 4.0;
    pub const SPACE_1_5: f32 = 6.0;
    pub const SPACE_2: f32 = 8.0;
    pub const SPACE_3: f32 = 12.0;
    pub const SPACE_4: f32 = 16.0;
    pub const SPACE_5: f32 = 20.0;
    pub const SPACE_6: f32 = 24.0;

    pub const GAP_INLINE: f32 = 6.0;
    pub const GAP_FIELD: f32 = 10.0;
    pub const GAP_SECTION: f32 = 16.0;

    pub const ICON_SM: f32 = 14.0;
    pub const ICON_MD: f32 = 16.0;
    pub const ICON_LG: f32 = 20.0;
    pub const ICON_STROKE: f32 = 1.5;
}

/// Tone UI compact desktop typography scale with strict 12px floor (`tokens --slice typography`).
#[allow(dead_code)]
pub mod typography {
    pub const TEXT_XS: f32 = 12.0;
    pub const TEXT_SM: f32 = 12.5;
    pub const TEXT_CAPTION: f32 = 13.0;
    pub const TEXT_BASE: f32 = 13.5;
    pub const TEXT_LG: f32 = 15.0;
    pub const TEXT_XL: f32 = 16.5;
}

/// Pure Architectural Neutral & semantic status palette (`tokens --slice colors`).
#[allow(dead_code)]
#[derive(Clone, Copy, Debug)]
pub struct TonePalette {
    pub bg: Color32,
    pub bg_subtle: Color32,
    pub bg_recessed: Color32,
    pub bg_surface: Color32,
    pub bg_elevated: Color32,
    pub bg_popover: Color32,
    pub bg_input: Color32,
    pub bg_hover: Color32,
    pub bg_selected: Color32,
    pub bg_active: Color32,

    pub ink: Color32,
    pub ink_secondary: Color32,
    pub ink_muted: Color32,
    pub ink_faint: Color32,
    pub ink_disabled: Color32,

    pub primary: Color32,
    pub primary_hover: Color32,
    pub primary_active: Color32,
    pub ink_on_primary: Color32,

    pub secondary: Color32,
    pub secondary_hover: Color32,
    pub ink_on_secondary: Color32,

    pub accent_soft: Color32,
    pub accent_border: Color32,
    pub selection_bg: Color32,
    pub selection_ink: Color32,

    pub border: Color32,
    pub border_subtle: Color32,
    pub border_control: Color32,
    pub border_strong: Color32,
    pub border_hover: Color32,

    pub success: Color32,
    pub success_ink: Color32,
    pub success_soft: Color32,
    pub success_border: Color32,

    pub warning: Color32,
    pub warning_ink: Color32,
    pub warning_soft: Color32,
    pub warning_border: Color32,

    pub danger: Color32,
    pub danger_ink: Color32,
    pub danger_soft: Color32,
    pub danger_border: Color32,

    pub info: Color32,
    pub info_ink: Color32,
    pub info_soft: Color32,
    pub info_border: Color32,
}

impl TonePalette {
    /// Tone UI Light palette (`#ffffff` / `#fafafa` / `#09090b`).
    pub const LIGHT: Self = Self {
        bg: Color32::from_rgb(0xff, 0xff, 0xff),
        bg_subtle: Color32::from_rgb(0xfa, 0xfa, 0xfa),
        bg_recessed: Color32::from_rgb(0xf4, 0xf4, 0xf5),
        bg_surface: Color32::from_rgb(0xff, 0xff, 0xff),
        bg_elevated: Color32::from_rgb(0xff, 0xff, 0xff),
        bg_popover: Color32::from_rgb(0xff, 0xff, 0xff),
        bg_input: Color32::from_rgb(0xff, 0xff, 0xff),
        bg_hover: Color32::from_rgb(0xf5, 0xf5, 0xf6),
        bg_selected: Color32::from_rgb(0xf0, 0xf0, 0xf2),
        bg_active: Color32::from_rgb(0xea, 0xea, 0xed),

        ink: Color32::from_rgb(0x09, 0x09, 0x0b),
        ink_secondary: Color32::from_rgb(0x32, 0x32, 0x36),
        ink_muted: Color32::from_rgb(0x50, 0x50, 0x56),
        ink_faint: Color32::from_rgb(0x64, 0x64, 0x6b),
        ink_disabled: Color32::from_rgb(0xa1, 0xa1, 0xaa),

        primary: Color32::from_rgb(0x09, 0x09, 0x0b),
        primary_hover: Color32::from_rgb(0x27, 0x27, 0x2a),
        primary_active: Color32::from_rgb(0x00, 0x00, 0x00),
        ink_on_primary: Color32::from_rgb(0xff, 0xff, 0xff),

        secondary: Color32::from_rgb(0xf4, 0xf4, 0xf5),
        secondary_hover: Color32::from_rgb(0xe8, 0xe8, 0xeb),
        ink_on_secondary: Color32::from_rgb(0x09, 0x09, 0x0b),

        accent_soft: Color32::from_rgb(0xf4, 0xf4, 0xf5),
        accent_border: Color32::from_rgb(0xd4, 0xd4, 0xd8),
        selection_bg: Color32::from_rgba_premultiplied(1, 1, 1, 31),
        selection_ink: Color32::from_rgb(0x09, 0x09, 0x0b),

        border: Color32::from_rgb(0xe8, 0xe8, 0xeb),
        border_subtle: Color32::from_rgb(0xf1, 0xf1, 0xf3),
        border_control: Color32::from_rgb(0x8c, 0x8c, 0x91),
        border_strong: Color32::from_rgb(0xd4, 0xd4, 0xd8),
        border_hover: Color32::from_rgb(0x71, 0x71, 0x76),

        success: Color32::from_rgb(0x1a, 0x7e, 0x64),
        success_ink: Color32::from_rgb(0x15, 0x6f, 0x57),
        success_soft: Color32::from_rgb(0xee, 0xf8, 0xf3),
        success_border: Color32::from_rgb(0xcd, 0xe8, 0xdb),

        warning: Color32::from_rgb(0xb8, 0x77, 0x00),
        warning_ink: Color32::from_rgb(0x8a, 0x4f, 0x00),
        warning_soft: Color32::from_rgb(0xfc, 0xf8, 0xe3),
        warning_border: Color32::from_rgb(0xee, 0xdf, 0xa4),

        danger: Color32::from_rgb(0xce, 0x2d, 0x32),
        danger_ink: Color32::from_rgb(0xbf, 0x23, 0x28),
        danger_soft: Color32::from_rgb(0xfd, 0xf1, 0xf2),
        danger_border: Color32::from_rgb(0xf4, 0xd1, 0xd2),

        info: Color32::from_rgb(0x25, 0x63, 0xa8),
        info_ink: Color32::from_rgb(0x1d, 0x57, 0x96),
        info_soft: Color32::from_rgb(0xf2, 0xf6, 0xfb),
        info_border: Color32::from_rgb(0xd7, 0xe4, 0xf2),
    };

    /// Tone UI Dark palette (`#0a0a0b` / `#171719` / `#fafafa`).
    pub const DARK: Self = Self {
        bg: Color32::from_rgb(0x0a, 0x0a, 0x0b),
        bg_subtle: Color32::from_rgb(0x12, 0x12, 0x13),
        bg_recessed: Color32::from_rgb(0x0f, 0x0f, 0x10),
        bg_surface: Color32::from_rgb(0x17, 0x17, 0x19),
        bg_elevated: Color32::from_rgb(0x22, 0x22, 0x25),
        bg_popover: Color32::from_rgb(0x1d, 0x1d, 0x20),
        bg_input: Color32::from_rgb(0x12, 0x12, 0x13),
        bg_hover: Color32::from_rgb(0x25, 0x25, 0x28),
        bg_selected: Color32::from_rgb(0x2c, 0x2c, 0x30),
        bg_active: Color32::from_rgb(0x31, 0x31, 0x36),

        ink: Color32::from_rgb(0xfa, 0xfa, 0xfa),
        ink_secondary: Color32::from_rgb(0xd4, 0xd4, 0xd8),
        ink_muted: Color32::from_rgb(0xb4, 0xb4, 0xba),
        ink_faint: Color32::from_rgb(0x94, 0x94, 0x9b),
        ink_disabled: Color32::from_rgb(0x52, 0x52, 0x5b),

        primary: Color32::from_rgb(0xfa, 0xfa, 0xfa),
        primary_hover: Color32::from_rgb(0xe4, 0xe4, 0xe7),
        primary_active: Color32::from_rgb(0xff, 0xff, 0xff),
        ink_on_primary: Color32::from_rgb(0x0a, 0x0a, 0x0b),

        secondary: Color32::from_rgb(0x22, 0x22, 0x25),
        secondary_hover: Color32::from_rgb(0x2d, 0x2d, 0x32),
        ink_on_secondary: Color32::from_rgb(0xfa, 0xfa, 0xfa),

        accent_soft: Color32::from_rgb(0x23, 0x23, 0x26),
        accent_border: Color32::from_rgb(0x3f, 0x3f, 0x44),
        selection_bg: Color32::from_rgba_premultiplied(50, 50, 50, 51),
        selection_ink: Color32::from_rgb(0xfa, 0xfa, 0xfa),

        border: Color32::from_rgb(0x26, 0x26, 0x29),
        border_subtle: Color32::from_rgb(0x1f, 0x1f, 0x22),
        border_control: Color32::from_rgb(0x6d, 0x6d, 0x73),
        border_strong: Color32::from_rgb(0x3f, 0x3f, 0x44),
        border_hover: Color32::from_rgb(0x86, 0x86, 0x8d),

        success: Color32::from_rgb(0x23, 0x7f, 0x66),
        success_ink: Color32::from_rgb(0x1f, 0xd8, 0xa4),
        success_soft: Color32::from_rgb(0x17, 0x28, 0x23),
        success_border: Color32::from_rgb(0x24, 0x51, 0x44),

        warning: Color32::from_rgb(0xff, 0xc5, 0x3d),
        warning_ink: Color32::from_rgb(0xff, 0xca, 0x16),
        warning_soft: Color32::from_rgb(0x2c, 0x26, 0x16),
        warning_border: Color32::from_rgb(0x5c, 0x4b, 0x22),

        danger: Color32::from_rgb(0xcb, 0x3c, 0x41),
        danger_ink: Color32::from_rgb(0xff, 0x95, 0x92),
        danger_soft: Color32::from_rgb(0x2b, 0x18, 0x19),
        danger_border: Color32::from_rgb(0x5f, 0x29, 0x2b),

        info: Color32::from_rgb(0x12, 0x73, 0xc4),
        info_ink: Color32::from_rgb(0x70, 0xb8, 0xff),
        info_soft: Color32::from_rgb(0x15, 0x23, 0x31),
        info_border: Color32::from_rgb(0x1e, 0x48, 0x6e),
    };
}

/// Returns the active Light or Dark Tone UI palette for the current `egui::Context`.
pub fn palette(ctx: &egui::Context) -> &'static TonePalette {
    if ctx.theme() == egui::Theme::Dark {
        &TonePalette::DARK
    } else {
        &TonePalette::LIGHT
    }
}

/// Builds `egui::Visuals` aligned with Tone UI v1.3 solid-first architectural neutrals.
pub fn visuals(p: &TonePalette, dark: bool) -> egui::Visuals {
    let mut v = if dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };

    v.override_text_color = Some(p.ink);
    v.hyperlink_color = p.info_ink;
    v.faint_bg_color = p.bg_subtle;
    v.extreme_bg_color = p.bg_input;
    v.code_bg_color = p.bg_recessed;
    v.panel_fill = p.bg_subtle;
    v.window_fill = p.bg_popover;
    v.window_stroke = Stroke::new(1.0_f32, p.border);
    v.window_corner_radius = CornerRadius::same(geometry::RADIUS_MD);
    v.menu_corner_radius = CornerRadius::same(geometry::RADIUS_MD);
    v.warn_fg_color = p.warning_ink;
    v.error_fg_color = p.danger_ink;

    v.selection.bg_fill = p.selection_bg;
    v.selection.stroke = Stroke::new(1.5_f32, p.primary);

    let radius_sm = CornerRadius::same(geometry::RADIUS_SM);
    v.widgets.noninteractive.bg_fill = p.bg_surface;
    v.widgets.noninteractive.weak_bg_fill = p.bg_subtle;
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, p.border);
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, p.ink_secondary);
    v.widgets.noninteractive.corner_radius = radius_sm;

    v.widgets.inactive.bg_fill = p.secondary;
    v.widgets.inactive.weak_bg_fill = p.secondary;
    v.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, p.border_strong);
    v.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, p.ink_on_secondary);
    v.widgets.inactive.corner_radius = radius_sm;

    v.widgets.hovered.bg_fill = p.secondary_hover;
    v.widgets.hovered.weak_bg_fill = p.secondary_hover;
    v.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, p.border_hover);
    v.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, p.ink);
    v.widgets.hovered.corner_radius = radius_sm;
    v.widgets.hovered.expansion = 0.0;

    v.widgets.active.bg_fill = p.bg_active;
    v.widgets.active.weak_bg_fill = p.bg_active;
    v.widgets.active.bg_stroke = Stroke::new(1.0_f32, p.primary);
    v.widgets.active.fg_stroke = Stroke::new(1.0_f32, p.ink);
    v.widgets.active.corner_radius = radius_sm;
    v.widgets.active.expansion = 0.0;

    v.widgets.open.bg_fill = p.bg_popover;
    v.widgets.open.weak_bg_fill = p.secondary_hover;
    v.widgets.open.bg_stroke = Stroke::new(1.0_f32, p.border_hover);
    v.widgets.open.fg_stroke = Stroke::new(1.0_f32, p.ink);
    v.widgets.open.corner_radius = radius_sm;

    v.popup_shadow = Shadow {
        offset: [0, 6],
        blur: 16,
        spread: 0,
        color: if dark {
            Color32::from_rgba_premultiplied(0, 0, 0, 140)
        } else {
            Color32::from_rgba_premultiplied(9, 9, 11, 24)
        },
    };
    v.window_shadow = v.popup_shadow;
    v
}

fn configure_style(style: &mut egui::Style, p: &TonePalette, dark: bool) {
    style.visuals = visuals(p, dark);
    style.spacing.item_spacing = Vec2::new(6.0, 6.0);
    style.spacing.button_padding = Vec2::new(10.0, 4.0);
    style.spacing.interact_size.y = 26.0;
    style.spacing.combo_height = 200.0;

    style
        .text_styles
        .insert(TextStyle::Small, FontId::proportional(typography::TEXT_XS));
    style
        .text_styles
        .insert(TextStyle::Body, FontId::proportional(typography::TEXT_BASE));
    style.text_styles.insert(
        TextStyle::Button,
        FontId::proportional(typography::TEXT_CAPTION),
    );
    style
        .text_styles
        .insert(TextStyle::Monospace, FontId::monospace(typography::TEXT_XS));
    style.text_styles.insert(
        TextStyle::Heading,
        FontId::proportional(typography::TEXT_XL),
    );
}

/// Installs both Light and Dark Tone UI themes on `ctx`, following OS appearance.
pub fn apply(ctx: &egui::Context) {
    ctx.style_mut_of(egui::Theme::Light, |style| {
        configure_style(style, &TonePalette::LIGHT, false);
    });
    ctx.style_mut_of(egui::Theme::Dark, |style| {
        configure_style(style, &TonePalette::DARK, true);
    });
}

/// Tone UI primary CTA button (`--tone-primary` fill + `--tone-ink-on-primary` ink).
pub fn primary_button<'a>(label: &'a str, p: &TonePalette) -> egui::Button<'a> {
    egui::Button::new(
        egui::RichText::new(label)
            .size(typography::TEXT_CAPTION)
            .color(p.ink_on_primary)
            .strong(),
    )
    .wrap_mode(egui::TextWrapMode::Extend)
    .fill(p.primary)
    .stroke(Stroke::NONE)
    .corner_radius(geometry::RADIUS_SM)
    .min_size(Vec2::new(88.0, 30.0))
}

/// Tone UI compact secondary action button (single-line, subtle neutral surface, 26px height).
pub fn secondary_button<'a>(label: &'a str, p: &TonePalette) -> egui::Button<'a> {
    egui::Button::new(
        egui::RichText::new(label)
            .size(typography::TEXT_XS)
            .color(p.ink_secondary),
    )
    .wrap_mode(egui::TextWrapMode::Extend)
    .fill(p.bg_surface)
    .stroke(Stroke::new(1.0_f32, p.border))
    .corner_radius(geometry::RADIUS_SM)
    .min_size(Vec2::new(64.0, 26.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn relative_luminance(c: Color32) -> f64 {
        fn channel(v: u8) -> f64 {
            let s = f64::from(v) / 255.0;
            if s <= 0.03928 {
                s / 12.92
            } else {
                ((s + 0.055) / 1.055).powf(2.4)
            }
        }
        0.2126 * channel(c.r()) + 0.7152 * channel(c.g()) + 0.0722 * channel(c.b())
    }

    fn contrast_ratio(a: Color32, b: Color32) -> f64 {
        let l1 = relative_luminance(a);
        let l2 = relative_luminance(b);
        let (hi, lo) = if l1 > l2 { (l1, l2) } else { (l2, l1) };
        (hi + 0.05) / (lo + 0.05)
    }

    #[test]
    fn palettes_meet_wcag_aa_contrast_and_typography_floor() {
        for (name, p) in [("light", TonePalette::LIGHT), ("dark", TonePalette::DARK)] {
            assert!(
                contrast_ratio(p.ink, p.bg_surface) >= 4.5,
                "{name} ink on surface"
            );
            assert!(
                contrast_ratio(p.ink_muted, p.bg_subtle) >= 4.5,
                "{name} muted ink on subtle"
            );
            assert!(
                contrast_ratio(p.ink_on_primary, p.primary) >= 4.5,
                "{name} primary button"
            );
            assert!(
                contrast_ratio(p.success_ink, p.bg_surface) >= 4.5,
                "{name} success ink"
            );
            assert!(
                contrast_ratio(p.warning_ink, p.bg_surface) >= 4.5,
                "{name} warning ink"
            );
            assert!(
                contrast_ratio(p.danger_ink, p.bg_surface) >= 4.5,
                "{name} danger ink"
            );
        }

        let ctx = egui::Context::default();
        apply(&ctx);
        for theme in [egui::Theme::Light, egui::Theme::Dark] {
            let style = ctx.style_of(theme);
            for (kind, font_id) in &style.text_styles {
                assert!(
                    font_id.size >= typography::TEXT_XS,
                    "{theme:?} {kind:?} below 12px floor: {}",
                    font_id.size
                );
            }
        }
    }
}
