//! Carmine 3.0 design tokens: PDF Expert-inspired clean chrome with neutral grays,
//! white panels, and a blue accent. Every custom widget reads `Tokens::get`.

use std::sync::Arc;

use egui::{Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Stroke, Visuals};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub enum ThemeKind {
    #[default]
    Light,
    Dark,
    Sepia,
    Oled,
}

/// The saved user choice, independent of the light/dark colours currently displayed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub enum ThemePreference {
    System,
    #[default]
    Light,
    Dark,
    Sepia,
    Oled,
}

impl ThemePreference {
    pub fn resolve(self, system: Option<egui::Theme>, fallback: ThemeKind) -> ThemeKind {
        match self {
            Self::Light => ThemeKind::Light,
            Self::Dark => ThemeKind::Dark,
            Self::Sepia => ThemeKind::Sepia,
            Self::Oled => ThemeKind::Oled,
            Self::System => match system {
                Some(egui::Theme::Light) => ThemeKind::Light,
                Some(egui::Theme::Dark) => ThemeKind::Dark,
                None => fallback,
            },
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub enum Accent {
    #[default]
    Expert,
    Carmine,
    Forest,
    Amber,
    Slate,
}

impl Accent {
    pub const OPTIONS: [(Self, &'static str); 5] = [
        (Self::Expert, "Expert blue"),
        (Self::Carmine, "Carmine red"),
        (Self::Forest, "Forest green"),
        (Self::Amber, "Amber"),
        (Self::Slate, "Slate"),
    ];

    pub fn color(self) -> Color32 {
        match self {
            Self::Expert => Color32::from_rgb(0x00, 0x7A, 0xFF),
            Self::Carmine => Color32::from_rgb(0xB4, 0x23, 0x18),
            Self::Forest => Color32::from_rgb(0x2D, 0x70, 0x51),
            Self::Amber => Color32::from_rgb(0xA6, 0x5B, 0x13),
            Self::Slate => Color32::from_rgb(0x55, 0x64, 0x70),
        }
    }

    pub fn color_for(self, kind: ThemeKind) -> Color32 {
        match (self, kind) {
            (Self::Expert, ThemeKind::Dark | ThemeKind::Oled) => Color32::from_rgb(0x40, 0x9C, 0xFF),
            _ => self.color(),
        }
    }
}

fn mix(a: Color32, b: Color32, b_weight: f32) -> Color32 {
    let channel = |x: u8, y: u8| (f32::from(x) * (1.0 - b_weight) + f32::from(y) * b_weight).round() as u8;
    Color32::from_rgb(channel(a.r(), b.r()), channel(a.g(), b.g()), channel(a.b(), b.b()))
}

#[derive(Clone, Copy, Debug)]
pub struct Tokens {
    pub kind: ThemeKind,
    /// Title/tab strip.
    pub titlebar: Color32,
    /// Mode bar, panels.
    pub chrome: Color32,
    pub panel: Color32,
    /// Document area behind pages.
    pub pasteboard: Color32,
    pub card: Color32,
    pub border: Color32,
    pub divider: Color32,
    pub text: Color32,
    pub text_muted: Color32,
    pub text_faint: Color32,
    pub icon: Color32,
    pub hover: Color32,
    pub pressed: Color32,
    pub selected: Color32,
    pub accent: Color32,
    pub accent_text: Color32,
    pub accent_soft: Color32,
    pub field: Color32,
    pub badge_new: Color32,
    pub page_shadow: Color32,
    pub radius: u8,
}

impl Tokens {
    pub fn for_kind_and_accent(kind: ThemeKind, accent: Accent) -> Self {
        let mut tokens = Self::for_kind(kind);
        if accent != Accent::Expert {
            tokens.accent = accent.color_for(kind);
            tokens.accent_text = if tokens.dark() { mix(tokens.accent, Color32::WHITE, 0.48) } else { mix(tokens.accent, Color32::BLACK, 0.18) };
            tokens.accent_soft = mix(tokens.card, tokens.accent, if tokens.dark() { 0.22 } else { 0.12 });
            tokens.selected = tokens.accent_soft;
            tokens.badge_new = tokens.accent;
        }
        tokens
    }

    pub fn for_kind(kind: ThemeKind) -> Self {
        match kind {
            ThemeKind::Light => Self {
                kind,
                titlebar: Color32::from_rgb(0xF5, 0xF5, 0xF5),
                chrome: Color32::from_rgb(0xFA, 0xFA, 0xFA),
                panel: Color32::from_rgb(0xF5, 0xF5, 0xF5),
                pasteboard: Color32::from_rgb(0xED, 0xED, 0xED),
                card: Color32::from_rgb(0xFF, 0xFF, 0xFF),
                border: Color32::from_rgb(0xD1, 0xD1, 0xD6),
                divider: Color32::from_rgb(0xE0, 0xE0, 0xE0),
                text: Color32::from_rgb(0x1D, 0x1D, 0x1F),
                // WCAG AA (4.5:1) on every light surface, the grey pasteboard included (#76).
                text_muted: Color32::from_rgb(0x63, 0x63, 0x66),
                text_faint: Color32::from_rgb(0x6A, 0x6A, 0x6F),
                icon: Color32::from_rgb(0x48, 0x48, 0x4A),
                hover: Color32::from_rgb(0xEE, 0xEE, 0xF0),
                pressed: Color32::from_rgb(0xE0, 0xE0, 0xE2),
                selected: Color32::from_rgb(0xE3, 0xF0, 0xFF),
                accent: Color32::from_rgb(0x00, 0x7A, 0xFF),
                accent_text: Color32::from_rgb(0x00, 0x5E, 0xC7),
                accent_soft: Color32::from_rgb(0xE3, 0xF0, 0xFF),
                field: Color32::from_rgb(0xFF, 0xFF, 0xFF),
                badge_new: Color32::from_rgb(0x00, 0x7A, 0xFF),
                page_shadow: Color32::from_black_alpha(28),
                radius: 6,
            },
            ThemeKind::Dark => Self {
                kind,
                titlebar: Color32::from_rgb(0x1C, 0x1C, 0x1E),
                chrome: Color32::from_rgb(0x2C, 0x2C, 0x2E),
                panel: Color32::from_rgb(0x2C, 0x2C, 0x2E),
                pasteboard: Color32::from_rgb(0x1C, 0x1C, 0x1E),
                card: Color32::from_rgb(0x38, 0x38, 0x3A),
                border: Color32::from_rgb(0x48, 0x48, 0x4A),
                divider: Color32::from_rgb(0x3A, 0x3A, 0x3C),
                text: Color32::from_rgb(0xF2, 0xF2, 0xF7),
                text_muted: Color32::from_rgb(0xAE, 0xAE, 0xB2),
                text_faint: Color32::from_rgb(0xA3, 0xA3, 0xA8),
                icon: Color32::from_rgb(0xD1, 0xD1, 0xD6),
                hover: Color32::from_rgb(0x3A, 0x3A, 0x3C),
                pressed: Color32::from_rgb(0x48, 0x48, 0x4A),
                selected: Color32::from_rgb(0x1A, 0x33, 0x52),
                accent: Color32::from_rgb(0x40, 0x9C, 0xFF),
                accent_text: Color32::from_rgb(0x64, 0xB5, 0xFF),
                accent_soft: Color32::from_rgb(0x1A, 0x33, 0x52),
                field: Color32::from_rgb(0x1C, 0x1C, 0x1E),
                badge_new: Color32::from_rgb(0x40, 0x9C, 0xFF),
                page_shadow: Color32::from_black_alpha(120),
                radius: 6,
            },
            ThemeKind::Sepia => Self {
                kind,
                titlebar: Color32::from_rgb(0xE6, 0xDF, 0xD0),
                chrome: Color32::from_rgb(0xEE, 0xE8, 0xDB),
                panel: Color32::from_rgb(0xE6, 0xDF, 0xD0),
                pasteboard: Color32::from_rgb(0xD9, 0xD0, 0xC0),
                card: Color32::from_rgb(0xF4, 0xED, 0xDF),
                border: Color32::from_rgb(0xCF, 0xC5, 0xB4),
                divider: Color32::from_rgb(0xCF, 0xC5, 0xB4),
                text: Color32::from_rgb(0x33, 0x2C, 0x24),
                text_muted: Color32::from_rgb(0x5D, 0x51, 0x45),
                text_faint: Color32::from_rgb(0x63, 0x56, 0x47),
                icon: Color32::from_rgb(0x4B, 0x3E, 0x32),
                hover: Color32::from_rgb(0xDE, 0xD4, 0xC4),
                pressed: Color32::from_rgb(0xD4, 0xC7, 0xB5),
                selected: Color32::from_rgb(0xDB, 0xE8, 0xF7),
                accent: Color32::from_rgb(0x00, 0x7A, 0xFF),
                accent_text: Color32::from_rgb(0x00, 0x5E, 0xC7),
                accent_soft: Color32::from_rgb(0xDB, 0xE8, 0xF7),
                field: Color32::from_rgb(0xFC, 0xF5, 0xE8),
                badge_new: Color32::from_rgb(0x00, 0x7A, 0xFF),
                page_shadow: Color32::from_black_alpha(34),
                radius: 6,
            },
            ThemeKind::Oled => Self {
                kind,
                titlebar: Color32::BLACK,
                chrome: Color32::from_rgb(0x0C, 0x0C, 0x0C),
                panel: Color32::from_rgb(0x0C, 0x0C, 0x0C),
                pasteboard: Color32::BLACK,
                card: Color32::from_rgb(0x14, 0x14, 0x14),
                border: Color32::from_rgb(0x28, 0x28, 0x28),
                divider: Color32::from_rgb(0x1F, 0x1F, 0x1F),
                text: Color32::from_rgb(0xF2, 0xF2, 0xF7),
                text_muted: Color32::from_rgb(0xBC, 0xBC, 0xBC),
                text_faint: Color32::from_rgb(0xA0, 0xA0, 0xA0),
                icon: Color32::from_rgb(0xDB, 0xDB, 0xDB),
                hover: Color32::from_rgb(0x19, 0x19, 0x19),
                pressed: Color32::from_rgb(0x24, 0x24, 0x24),
                selected: Color32::from_rgb(0x0F, 0x26, 0x40),
                accent: Color32::from_rgb(0x40, 0x9C, 0xFF),
                accent_text: Color32::from_rgb(0x64, 0xB5, 0xFF),
                accent_soft: Color32::from_rgb(0x0F, 0x26, 0x40),
                field: Color32::from_rgb(0x10, 0x10, 0x10),
                badge_new: Color32::from_rgb(0x40, 0x9C, 0xFF),
                page_shadow: Color32::TRANSPARENT,
                radius: 6,
            },
        }
    }

    pub fn get(ctx: &egui::Context) -> Self {
        ctx.data(|d| d.get_temp::<Tokens>(egui::Id::new("carmine-theme"))).unwrap_or_else(|| Self::for_kind(ThemeKind::Light))
    }

    pub fn dark(&self) -> bool {
        matches!(self.kind, ThemeKind::Dark | ThemeKind::Oled)
    }
}

pub fn install_fonts(ctx: &egui::Context) {
    ctx.set_fonts(font_definitions());
}

/// Install the interface fonts with the CJK fallback order for the UI language (Chinese
/// first for Simplified Chinese, Japanese first otherwise). Call it when the language
/// changes; the new faces take effect next frame.
pub fn install_fonts_for(ctx: &egui::Context, prefer_hans: bool) {
    ctx.set_fonts(installed_font_definitions(prefer_hans));
}

/// The name of the installed face [`installed_font_definitions`] may add after the embedded ones.
pub const SYSTEM_FALLBACK: &str = "system-fallback";

/// What [`install_fonts_for`] installs: [`font_definitions_for`], then, on desktop, one face
/// already installed on this machine as the last fallback of every family. It only draws
/// characters no embedded face has (an Arabic file name in a build without craft-fonts);
/// `PDFCRAFT_SYSTEM_FONTS=0` leaves it out.
pub fn installed_font_definitions(prefer_hans: bool) -> FontDefinitions {
    #[cfg_attr(target_arch = "wasm32", expect(unused_mut))]
    let mut fonts = font_definitions_for(prefer_hans);
    #[cfg(not(target_arch = "wasm32"))]
    if let Some(data) = crate::system_fonts::fallback() {
        fonts.font_data.insert(SYSTEM_FALLBACK.to_owned(), data);
        for stack in fonts.families.values_mut() {
            stack.push(SYSTEM_FALLBACK.to_owned());
        }
    }
    fonts
}

/// The interface fonts: Inter (and JetBrains Mono for code) first, then egui's defaults, then
/// the CJK, Arabic and Telugu faces of the optional craft-fonts build input as the last fallback
/// in every family. Without craft-fonts there is no Japanese, Chinese, Arabic or Telugu face here.
pub fn font_definitions() -> FontDefinitions {
    font_definitions_for(false)
}

/// [`font_definitions`] with the CJK fallback order for the UI language. Simplified Chinese
/// must come first in Chinese mode: otherwise shared characters render in the Japanese face
/// while Simplified-only characters (e.g. U+6B22 欢) fall through to the Chinese face, and
/// the mixed vertical metrics sink them below the line.
pub fn font_definitions_for(prefer_hans: bool) -> FontDefinitions {
    let mut fonts = FontDefinitions::default();
    let add = |fonts: &mut FontDefinitions, name: &str, bytes: &'static [u8]| {
        fonts.font_data.insert(name.to_owned(), Arc::new(FontData::from_static(bytes)));
    };
    add(&mut fonts, "Inter", include_bytes!("../../../assets/fonts/Inter-Regular.ttf"));
    add(&mut fonts, "Inter-Medium", include_bytes!("../../../assets/fonts/Inter-Medium.ttf"));
    add(&mut fonts, "Inter-SemiBold", include_bytes!("../../../assets/fonts/Inter-SemiBold.ttf"));
    add(&mut fonts, "JetBrainsMono", include_bytes!("../../../assets/fonts/JetBrainsMono-Regular.ttf"));
    fonts.families.entry(FontFamily::Proportional).or_default().insert(0, "Inter".to_owned());
    fonts.families.entry(FontFamily::Monospace).or_default().insert(0, "JetBrainsMono".to_owned());
    // The same static bytes pdfcraft-fonts uses for Japanese/Chinese text in PDFs: one copy, not two.
    for face in pdfcraft_fonts::ui_cjk_fonts(prefer_hans) {
        let name = face.name();
        // Japanese and Chinese faces have distinct family names, so no collision here.
        if !fonts.font_data.contains_key(&name) {
            add(&mut fonts, &name, face.bytes);
        }
        for family in [FontFamily::Proportional, FontFamily::Monospace] {
            fonts.families.entry(family).or_default().push(name.clone());
        }
    }
    // Arabic-script faces (file names, document titles) and Telugu faces (the Telugu interface,
    // file names) after the CJK ones; the ranges don't overlap.
    for face in pdfcraft_fonts::ui_arabic_fonts().into_iter().chain(pdfcraft_fonts::ui_telugu_fonts()) {
        let name = face.name();
        if !fonts.font_data.contains_key(&name) {
            add(&mut fonts, &name, face.bytes);
        }
        for family in [FontFamily::Proportional, FontFamily::Monospace] {
            let stack = fonts.families.entry(family).or_default();
            if !stack.contains(&name) {
                stack.push(name.clone());
            }
        }
    }
    let fallback: Vec<String> = fonts.families[&FontFamily::Proportional].clone();
    for (fam, primary) in [("medium", "Inter-Medium"), ("semibold", "Inter-SemiBold")] {
        let mut stack = vec![primary.to_owned()];
        stack.extend(fallback.iter().cloned());
        fonts.families.insert(FontFamily::Name(fam.into()), stack);
    }
    fonts
}

pub fn regular(size: f32) -> FontId {
    FontId::proportional(size)
}
pub fn medium(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("medium".into()))
}
pub fn semibold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("semibold".into()))
}

pub fn apply(ctx: &egui::Context, kind: ThemeKind) {
    apply_with_accent(ctx, kind, Accent::Expert);
}

pub fn apply_with_accent(ctx: &egui::Context, kind: ThemeKind, accent: Accent) {
    // egui must use the same theme for popup/menu styles as our custom chrome.
    ctx.set_theme(if matches!(kind, ThemeKind::Dark | ThemeKind::Oled) { egui::Theme::Dark } else { egui::Theme::Light });
    let t = Tokens::for_kind_and_accent(kind, accent);
    ctx.data_mut(|d| d.insert_temp(egui::Id::new("carmine-theme"), t));
    let mut v = if t.dark() { Visuals::dark() } else { Visuals::light() };
    v.panel_fill = t.panel;
    v.window_fill = t.card;
    v.window_stroke = Stroke::new(1.0, t.border);
    v.extreme_bg_color = t.field;
    v.faint_bg_color = t.hover;
    v.selection.bg_fill = t.accent_soft;
    v.selection.stroke = Stroke::new(1.0, t.accent);
    v.hyperlink_color = t.accent_text;
    v.override_text_color = Some(t.text);
    v.window_corner_radius = CornerRadius::same(t.radius);
    v.menu_corner_radius = CornerRadius::same(t.radius);
    v.window_shadow = egui::Shadow { offset: [0, 8], blur: 28, spread: 0, color: Color32::from_black_alpha(if t.dark() { 110 } else { 38 }) };
    v.popup_shadow = egui::Shadow { offset: [0, 4], blur: 16, spread: 0, color: Color32::from_black_alpha(if t.dark() { 90 } else { 30 }) };
    for w in [&mut v.widgets.noninteractive, &mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open] {
        w.corner_radius = CornerRadius::same(t.radius);
        w.fg_stroke.color = t.text;
    }
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, t.divider);
    v.widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
    v.widgets.inactive.bg_fill = t.field;
    v.widgets.inactive.bg_stroke = Stroke::NONE;
    v.widgets.hovered.weak_bg_fill = t.hover;
    v.widgets.hovered.bg_fill = t.hover;
    v.widgets.hovered.bg_stroke = Stroke::NONE;
    v.widgets.active.weak_bg_fill = t.pressed;
    v.widgets.active.bg_fill = t.pressed;
    v.widgets.open.weak_bg_fill = t.hover;
    // Crisper text at 100–150 % scaling (#76): glyphs sit on whole pixels instead of being
    // rendered at quarter-pixel offsets, which egui notes blurs them. In the light theme, a mild
    // gamma darkens the antialiased edges of dark text (egui's default is linear, which reads thin
    // and grey next to the system's text); the dark theme keeps egui's own curve. At 200 % both
    // make little difference.
    v.text_options.subpixel_binning = false;
    if !t.dark() {
        v.text_options.color_transfer_function = egui::epaint::FontColorTransferFunction::Gamma(0.75);
    }
    ctx.set_visuals(v);
    ctx.global_style_mut(|s| {
        s.spacing.item_spacing = egui::vec2(8.0, 6.0);
        s.spacing.button_padding = egui::vec2(10.0, 5.0);
        s.spacing.menu_margin = egui::Margin::same(6);
        s.spacing.scroll.bar_width = 8.0;
        s.spacing.scroll.floating = true;
        s.text_styles.insert(egui::TextStyle::Body, regular(13.0));
        s.text_styles.insert(egui::TextStyle::Button, regular(13.0));
        s.text_styles.insert(egui::TextStyle::Small, regular(11.0));
        s.text_styles.insert(egui::TextStyle::Heading, semibold(17.0));
        s.interaction.tooltip_delay = 0.35;
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// WCAG 2 contrast ratio between two opaque colours.
    fn contrast(a: Color32, b: Color32) -> f32 {
        let lum = |c: Color32| {
            let lin = |v: u8| {
                let s = v as f32 / 255.0;
                if s <= 0.04045 { s / 12.92 } else { ((s + 0.055) / 1.055).powf(2.4) }
            };
            0.2126 * lin(c.r()) + 0.7152 * lin(c.g()) + 0.0722 * lin(c.b())
        };
        let (x, y) = (lum(a) + 0.05, lum(b) + 0.05);
        x.max(y) / x.min(y)
    }

    #[test]
    fn text_is_readable_on_every_surface() {
        // #76: the faintest text (hints, zoom level, captions) was 3.3:1 in the light theme.
        for kind in [ThemeKind::Light, ThemeKind::Dark, ThemeKind::Sepia, ThemeKind::Oled] {
            let t = Tokens::for_kind(kind);
            for (name, fg) in [("text", t.text), ("text_muted", t.text_muted), ("text_faint", t.text_faint)] {
                for bg in [t.chrome, t.panel, t.card, t.pasteboard] {
                    let r = contrast(fg, bg);
                    assert!(r >= 4.5, "{kind:?} {name} on {bg:?}: {r:.2}:1, WCAG AA needs 4.5:1");
                }
            }
        }
    }
}
