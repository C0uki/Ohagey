//! Draws the candidates, with Direct2D and DirectWrite (decisions 0011, 0012).
//!
//! In whole pixels everywhere. The window finds the row that was clicked with
//! the same numbers, and a fraction dropped in one place and not in the other
//! adds up until a click near the bottom chooses the row above.

use ohagey_core::candidates::{Candidates, PAGE};
use ohagey_core::theme::{Colour, Theme};
use windows::Win32::Graphics::Direct2D::Common::{D2D_RECT_F, D2D1_COLOR_F};
use windows::Win32::Graphics::Direct2D::{
    D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_DRAW_TEXT_OPTIONS_CLIP, D2D1_FACTORY_TYPE_SINGLE_THREADED,
    D2D1_ROUNDED_RECT, D2D1CreateFactory, ID2D1Factory1, ID2D1RenderTarget, ID2D1SolidColorBrush,
};
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL,
    DWRITE_FONT_WEIGHT_NORMAL, DWRITE_MEASURING_MODE_NATURAL, DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
    DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TEXT_METRICS, DWRITE_TRIMMING,
    DWRITE_TRIMMING_GRANULARITY_CHARACTER, DWRITE_WORD_WRAPPING_NO_WRAP, DWriteCreateFactory, IDWriteFactory,
    IDWriteTextFormat,
};
use windows::core::{Result, w};

// In 1/96 inch.
const FONT: f32 = 16.0;
const DIGIT_FONT: f32 = 12.0;
/// Between the edge and the rows. Windows rounds the window at 8, so a
/// selection 4 further in and rounded at 4 follows the same curve.
const PADDING: f32 = 4.0;
const SELECTION_RADIUS: f32 = 4.0;
const ROW_PADDING: f32 = 5.0;
const DIGIT_COLUMN: f32 = 28.0;
const TEXT_RIGHT: f32 = 12.0;
/// One kanji should not make a sliver of a window, and forty are enough.
const NARROWEST: f32 = 64.0;
const WIDEST: f32 = 640.0;
/// On the right, when there is more than a page.
const GUTTER: f32 = 11.0;
const THUMB: f32 = 3.0;
const THUMB_SHORTEST: f32 = 24.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Size {
    pub width: i32,
    pub height: i32,
}

pub struct Painter {
    pub direct2d: ID2D1Factory1,
    text: IDWriteFactory,
}

/// Everything that depends on how fine the screen is.
pub struct Layout {
    pub dpi: u32,
    pub row_height: i32,
    factory: IDWriteFactory,
    text: IDWriteTextFormat,
    digit: IDWriteTextFormat,
}

// SAFETY, for every `unsafe` below: live objects, and pointers to values that
// outlive the call.
impl Painter {
    pub fn new() -> Result<Self> {
        unsafe {
            Ok(Self {
                direct2d: D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?,
                text: DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?,
            })
        }
    }

    pub fn layout(&self, dpi: u32) -> Result<Layout> {
        // The font is sized in pixels as well, and every target is told that
        // it has 96 to the inch. Scaled by Direct2D the rows would start
        // between pixels at 125%.
        let format = |size: f32| unsafe {
            let format = self.text.CreateTextFormat(
                w!("Yu Gothic UI"),
                None,
                DWRITE_FONT_WEIGHT_NORMAL,
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                size * dpi as f32 / 96.0,
                w!("ja-jp"),
            )?;
            format.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
            format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            Result::Ok(format)
        };
        let (text, digit) = (format(FONT)?, format(DIGIT_FONT)?);
        unsafe {
            text.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING)?;
            digit.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?;
            // Cut off in the middle, it looks like another candidate.
            let trimming =
                DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, ..Default::default() };
            text.SetTrimming(&trimming, &self.text.CreateEllipsisTrimmingSign(&text)?)?;
        }
        let mut layout = Layout { dpi, row_height: 0, factory: self.text.clone(), text, digit };
        // From the font, which may not be the one that was asked for.
        layout.row_height = layout.measure("あ")?.height + 2 * layout.pixels(ROW_PADDING);
        Ok(layout)
    }
}

impl Layout {
    fn pixels(&self, length: f32) -> i32 {
        (length * self.dpi as f32 / 96.0 + 0.5) as i32
    }

    fn measure(&self, text: &str) -> Result<Size> {
        let text: Vec<u16> = text.encode_utf16().collect();
        let mut metrics = DWRITE_TEXT_METRICS::default();
        unsafe {
            self.factory.CreateTextLayout(&text, &self.text, 4096.0, 4096.0)?.GetMetrics(&mut metrics)?;
        }
        // Up: half a pixel short, and the last character is an ellipsis.
        let width = metrics.widthIncludingTrailingWhitespace.ceil() as i32;
        Ok(Size { width, height: metrics.height.ceil() as i32 })
    }

    pub fn rows_top(&self) -> i32 {
        self.pixels(PADDING)
    }

    /// For the whole list, so that nothing jumps on the way through it.
    pub fn window(&self, words: &[String]) -> Size {
        let widest = self.pixels(WIDEST);
        let mut width = self.pixels(NARROWEST);
        for word in words {
            width = width.max(self.measure(word).map_or(0, |size| size.width));
            if width >= widest {
                width = widest;
                break;
            }
        }
        let right = if words.len() > PAGE { GUTTER } else { PADDING };
        let rows = words.len().min(PAGE) as i32;
        Size {
            width: self.pixels(PADDING)
                + self.pixels(DIGIT_COLUMN)
                + width
                + self.pixels(TEXT_RIGHT)
                + self.pixels(right),
            height: self.rows_top() * 2 + self.row_height * rows,
        }
    }

    /// The row on the page at this height.
    pub fn row_at(&self, y: i32) -> Option<usize> {
        let below = y - self.rows_top();
        (below >= 0).then_some((below / self.row_height) as usize)
    }

    /// `border` is for a window that nothing else frames.
    pub fn draw(
        &self,
        target: &ID2D1RenderTarget,
        size: Size,
        candidates: &Candidates,
        theme: &Theme,
        border: bool,
    ) -> Result<()> {
        let brush = unsafe {
            target.SetDpi(96.0, 96.0);
            target.SetAntialiasMode(D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            target.Clear(Some(&colour(theme.background)));
            target.CreateSolidColorBrush(&colour(theme.text), None)?
        };

        let (first, page) = candidates.page();
        let is_long = candidates.words().len() > PAGE;
        let right = size.width - self.pixels(if is_long { GUTTER } else { PADDING });
        for (row, word) in page.iter().enumerate() {
            let top = self.rows_top() + self.row_height * row as i32;
            let area = rectangle(self.pixels(PADDING), top, right, top + self.row_height);
            self.draw_row(target, &brush, area, row, word, first + row == candidates.selected(), theme);
        }
        if is_long {
            self.draw_thumb(target, &brush, size, first, candidates.words().len(), theme);
        }
        if border {
            // Half a pixel in, or the line is spread over two.
            let edge = D2D_RECT_F {
                left: 0.5,
                top: 0.5,
                right: size.width as f32 - 0.5,
                bottom: size.height as f32 - 0.5,
            };
            unsafe {
                brush.SetColor(&colour(theme.border));
                target.DrawRectangle(&edge, &brush, 1.0, None);
            }
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_row(
        &self,
        target: &ID2D1RenderTarget,
        brush: &ID2D1SolidColorBrush,
        area: D2D_RECT_F,
        row: usize,
        word: &str,
        selected: bool,
        theme: &Theme,
    ) {
        if selected {
            let gap = self.pixels(1.0) as f32;
            let inset = D2D_RECT_F { top: area.top + gap, bottom: area.bottom - gap, ..area };
            fill_rounded(target, brush, inset, self.pixels(SELECTION_RADIUS) as f32, theme.selection);
        }
        let left = area.left + self.pixels(DIGIT_COLUMN) as f32;
        let right = area.right - self.pixels(TEXT_RIGHT) as f32;
        // On a screen narrower than the smallest window. Drawing it the wrong
        // way round would lose everything else as well.
        if right <= left {
            return;
        }
        let write = |text: &str, format: &IDWriteTextFormat, area: D2D_RECT_F, ink: Colour| {
            let text: Vec<u16> = text.encode_utf16().collect();
            unsafe {
                brush.SetColor(&colour(ink));
                target.DrawText(
                    &text,
                    format,
                    &area,
                    brush,
                    D2D1_DRAW_TEXT_OPTIONS_CLIP,
                    DWRITE_MEASURING_MODE_NATURAL,
                );
            }
        };
        let ink = |usual| if selected { theme.selected_text } else { usual };
        // The digit that chooses it: 1 to 9, then 0.
        let digit = ((row + 1) % 10).to_string();
        write(&digit, &self.digit, D2D_RECT_F { right: left, ..area }, ink(theme.quiet));
        write(word, &self.text, D2D_RECT_F { left, right, ..area }, ink(theme.text));
    }

    fn draw_thumb(
        &self,
        target: &ID2D1RenderTarget,
        brush: &ID2D1SolidColorBrush,
        size: Size,
        first: usize,
        total: usize,
        theme: &Theme,
    ) {
        let start = (self.rows_top() * 2) as f32;
        let track = size.height as f32 - start * 2.0;
        let length = (track * PAGE as f32 / total as f32).max(self.pixels(THUMB_SHORTEST) as f32);
        if length >= track {
            return;
        }
        // Against the last page, so that it ends at the bottom there however
        // much it was lengthened.
        let last = (total - 1) / PAGE * PAGE;
        let top = start + (track - length) * first as f32 / last as f32;
        let (gutter, width) = (self.pixels(GUTTER), self.pixels(THUMB));
        let left = (size.width - gutter + (gutter - width) / 2) as f32;
        let area = D2D_RECT_F { left, top, right: left + width as f32, bottom: top + length };
        fill_rounded(target, brush, area, width as f32 / 2.0, theme.quiet);
    }
}

fn fill_rounded(
    target: &ID2D1RenderTarget,
    brush: &ID2D1SolidColorBrush,
    rect: D2D_RECT_F,
    radius: f32,
    fill: Colour,
) {
    unsafe {
        brush.SetColor(&colour(fill));
        target.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect, radiusX: radius, radiusY: radius }, brush);
    }
}

fn rectangle(left: i32, top: i32, right: i32, bottom: i32) -> D2D_RECT_F {
    D2D_RECT_F { left: left as f32, top: top as f32, right: right as f32, bottom: bottom as f32 }
}

pub fn colour(colour: Colour) -> D2D1_COLOR_F {
    D2D1_COLOR_F { r: colour.red, g: colour.green, b: colour.blue, a: colour.alpha }
}

#[cfg(test)]
mod tests;
