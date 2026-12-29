//! The colours of the candidate window (decision 0012).
//!
//! Users choose their accent and may choose any. The one thing that must hold
//! whatever they choose is that the selected candidate can be seen and read.

/// sRGB, each from 0 to 1.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Colour {
    pub red: f32,
    pub green: f32,
    pub blue: f32,
    pub alpha: f32,
}

impl Colour {
    pub const BLACK: Self = Self { red: 0.0, green: 0.0, blue: 0.0, alpha: 1.0 };
    pub const WHITE: Self = Self { red: 1.0, green: 1.0, blue: 1.0, alpha: 1.0 };

    pub fn rgb(red: u8, green: u8, blue: u8) -> Self {
        Self {
            red: f32::from(red) / 255.0,
            green: f32::from(green) / 255.0,
            blue: f32::from(blue) / 255.0,
            alpha: 1.0,
        }
    }

    pub fn grey(level: u8) -> Self {
        Self::rgb(level, level, level)
    }

    /// 0x00BBGGRR, which is how Windows writes them down. Read the other way
    /// round it is still a colour, only the wrong one.
    pub fn from_bgr(bgr: u32) -> Self {
        let [red, green, blue, _] = bgr.to_le_bytes();
        Self::rgb(red, green, blue)
    }

    pub fn with_alpha(self, alpha: f32) -> Self {
        Self { alpha, ..self }
    }

    fn towards(self, other: Self, amount: f32) -> Self {
        let mix = |from: f32, to: f32| from + (to - from) * amount;
        Self {
            red: mix(self.red, other.red),
            green: mix(self.green, other.green),
            blue: mix(self.blue, other.blue),
            alpha: self.alpha,
        }
    }

    /// How bright it looks, by the definition of WCAG.
    fn luminance(self) -> f32 {
        let linear = |channel: f32| {
            if channel <= 0.03928 { channel / 12.92 } else { ((channel + 0.055) / 1.055).powf(2.4) }
        };
        0.2126 * linear(self.red) + 0.7152 * linear(self.green) + 0.0722 * linear(self.blue)
    }
}

/// From 1, the same, to 21, black and white.
pub fn contrast(a: Colour, b: Colour) -> f32 {
    let (a, b) = (a.luminance(), b.luminance());
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// What WCAG asks for of text (AA), and of a part of a user interface.
pub const TEXT_CONTRAST: f32 = 4.5;
pub const SELECTION_CONTRAST: f32 = 3.0;

/// White wherever it can be read, and not only where it is better than black.
/// On Windows' own blue black wins by a hair and looks like nothing else there.
/// The slack is for #0078D7, which is at 4.499.
fn text_on(background: Colour) -> Colour {
    let white = contrast(background, Colour::WHITE);
    if white >= TEXT_CONTRAST - 0.01 || white >= contrast(background, Colour::BLACK) {
        Colour::WHITE
    } else {
        Colour::BLACK
    }
}

fn readable(text: Colour, background: Colour) -> Colour {
    if contrast(text, background) >= TEXT_CONTRAST { text } else { text_on(background) }
}

/// Moves the accent away from the window until it stands out. An accent of
/// #161616 on the dark theme could not be seen at all.
fn visible(mut accent: Colour, window: Colour, dark: bool) -> Colour {
    let away = if dark { Colour::WHITE } else { Colour::BLACK };
    for _ in 0..20 {
        if contrast(accent, window) >= SELECTION_CONTRAST {
            break;
        }
        accent = accent.towards(away, 0.06);
    }
    accent
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Theme {
    /// For the frame, which Windows draws.
    pub dark: bool,
    pub background: Colour,
    pub text: Colour,
    /// The digits and the scroll thumb: there, but not competing.
    pub quiet: Colour,
    pub selection: Colour,
    pub selected_text: Colour,
    pub border: Colour,
}

impl Theme {
    pub fn with_accent(accent: Colour, dark: bool) -> Self {
        let level = if dark { 0x2B } else { 0xF9 };
        let background = Colour::grey(level).with_alpha(0.96);
        let selection = visible(accent, background, dark);
        Self {
            dark,
            background,
            text: if dark { Colour::WHITE } else { Colour::grey(0x1A) },
            quiet: Colour::grey(if dark { 0x9A } else { 0x60 }),
            selection,
            selected_text: text_on(selection),
            border: Colour::BLACK.with_alpha(if dark { 0.40 } else { 0.12 }),
        }
    }

    /// For a contrast theme. The colours are the user's and are kept, except
    /// for a pair that cannot be read: each can be changed without the other.
    pub fn high_contrast(window: Colour, text: Colour, highlight: Colour, highlight_text: Colour) -> Self {
        let text = readable(text, window);
        let (selection, selected_text) = if contrast(highlight, window) >= SELECTION_CONTRAST {
            (highlight, readable(highlight_text, highlight))
        } else {
            (text, window)
        };
        Self {
            dark: text_on(window) == Colour::WHITE,
            background: window,
            text,
            // Nothing is quiet here. Grey on black is what they got away from.
            quiet: text,
            selection,
            selected_text,
            border: text,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn hex(rgb: u32) -> u32 {
        rgb.swap_bytes() >> 8
    }

    fn colour(rgb: u32) -> Colour {
        Colour::from_bgr(hex(rgb))
    }

    /// Everything that is drawn on something else can be seen on it.
    fn check(theme: &Theme, name: &str) {
        for (what, on, over, needed) in [
            ("text", theme.text, theme.background, TEXT_CONTRAST),
            ("digits", theme.quiet, theme.background, TEXT_CONTRAST),
            ("selection", theme.selection, theme.background, SELECTION_CONTRAST),
            ("selected text", theme.selected_text, theme.selection, TEXT_CONTRAST),
        ] {
            let ratio = contrast(on, over);
            assert!(ratio >= needed - 0.01, "{name}: {what} is at {ratio:.2}");
        }
    }

    #[test]
    fn the_ratio_is_the_one_of_wcag() {
        assert!((contrast(Colour::BLACK, Colour::WHITE) - 21.0).abs() < 0.01);
        assert!((contrast(Colour::grey(80), Colour::grey(80)) - 1.0).abs() < 0.01);
        assert_eq!(colour(0x0078D4), Colour::rgb(0x00, 0x78, 0xD4));
    }

    #[test]
    fn any_accent_can_be_seen_and_read() {
        for accent in [0x161616, 0xF2F2F2, 0x0078D4, 0x0078D7, 0xFFF4A3, 0x001B3D, 0xE3008C, 0x2B2B2B] {
            for dark in [false, true] {
                let theme = Theme::with_accent(colour(accent), dark);
                check(&theme, &format!("{accent:06X}, dark {dark}"));
                assert!(contrast(theme.quiet, theme.background) < contrast(theme.text, theme.background));
            }
        }
    }

    #[test]
    fn an_accent_that_works_is_left_alone() {
        assert_eq!(Theme::with_accent(colour(0x0078D4), false).selection, colour(0x0078D4));
    }

    #[test]
    fn white_on_windows_blue_and_black_on_yellow() {
        assert_eq!(text_on(colour(0x0078D4)), Colour::WHITE);
        assert_eq!(text_on(colour(0x0078D7)), Colour::WHITE);
        assert_eq!(text_on(colour(0xFFF4A3)), Colour::BLACK);
    }

    #[test]
    fn a_contrast_theme_keeps_the_colours_that_work() {
        for (name, colours) in [
            ("pale highlight", [0x000000, 0xFFFFFF, 0xD6B4FD, 0x2B2B2B]),
            ("cyan highlight", [0x202020, 0xFFFFFF, 0x8EE3F0, 0x263B50]),
            ("brown highlight", [0xFFFAEF, 0x3D3D3D, 0x903909, 0xFFF5E3]),
            ("classic", [0x000000, 0xFFFFFF, 0x1AEBFF, 0x000000]),
        ] {
            let [window, text, highlight, highlight_text] = colours.map(colour);
            let theme = Theme::high_contrast(window, text, highlight, highlight_text);
            check(&theme, name);
            assert_eq!(
                (theme.background, theme.text, theme.selection, theme.selected_text),
                (window, text, highlight, highlight_text),
                "{name}"
            );
        }
    }

    #[test]
    fn a_contrast_theme_repairs_the_ones_that_do_not() {
        for (name, colours) in [
            ("highlight as the window", [0x000000, 0xFFFF00, 0x000000, 0xFFFFFF]),
            ("highlight text as the highlight", [0xFFFFFF, 0x000000, 0x37006E, 0x37006E]),
            ("everything the same", [0x808080, 0x808080, 0x808080, 0x808080]),
        ] {
            let [window, text, highlight, highlight_text] = colours.map(colour);
            check(&Theme::high_contrast(window, text, highlight, highlight_text), name);
        }
    }
}
