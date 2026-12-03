//! Interface fonts: Inter for text, Phosphor (regular) for icons.
//!
//! Icons are characters in Phosphor's private-use range, so they mix with
//! text in any label: `format!("{STAR} Favorites")`.

use eframe::egui;

const INTER: &[u8] = include_bytes!("../assets/fonts/Inter-Regular.ttf");
const PHOSPHOR: &[u8] = include_bytes!("../assets/fonts/Phosphor.ttf");

pub const ARROW_UP: &str = "\u{E08E}";
pub const ARROWS_CLOCKWISE: &str = "\u{E094}";
pub const ARROWS_LEFT_RIGHT: &str = "\u{E0A0}";
pub const ARROW_COUNTER_CLOCKWISE: &str = "\u{E038}";
pub const CALENDAR: &str = "\u{E10A}";
pub const CLOCK_BACK: &str = "\u{E1A0}";
pub const CORNERS_OUT: &str = "\u{E1D0}";
pub const FAST_FORWARD: &str = "\u{E6A6}";
pub const FILE: &str = "\u{E230}";
pub const FOLDER: &str = "\u{E24A}";
pub const GEAR: &str = "\u{E272}";
pub const LIST: &str = "\u{E2F0}";
pub const LOCK: &str = "\u{E2FA}";
pub const LOCK_OPEN: &str = "\u{E306}";
pub const PAUSE: &str = "\u{E39E}";
pub const PLAY: &str = "\u{E3D0}";
pub const PLUS: &str = "\u{E3D4}";
pub const POWER: &str = "\u{E3DA}";
pub const PUSH_PIN: &str = "\u{E3E2}";
pub const REWIND: &str = "\u{E6A8}";
pub const SKIP_BACK: &str = "\u{E5A4}";
pub const SKIP_FORWARD: &str = "\u{E5A6}";
pub const SPEAKER_HIGH: &str = "\u{E44A}";
pub const SPEAKER_SLASH: &str = "\u{E45A}";
pub const STAR: &str = "\u{E46A}";
pub const STOP: &str = "\u{E46C}";
pub const SUBTITLES: &str = "\u{E1A8}";
pub const TRASH: &str = "\u{E4A6}";
pub const X: &str = "\u{E4F6}";

/// Adds Inter in front of egui's fonts and Phosphor right behind it. Not
/// first: Phosphor maps a-z to blank glyphs (for its ligatures). Inter's own
/// private-use glyphs are stripped (assets/fonts/README.md), so they do not
/// hide the icons.
pub fn install_fonts(ctx: &egui::Context) {
    for (name, data) in [("phosphor", PHOSPHOR), ("inter", INTER)] {
        ctx.add_font(egui::epaint::text::FontInsert::new(
            name,
            egui::FontData::from_static(data),
            vec![egui::epaint::text::InsertFontFamily {
                family: egui::FontFamily::Proportional,
                priority: egui::epaint::text::FontPriority::Highest,
            }],
        ));
    }
}

/// A button showing only an icon: no frame until hovered.
pub fn button(icon: &str) -> egui::Button<'_> {
    egui::Button::new(egui::RichText::new(icon).size(17.0)).frame_when_inactive(false)
}

/// An icon button that stays highlighted while `on`. egui draws no frame
/// for a selected button whose frame is hidden while inactive, so it is
/// kept for `on`.
pub fn toggle(on: bool, icon: &str) -> egui::Button<'_> {
    button(icon).selected(on).frame_when_inactive(on)
}

/// A toggle whose icon is drawn in `color` while `on`, for states that must
/// stand out (sound off).
pub fn toggle_colored(on: bool, icon: &str, color: egui::Color32) -> egui::Button<'_> {
    let mut text = egui::RichText::new(icon).size(17.0);
    if on {
        text = text.color(color);
    }
    egui::Button::new(text).frame_when_inactive(on).selected(on)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The button draws a visible background (not hovered).
    fn has_background(button: egui::Button<'_>) -> bool {
        let ctx = ctx();
        // run_ui may call the closure more than once: take it out once.
        let mut button = Some(button);
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            if let Some(b) = button.take() {
                ui.add(b);
            }
        });
        out.textures_delta.clear();
        out.shapes
            .iter()
            .any(|c| matches!(&c.shape, egui::Shape::Rect(r) if r.fill.a() > 0))
    }

    #[test]
    fn toggles_that_are_on_show_a_background() {
        assert!(has_background(toggle(true, STAR)));
        assert!(!has_background(toggle(false, STAR)));
        let warn = egui::Color32::YELLOW;
        assert!(has_background(toggle_colored(true, SPEAKER_SLASH, warn)));
        assert!(!has_background(toggle_colored(false, SPEAKER_HIGH, warn)));
    }

    fn ctx() -> egui::Context {
        let ctx = egui::Context::default();
        install_fonts(&ctx);
        ctx.run_ui(egui::RawInput::default(), |_| {})
            .textures_delta
            .clear();
        ctx
    }

    #[test]
    fn icons_and_text_have_glyphs() {
        let ctx = ctx();
        let font = egui::FontId::proportional(14.0);
        for icon in [
            ARROW_UP,
            ARROWS_CLOCKWISE,
            ARROWS_LEFT_RIGHT,
            ARROW_COUNTER_CLOCKWISE,
            CALENDAR,
            CLOCK_BACK,
            CORNERS_OUT,
            FAST_FORWARD,
            FILE,
            FOLDER,
            GEAR,
            LIST,
            LOCK,
            LOCK_OPEN,
            PAUSE,
            PLAY,
            PLUS,
            POWER,
            PUSH_PIN,
            REWIND,
            SKIP_BACK,
            SKIP_FORWARD,
            SPEAKER_HIGH,
            SPEAKER_SLASH,
            STAR,
            STOP,
            SUBTITLES,
            TRASH,
            X,
        ] {
            assert!(ctx.fonts_mut(|f| f.has_glyphs(&font, icon)), "{icon:?}");
        }
        assert!(ctx.fonts_mut(|f| f.has_glyphs(&font, "Канал 1 · ★ – ⌫")));
    }

    #[test]
    fn icons_come_from_phosphor() {
        // Phosphor's icons are one em wide; anything else is another font.
        let ctx = ctx();
        for icon in [GEAR, CALENDAR, ARROWS_CLOCKWISE, ARROWS_LEFT_RIGHT, STAR, X] {
            let width = ctx.fonts_mut(|f| {
                f.layout_no_wrap(
                    icon.into(),
                    egui::FontId::proportional(20.0),
                    egui::Color32::WHITE,
                )
                .size()
                .x
            });
            assert!((width - 20.0).abs() < 1.0, "{icon:?}: {width}");
        }
    }

    #[test]
    fn lowercase_text_is_not_blank() {
        // Phosphor's blank a-z must not win over Inter.
        let ctx = ctx();
        let width = |text: &str| {
            ctx.fonts_mut(|f| {
                f.layout_no_wrap(
                    text.into(),
                    egui::FontId::proportional(14.0),
                    egui::Color32::WHITE,
                )
                .size()
                .x
            })
        };
        assert!(width("gear") > width("    ") * 0.5);
        assert!(width("gear") > 10.0);
    }
}
