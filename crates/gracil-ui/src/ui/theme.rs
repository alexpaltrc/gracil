//! Gracil's colors and letters: Windows 11's own (ADR 0031), light or dark, with the person's
//! accent, or a contrast theme's colors alone while one is on.

use std::time::Duration;

use gpui::{
    App, FontFeatureTag, FontFeatures, FontWeight, Global, Hsla, Instant, ReadGlobal, Rgba, Styled,
    TextRenderingMode, Window, WindowAppearance, WindowBackgroundAppearance, px, rems,
};

/// How long a change of colors takes to settle in.
const SHIFT: Duration = Duration::from_millis(250);

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Palette {
    pub dark: bool,
    /// A contrast theme is on: nothing may depend on a faint shade.
    pub contrast: bool,
    /// What lies behind everything, where Mica doesn't.
    pub ground: Rgba,
    /// Words.
    pub ink: Rgba,
    /// Words that say less.
    pub soft: Rgba,
    /// What is still to be done, around the picture.
    pub track: Rgba,
    /// Edges that have to be seen.
    pub edge: Rgba,
    /// The main button and what has been done.
    pub accent: Rgba,
    pub on_accent: Rgba,
    /// Under a control the pointer is on, and the words on it then.
    pub touch: Rgba,
    pub on_touch: Rgba,
    /// A surface above the rest: hints, and a picture that couldn't be had.
    pub raised: Rgba,
    pub good: Rgba,
    pub warn: Rgba,
}

impl Palette {
    pub fn new(dark: bool, accent: Option<gracil_windows::Accent>) -> Self {
        let accent = accent.unwrap_or(gracil_windows::Accent {
            on_light: [0x00, 0x5F, 0xB8],
            on_dark: [0x60, 0xCD, 0xFF],
        });
        let accent = solid(if dark {
            accent.on_dark
        } else {
            accent.on_light
        });
        let gray = |level: u8| solid([level; 3]);
        let shade = |light: f32, dark_share: f32| {
            let (level, alpha) = if dark {
                (1.0, dark_share)
            } else {
                (0.0, light)
            };
            Rgba {
                r: level,
                g: level,
                b: level,
                a: alpha,
            }
        };
        Self {
            dark,
            contrast: false,
            ground: gray(if dark { 0x20 } else { 0xF3 }),
            ink: gray(if dark { 0xFF } else { 0x1A }),
            soft: gray(if dark { 0xCC } else { 0x5C }),
            track: shade(0.14, 0.18),
            edge: gray(if dark { 0x9A } else { 0x86 }),
            accent,
            on_accent: readable_on(accent),
            touch: shade(0.055, 0.08),
            on_touch: gray(if dark { 0xFF } else { 0x1A }),
            raised: gray(if dark { 0x2C } else { 0xFB }),
            good: solid(if dark {
                [0x6C, 0xCB, 0x5F]
            } else {
                [0x0F, 0x7B, 0x0F]
            }),
            warn: solid(if dark {
                [0xFC, 0xE1, 0x00]
            } else {
                [0x9D, 0x5D, 0x00]
            }),
        }
    }

    /// A contrast theme's colors, and no others.
    pub fn contrasting(theme: gracil_windows::Contrast) -> Self {
        let (ground, ink) = (solid(theme.background), solid(theme.text));
        Self {
            dark: luminance(ground) < 0.179,
            contrast: true,
            ground,
            ink,
            soft: ink,
            track: solid(theme.disabled),
            edge: ink,
            accent: solid(theme.highlight),
            on_accent: solid(theme.highlight_text),
            touch: solid(theme.highlight),
            on_touch: solid(theme.highlight_text),
            raised: ground,
            good: ink,
            warn: ink,
        }
    }

    /// What Windows asks for now. `GRACIL_THEME=light`, `dark` or `contrast` overrides it, to see
    /// the others during development.
    fn of_windows() -> Self {
        let chosen = std::env::var("GRACIL_THEME").ok();
        if chosen.as_deref() == Some("contrast") {
            return Self::contrasting(gracil_windows::Contrast {
                background: [0x20, 0x20, 0x20],
                text: [0xFF, 0xFF, 0xFF],
                highlight: [0x8E, 0xE3, 0xF0],
                highlight_text: [0x26, 0x3B, 0x50],
                disabled: [0xA6, 0xA6, 0xA6],
            });
        }
        if let Some(theme) = gracil_windows::contrast() {
            return Self::contrasting(theme);
        }
        let dark = match chosen.as_deref() {
            Some("light") => false,
            Some("dark") => true,
            _ => gracil_windows::light_apps() == Some(false),
        };
        Self::new(dark, gracil_windows::accent())
    }

    fn mix(self, to: Self, share: f32) -> Self {
        let mix = |a: Rgba, b: Rgba| mix(a, b, share);
        Self {
            ground: mix(self.ground, to.ground),
            ink: mix(self.ink, to.ink),
            soft: mix(self.soft, to.soft),
            track: mix(self.track, to.track),
            edge: mix(self.edge, to.edge),
            accent: mix(self.accent, to.accent),
            on_accent: mix(self.on_accent, to.on_accent),
            touch: mix(self.touch, to.touch),
            on_touch: mix(self.on_touch, to.on_touch),
            raised: mix(self.raised, to.raised),
            good: mix(self.good, to.good),
            warn: mix(self.warn, to.warn),
            ..to
        }
    }
}

pub struct Theme {
    palette: Palette,
    /// The colors shown before the last change, and when it came.
    before: Option<(Palette, Instant)>,
    /// Windows lays its own material behind the main window.
    mica: bool,
}

impl Global for Theme {}

impl Theme {
    pub fn new(palette: Palette, mica: bool) -> Self {
        Self {
            palette,
            before: None,
            mica,
        }
    }

    fn at(&self, now: Instant) -> (Palette, bool) {
        match self.before {
            Some((before, since)) => {
                let share =
                    now.saturating_duration_since(since).as_secs_f32() / SHIFT.as_secs_f32();
                if share >= 1.0 {
                    return (self.palette, false);
                }
                // Slow at both ends.
                let share = share * share * (3.0 - 2.0 * share);
                (before.mix(self.palette, share), true)
            }
            None => (self.palette, false),
        }
    }
}

pub fn start(cx: &mut App) {
    cx.set_global(Theme::new(
        Palette::of_windows(),
        gracil_windows::has_mica(),
    ));
    // The same letters in both windows: over Mica, Windows can only smooth them in greys.
    cx.set_text_rendering_mode(TextRenderingMode::Grayscale);
    settle(cx);
}

/// Picks up what changed in Windows about how apps look and move. New colors fade in; a contrast
/// theme comes and goes at once, as it does everywhere in Windows.
pub fn follow_windows(cx: &mut App) {
    let now = cx.background_executor().now();
    let palette = Palette::of_windows();
    let theme = cx.global_mut::<Theme>();
    if palette != theme.palette {
        let (shown, _) = theme.at(now);
        theme.before = (!palette.contrast && !shown.contrast).then_some((shown, now));
        theme.palette = palette;
    }
    settle(cx);
    cx.refresh_windows();
}

fn settle(cx: &mut App) {
    let dark = Theme::global(cx).palette.dark;
    cx.set_reduce_motion(!gracil_windows::animations());
    cx.set_window_appearance(Some(if dark {
        WindowAppearance::Dark
    } else {
        WindowAppearance::Light
    }));
    // Windows answers at once by telling the windows, so it is asked outside of any update.
    cx.spawn(async move |_| gracil_windows::set_icon_theme(!dark))
        .detach();
}

/// The colors to draw with now, for a window being drawn, which also follows the size of text
/// chosen in Windows.
pub fn palette(window: &mut Window, cx: &App) -> Palette {
    window.set_rem_size(px(16.0 * text_scale(cx)));
    let (palette, shifting) = Theme::global(cx).at(cx.background_executor().now());
    if shifting && !cx.reduce_motion() {
        window.request_animation_frame();
        return palette;
    }
    Theme::global(cx).palette
}

/// How much larger than usual text is, as chosen in Windows under Accessibility.
/// `GRACIL_TEXT_SCALE` overrides it during development.
pub fn text_scale(cx: &App) -> f32 {
    std::env::var("GRACIL_TEXT_SCALE")
        .ok()
        .and_then(|scale| scale.parse().ok())
        .unwrap_or_else(|| cx.text_scale_factor())
        .clamp(1.0, 2.25)
}

/// The same for icons, which are easy to make out sooner than words are.
pub fn icon_scale(cx: &App) -> f32 {
    text_scale(cx).min(1.5)
}

/// What Windows lays behind the main window.
pub fn backdrop(cx: &App) -> WindowBackgroundAppearance {
    if Theme::global(cx).mica {
        WindowBackgroundAppearance::MicaBackdrop
    } else {
        WindowBackgroundAppearance::Opaque
    }
}

/// Whether the main window has to paint its own background.
pub fn paints_ground(cx: &App) -> bool {
    let theme = Theme::global(cx);
    !theme.mica || theme.palette.contrast
}

fn solid([r, g, b]: [u8; 3]) -> Rgba {
    Rgba {
        r: f32::from(r) / 255.0,
        g: f32::from(g) / 255.0,
        b: f32::from(b) / 255.0,
        a: 1.0,
    }
}

pub fn mix(from: Rgba, to: Rgba, share: f32) -> Rgba {
    let part = |a: f32, b: f32| a + (b - a) * share;
    Rgba {
        r: part(from.r, to.r),
        g: part(from.g, to.g),
        b: part(from.b, to.b),
        a: part(from.a, to.a),
    }
}

/// `color`, let through by `share`.
pub fn faded(color: Rgba, share: f32) -> Hsla {
    Hsla::from(color).opacity(share.clamp(0.0, 1.0))
}

/// White or black, whichever reads better on `color`.
fn readable_on(color: Rgba) -> Rgba {
    // White, as in Windows, as long as it reads well: a contrast of 4.5, that is
    // (1 + 0.05) / (luminance + 0.05) as WCAG 2 measures it.
    solid(if luminance(color) > 1.05 / 4.5 - 0.05 {
        [0; 3]
    } else {
        [0xFF; 3]
    })
}

/// How light a color looks, from 0 (black) to 1 (white), as WCAG 2 measures it.
fn luminance(color: Rgba) -> f32 {
    let linear = |c: f32| {
        if c <= 0.040_45 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * linear(color.r) + 0.7152 * linear(color.g) + 0.0722 * linear(color.b)
}

/// Windows 11's sizes of text, each with the cut of Segoe UI Variable drawn for it. They follow
/// the size of text chosen in Windows.
pub trait Letters: Styled + Sized {
    /// 12 on a line of 16.
    fn caption(self) -> Self {
        self.font_family("Segoe UI Variable Small")
            .text_size(rems(0.75))
            .line_height(rems(1.0))
    }

    /// 14 on a line of 20.
    fn body(self) -> Self {
        self.font_family("Segoe UI Variable Text")
            .text_size(rems(0.875))
            .line_height(rems(1.25))
    }

    /// 20 on a line of 28, with room around it to be as tall as [`Self::figure`] so one can take the other's place.
    fn headline(self) -> Self {
        self.font_family("Segoe UI Variable Display")
            .font_weight(FontWeight::SEMIBOLD)
            .text_size(rems(1.25))
            .line_height(rems(1.75))
            .py(rems(0.25))
    }

    /// 28 on a line of 36, for the one number that matters.
    fn figure(self) -> Self {
        self.font_family("Segoe UI Variable Display")
            .font_weight(FontWeight::SEMIBOLD)
            .text_size(rems(1.75))
            .line_height(rems(2.25))
    }

    /// Every digit as wide as the others, so a number that changes doesn't shake.
    fn steady(self) -> Self {
        self.font_features(FontFeatures::new([(
            FontFeatureTag::expect_valid(*b"tnum"),
            1,
        )]))
    }
}

impl<T: Styled> Letters for T {}

#[cfg(test)]
mod tests {
    use super::*;

    fn contrast(a: Rgba, b: Rgba) -> f32 {
        let (a, b) = (luminance(a), luminance(b));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    #[test]
    fn every_word_is_easy_to_read() {
        for dark in [false, true] {
            let palette = Palette::new(dark, None);
            for words in [palette.ink, palette.soft, palette.good, palette.warn] {
                assert!(contrast(words, palette.ground) >= 4.5);
            }
            assert!(contrast(palette.edge, palette.ground) >= 3.0);
            assert!(contrast(palette.accent, palette.on_accent) >= 4.5);
        }
    }

    #[test]
    fn words_on_a_pale_accent_are_black() {
        let pale = gracil_windows::Accent {
            on_light: [0xF7, 0xD0, 0x60],
            on_dark: [0xF7, 0xD0, 0x60],
        };
        assert_eq!(Palette::new(false, Some(pale)).on_accent, solid([0; 3]));
    }
}
