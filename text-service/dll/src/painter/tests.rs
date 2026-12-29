//! Draws lists that cover what can go wrong onto one sheet, without a window
//! or a screen. Whether it looks right is for a person to say: CI keeps the
//! sheets, which are in `target/candidate-preview`.

use std::path::Path;

use windows::Win32::Foundation::GENERIC_WRITE;
use windows::Win32::Graphics::Direct2D::Common::{
    D2D_SIZE_F, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_PIXEL_FORMAT,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1_COMPATIBLE_RENDER_TARGET_OPTIONS_NONE, D2D1_RENDER_TARGET_PROPERTIES,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_ContainerFormatPng, GUID_WICPixelFormat32bppPBGRA, IWICBitmap,
    IWICImagingFactory, WICBitmapCacheOnLoad, WICBitmapEncoderNoCache, WICRect,
};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
};
use windows::core::HSTRING;
use windows_numerics::Matrix3x2;

use super::*;

struct Sample {
    candidates: Candidates,
    size: Size,
    /// As on Windows 10.
    border: bool,
    x: i32,
    y: i32,
}

fn list(words: &[&str], selected: usize) -> Candidates {
    let mut list = Candidates::new(words.iter().map(|word| word.to_string()).collect()).expect("not empty");
    assert!(list.select(selected));
    list
}

fn samples(layout: &Layout) -> Vec<Sample> {
    let short = ["変換", "返還", "変換した文章", "へんかん", "ヘンカン"];
    let page = ["公園", "講演", "公演", "後援", "好演", "口演", "香煙", "高遠", "紅炎", "荒園"];
    let last = ["コウエン", "こうえん", "ｺｳｴﾝ", "kouen", "☕"];
    let long: Vec<&str> = page.into_iter().cycle().take(40).chain(last).collect();
    let sentences = [
        "今日はいい天気ですね",
        "明日の会議の資料を昨日のうちに準備しておいたので安心してゆっくり休むことができましたと伝えてください",
        "明日の会議の資料",
    ];
    [
        (list(&["亜", "阿"], 0), false),
        (list(&short, 1), false),
        (list(&long, 24), false),
        (list(&long, 44), false),
        (list(&short[..2], 1), true),
        (list(&sentences, 1), false),
    ]
    .map(|(candidates, border)| {
        let size = layout.window(candidates.words());
        Sample { candidates, size, border, x: 0, y: 0 }
    })
    .into()
}

/// In lines, and how large that makes the sheet.
fn arrange(samples: &mut [Sample], layout: &Layout) -> Size {
    let (margin, wrap) = (layout.pixels(24.0), layout.pixels(780.0));
    let (mut x, mut y, mut line, mut width) = (margin, margin, 0, 0);
    for sample in samples {
        if x > margin && x + sample.size.width + margin > wrap {
            (x, y, line) = (margin, y + line + margin, 0);
        }
        (sample.x, sample.y) = (x, y);
        x += sample.size.width + margin;
        width = width.max(x);
        line = line.max(sample.size.height);
    }
    Size { width, height: y + line + margin }
}

fn save(wic: &IWICImagingFactory, sheet: &IWICBitmap, size: Size, path: &Path) -> Result<()> {
    unsafe {
        let stream = wic.CreateStream()?;
        stream.InitializeFromFilename(&HSTRING::from(path), GENERIC_WRITE.0)?;
        let encoder = wic.CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null())?;
        encoder.Initialize(&stream, WICBitmapEncoderNoCache)?;
        let (mut frame, mut options) = (None, None);
        encoder.CreateNewFrame(&mut frame, &mut options)?;
        let frame = frame.expect("a frame");
        frame.Initialize(None)?;
        frame.SetSize(size.width as u32, size.height as u32)?;
        frame.SetPixelFormat(&mut GUID_WICPixelFormat32bppPBGRA.clone())?;
        frame.WriteSource(sheet, std::ptr::null())?;
        frame.Commit()?;
        encoder.Commit()
    }
}

fn is_colour(sheet: &IWICBitmap, x: i32, y: i32, expected: Colour) -> bool {
    let mut pixel = [0u8; 4];
    let one = WICRect { X: x, Y: y, Width: 1, Height: 1 };
    unsafe { sheet.CopyPixels(&one, 4, &mut pixel) }.expect("inside the sheet");
    [expected.blue, expected.green, expected.red]
        .into_iter()
        .zip(pixel)
        .all(|(expected, actual)| (expected * 255.0 - f32::from(actual)).abs() <= 2.0)
}

/// The highlight is in the row that a click there would choose, and no other.
fn check_rows(sheet: &IWICBitmap, layout: &Layout, sample: &Sample, theme: &Theme) {
    let (first, page) = sample.candidates.page();
    // Inside the highlight, and to the left of the digit.
    let x = sample.x + layout.pixels(PADDING) + 2;
    let mut rows = 0;
    for y in 0..sample.size.height {
        let Some(row) = layout.row_at(y).filter(|&row| row < page.len()) else { continue };
        let top = layout.rows_top() + layout.row_height * row as i32;
        // Away from the round corners and the gap between two rows.
        if y != top + layout.row_height / 4 && y != top + layout.row_height * 3 / 4 {
            continue;
        }
        rows += 1;
        assert_eq!(
            is_colour(sheet, x, sample.y + y, theme.selection),
            first + row == sample.candidates.selected(),
            "row {row}"
        );
    }
    assert_eq!(rows, page.len() * 2);
}

fn draw_sheet(name: &str, theme: Theme, around: Colour, dpi: u32) -> Result<()> {
    let painter = Painter::new()?;
    let layout = painter.layout(dpi)?;
    let mut samples = samples(&layout);
    let size = arrange(&mut samples, &layout);
    let widest = layout.pixels(PADDING + DIGIT_COLUMN + WIDEST + TEXT_RIGHT + PADDING);
    assert!((samples[5].size.width - widest).abs() <= 2, "a long sentence is cut off");

    let sheet = unsafe {
        // Not taken back: other tests on this thread may be using it.
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let wic: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let sheet = wic.CreateBitmap(
            size.width as u32,
            size.height as u32,
            &GUID_WICPixelFormat32bppPBGRA,
            WICBitmapCacheOnLoad,
        )?;
        let properties = D2D1_RENDER_TARGET_PROPERTIES {
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            dpiX: 96.0,
            dpiY: 96.0,
            ..Default::default()
        };
        let target = painter.direct2d.CreateWicBitmapRenderTarget(&sheet, &properties)?;
        target.BeginDraw();
        target.Clear(Some(&colour(around)));
        for sample in &samples {
            draw_sample(&target, &layout, sample, &theme)?;
        }
        target.EndDraw(None, None)?;

        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/candidate-preview");
        std::fs::create_dir_all(&folder).expect("a folder to write to");
        let folder = std::path::absolute(folder).expect("a path");
        save(&wic, &sheet, size, &folder.join(format!("{name}-{dpi}.png")))?;
        sheet
    };
    for sample in &samples {
        check_rows(&sheet, &layout, sample, &theme);
    }
    Ok(())
}

/// With the corners that Windows would give it, and without the shadow.
fn draw_sample(target: &ID2D1RenderTarget, layout: &Layout, sample: &Sample, theme: &Theme) -> Result<()> {
    let (x, y) = (sample.x as f32, sample.y as f32);
    let (width, height) = (sample.size.width as f32, sample.size.height as f32);
    let radius = if sample.border { 0.0 } else { layout.pixels(8.0) as f32 };
    let rounded = |out: f32| D2D1_ROUNDED_RECT {
        rect: D2D_RECT_F { left: x - out, top: y - out, right: x + width + out, bottom: y + height + out },
        radiusX: radius,
        radiusY: radius,
    };
    unsafe {
        let size = D2D_SIZE_F { width, height };
        let window = target.CreateCompatibleRenderTarget(
            Some(&size),
            None,
            None,
            D2D1_COMPATIBLE_RENDER_TARGET_OPTIONS_NONE,
        )?;
        window.BeginDraw();
        layout.draw(&window, sample.size, &sample.candidates, theme, sample.border)?;
        window.EndDraw(None, None)?;
        let brush = target.CreateBitmapBrush(&window.GetBitmap()?, None, None)?;
        brush.SetTransform(&Matrix3x2::translation(x, y));
        target.FillRoundedRectangle(&rounded(0.0), &brush);
        if !sample.border {
            let line = target.CreateSolidColorBrush(&colour(theme.border), None)?;
            target.DrawRoundedRectangle(&rounded(0.5), &line, 1.0, None);
        }
    }
    Ok(())
}

#[test]
fn what_is_drawn_is_where_a_click_lands() {
    // Fixed, so that a commit gives the same picture anywhere.
    let accent = Colour::rgb(0x00, 0x78, 0xD4);
    let contrast =
        Theme::high_contrast(Colour::BLACK, Colour::WHITE, Colour::rgb(0xD6, 0xB4, 0xFD), Colour::grey(0x2B));
    for (name, theme, around) in [
        ("light", Theme::with_accent(accent, false), Colour::rgb(0xE4, 0xE8, 0xEC)),
        ("dark", Theme::with_accent(accent, true), Colour::grey(0x18)),
        ("contrast", contrast, Colour::BLACK),
    ] {
        for dpi in [96, 120, 144] {
            draw_sheet(name, theme, around, dpi)
                .unwrap_or_else(|error| panic!("{name} at {dpi}: {}", error.code()));
        }
    }
}
