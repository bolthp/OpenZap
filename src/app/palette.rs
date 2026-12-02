//! Colour schemes (VS Code-like) and the egui style built from them.

use eframe::egui::{self, Color32, CornerRadius, Stroke};
use openzap::config::Theme;

/// One colour scheme. egui keeps one style for dark and one for light mode;
/// each holds the visuals of one scheme.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Scheme {
    dark: bool,
    /// Windows, dialogs, the area behind the video.
    bg: Color32,
    /// Side panels (the channel list).
    panel: Color32,
    /// Separators and widget borders.
    line: Color32,
    /// Text fields, combo boxes, buttons with a frame.
    field: Color32,
    /// Hovered rows and buttons.
    hover: Color32,
    fg: Color32,
    /// Secondary text: programme titles, descriptions.
    fg2: Color32,
    /// Times; also the keyboard focus outline and progress lines.
    time: Color32,
    /// Selected rows and toggles.
    sel: Color32,
    sel_fg: Color32,
    /// The stripe that marks the channel on screen.
    accent: Color32,
}

const fn rgb(hex: u32) -> Color32 {
    Color32::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

pub(super) const DARK_MODERN: Scheme = Scheme {
    dark: true,
    bg: rgb(0x1f1f1f),
    panel: rgb(0x181818),
    line: rgb(0x2b2b2b),
    field: rgb(0x313131),
    hover: rgb(0x37393b),
    fg: rgb(0xcccccc),
    fg2: rgb(0x9d9d9d),
    time: rgb(0x4daafc),
    sel: rgb(0x04395e),
    sel_fg: rgb(0xffffff),
    accent: rgb(0x0078d4),
};

pub(super) const GRAPHITE: Scheme = Scheme {
    dark: true,
    bg: rgb(0x1e2023),
    panel: rgb(0x191b1e),
    line: rgb(0x2c2f34),
    field: rgb(0x2a2d32),
    hover: rgb(0x31353a),
    fg: rgb(0xd0d3d8),
    fg2: rgb(0x9aa0a8),
    time: rgb(0x7fb0c9),
    sel: rgb(0x2f3b44),
    sel_fg: rgb(0xeef3f6),
    accent: rgb(0x5f9ab8),
};

pub(super) const MONO: Scheme = Scheme {
    dark: true,
    bg: rgb(0x1e1e1e),
    panel: rgb(0x191919),
    line: rgb(0x2b2b2b),
    field: rgb(0x2b2b2b),
    hover: rgb(0x333333),
    fg: rgb(0xcccccc),
    fg2: rgb(0x8f8f8f),
    time: rgb(0xb5b5b5),
    sel: rgb(0x37373d),
    sel_fg: rgb(0xffffff),
    accent: rgb(0xd7ba7d),
};

pub(super) const LIGHT: Scheme = Scheme {
    dark: false,
    bg: rgb(0xffffff),
    panel: rgb(0xf8f8f8),
    line: rgb(0xe0e0e0),
    field: rgb(0xffffff),
    hover: rgb(0xe8e8e8),
    fg: rgb(0x1f1f1f),
    fg2: rgb(0x5c5c5c),
    time: rgb(0x005fb8),
    sel: rgb(0xdfe7f3),
    sel_fg: rgb(0x1f1f1f),
    accent: rgb(0x005fb8),
};

const SCHEMES: [Scheme; 4] = [DARK_MODERN, GRAPHITE, MONO, LIGHT];

/// The schemes for egui's dark and light style under a theme setting.
pub(super) fn schemes(theme: Theme) -> (Scheme, Scheme) {
    let dark = match theme {
        Theme::Graphite => GRAPHITE,
        Theme::Mono => MONO,
        Theme::System | Theme::Dark | Theme::Light => DARK_MODERN,
    };
    (dark, LIGHT)
}

/// Colours beyond egui's own, for drawing by hand.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Palette {
    /// Main labels such as channel names.
    pub primary: Color32,
    /// Programme titles, descriptions, "next".
    pub secondary: Color32,
    /// Times, time spans, the focus outline.
    pub time: Color32,
    /// The stripe of the channel on screen.
    pub accent: Color32,
}

/// The palette of the scheme these visuals were built from (each scheme's
/// panel colour is unique; unknown visuals get the default scheme).
pub(super) fn palette(visuals: &egui::Visuals) -> Palette {
    let s = SCHEMES
        .iter()
        .find(|s| s.dark == visuals.dark_mode && s.panel == visuals.panel_fill)
        .copied()
        .unwrap_or(if visuals.dark_mode {
            DARK_MODERN
        } else {
            LIGHT
        });
    Palette {
        primary: s.fg,
        secondary: s.fg2,
        time: s.time,
        accent: s.accent,
    }
}

/// egui visuals for a scheme: flat, thin borders, small radii.
pub(super) fn visuals(s: Scheme) -> egui::Visuals {
    let mut v = if s.dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    let radius = CornerRadius::same(4);
    let border = Stroke::new(1.0, if s.dark { s.line } else { rgb(0xcecece) });
    v.panel_fill = s.panel;
    v.window_fill = s.bg;
    v.window_stroke = Stroke::new(1.0, s.line);
    v.window_corner_radius = CornerRadius::same(6);
    v.menu_corner_radius = CornerRadius::same(6);
    v.faint_bg_color = s.bg;
    v.extreme_bg_color = s.field;
    v.text_edit_bg_color = Some(s.field);
    v.code_bg_color = s.field;
    v.weak_text_color = Some(s.fg2);
    v.hyperlink_color = s.time;
    // Softer than egui's pure red and orange.
    v.error_fg_color = if s.dark { rgb(0xf48771) } else { rgb(0xc72e2e) };
    v.warn_fg_color = if s.dark { rgb(0xcca700) } else { rgb(0x9a6700) };
    v.selection.bg_fill = s.sel;
    v.selection.stroke = Stroke::new(1.0, s.sel_fg);

    let w = &mut v.widgets;
    w.noninteractive.bg_fill = s.bg;
    w.noninteractive.weak_bg_fill = s.bg;
    w.noninteractive.bg_stroke = Stroke::new(1.0, s.line);
    w.noninteractive.fg_stroke = Stroke::new(1.0, s.fg);
    w.inactive.bg_fill = s.field;
    w.inactive.weak_bg_fill = s.field;
    w.inactive.bg_stroke = border;
    w.inactive.fg_stroke = Stroke::new(1.0, s.fg);
    for state in [&mut w.hovered, &mut w.open] {
        state.bg_fill = s.hover;
        state.weak_bg_fill = s.hover;
        state.bg_stroke = border;
        state.fg_stroke = Stroke::new(1.5, s.fg);
        state.expansion = 0.0;
    }
    w.active.bg_fill = s.sel;
    w.active.weak_bg_fill = s.sel;
    w.active.bg_stroke = Stroke::new(1.0, s.accent);
    w.active.fg_stroke = Stroke::new(1.5, s.sel_fg);
    w.active.expansion = 0.0;
    for state in [
        &mut w.noninteractive,
        &mut w.inactive,
        &mut w.hovered,
        &mut w.active,
        &mut w.open,
    ] {
        state.corner_radius = radius;
    }
    v
}

/// Puts the schemes for `theme` into egui's dark and light styles.
pub(super) fn install(ctx: &egui::Context, theme: Theme) {
    let (dark, light) = schemes(theme);
    ctx.style_mut_of(egui::Theme::Dark, |style| style.visuals = visuals(dark));
    ctx.style_mut_of(egui::Theme::Light, |style| style.visuals = visuals(light));
}

/// The dark visuals as installed (for the bar over the video).
pub(super) fn dark_visuals(ctx: &egui::Context) -> egui::Visuals {
    ctx.style_of(egui::Theme::Dark).visuals.clone()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// WCAG-style relative luminance of an opaque colour.
    fn luminance(c: Color32) -> f32 {
        let lin = |v: u8| {
            let v = f32::from(v) / 255.0;
            if v <= 0.04045 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * lin(c.r()) + 0.7152 * lin(c.g()) + 0.0722 * lin(c.b())
    }

    fn contrast(a: Color32, b: Color32) -> f32 {
        let (hi, lo) = {
            let (x, y) = (luminance(a), luminance(b));
            (x.max(y), x.min(y))
        };
        (hi + 0.05) / (lo + 0.05)
    }

    #[test]
    fn text_is_readable_in_every_scheme() {
        // 4.5:1 is the usual minimum for body text.
        for s in SCHEMES {
            for (fg, bg) in [
                (s.fg, s.panel),
                (s.fg2, s.panel),
                (s.time, s.panel),
                (s.fg, s.bg),
                (s.fg2, s.bg),
                (s.fg, s.field),
                (s.sel_fg, s.sel),
                (s.fg, s.hover),
            ] {
                let ratio = contrast(fg, bg);
                assert!(ratio >= 4.5, "{fg:?} on {bg:?}: {ratio:.1}");
            }
        }
    }

    #[test]
    fn palette_finds_the_scheme_of_its_visuals() {
        for s in SCHEMES {
            let p = palette(&visuals(s));
            assert_eq!((p.primary, p.time, p.accent), (s.fg, s.time, s.accent));
        }
    }

    #[test]
    fn themes_pick_their_dark_scheme() {
        assert_eq!(schemes(Theme::System), (DARK_MODERN, LIGHT));
        assert_eq!(schemes(Theme::Light).0, DARK_MODERN);
        assert_eq!(schemes(Theme::Graphite).0, GRAPHITE);
        assert_eq!(schemes(Theme::Mono).0, MONO);
    }

    #[test]
    fn install_sets_both_styles() {
        let ctx = egui::Context::default();
        install(&ctx, Theme::Mono);
        assert_eq!(dark_visuals(&ctx).panel_fill, MONO.panel);
        assert_eq!(
            ctx.style_of(egui::Theme::Light).visuals.panel_fill,
            LIGHT.panel
        );
    }
}
