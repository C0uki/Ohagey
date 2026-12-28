// Renders the candidate window to a bitmap so the drawing can be looked at.
//
// Registering a TSF text service needs administrator rights, so the only way to
// see what CandidateRenderer produces during development is to drive it
// directly. This draws a representative candidate list into a DIB and writes it
// out; build-and-run-preview.ps1 converts the result to PNG.
//
// It also prints the theme it read, because "the colours look wrong" and "the
// theme was read wrong" are different bugs.
//
// With --out it draws several lists onto one sheet instead, straight to a PNG
// through a WIC bitmap: no window, no screen, no dependence on how the machine
// is set up. That is what CI runs.
//
//   candidate-preview [file.bmp]
//   candidate-preview --out file.png [--theme light|dark|contrast] [--dpi 144]
//
// The rounded corners and the shadow on screen are DWM's. The sheet imitates the
// corners and leaves the shadow out.

#include "../CandidateRenderer.h"
#include "../CandidateTheme.h"

#include <wincodec.h>

#include <cstdio>
#include <string>
#include <vector>

using namespace Ohagey;

namespace
{
    std::string Utf8(const std::wstring& value)
    {
        if (value.empty()) return std::string();
        const int size = WideCharToMultiByte(CP_UTF8, 0, value.c_str(), static_cast<int>(value.size()),
                                             nullptr, 0, nullptr, nullptr);
        if (size <= 0) return std::string();
        std::string utf8(static_cast<size_t>(size), '\0');
        WideCharToMultiByte(CP_UTF8, 0, value.c_str(), static_cast<int>(value.size()),
                            &utf8[0], size, nullptr, nullptr);
        return utf8;
    }

    bool WriteBmp(const wchar_t* path, HBITMAP bitmap, HDC dc, int width, int height)
    {
        BITMAPINFO info = {};
        info.bmiHeader.biSize = sizeof(BITMAPINFOHEADER);
        info.bmiHeader.biWidth = width;
        // Negative height would give a top-down DIB; BMP files on disk are
        // conventionally bottom-up, so let GetDIBits flip it for us.
        info.bmiHeader.biHeight = height;
        info.bmiHeader.biPlanes = 1;
        info.bmiHeader.biBitCount = 32;
        info.bmiHeader.biCompression = BI_RGB;

        const DWORD imageSize = static_cast<DWORD>(width) * height * 4;
        std::vector<BYTE> pixels(imageSize);
        if (!GetDIBits(dc, bitmap, 0, static_cast<UINT>(height), pixels.data(), &info, DIB_RGB_COLORS))
        {
            return false;
        }

        BITMAPFILEHEADER header = {};
        header.bfType = 0x4D42;   // "BM"
        header.bfOffBits = sizeof(BITMAPFILEHEADER) + sizeof(BITMAPINFOHEADER);
        header.bfSize = header.bfOffBits + imageSize;

        FILE* file = nullptr;
        if (_wfopen_s(&file, path, L"wb") != 0 || !file) return false;
        fwrite(&header, sizeof(header), 1, file);
        fwrite(&info.bmiHeader, sizeof(info.bmiHeader), 1, file);
        fwrite(pixels.data(), 1, imageSize, file);
        fclose(file);
        return true;
    }

    template <typename T>
    void SafeRelease(T** object)
    {
        if (*object)
        {
            (*object)->Release();
            *object = nullptr;
        }
    }

    // One candidate window on the sheet.
    struct Sample
    {
        CandidateView view;
        SIZE size = {};
        int x = 0;
        int y = 0;
    };

    // `texts` is one page; `total` is how long the list it came from is.
    Sample MakeSample(const CandidateRenderer& renderer, const std::vector<std::wstring>& texts,
                      size_t first, size_t total, size_t selected, int capacity, bool drawBorder)
    {
        Sample sample;
        int textWidth = 0;
        for (size_t i = 0; i < texts.size(); ++i)
        {
            CandidateRow row;
            row.label = std::to_wstring(i + 1);
            row.text = texts[i];
            row.selected = (i == selected);
            sample.view.rows.push_back(row);

            const int width = renderer.MeasureTextWidth(texts[i].c_str(), texts[i].size());
            if (width > textWidth) textWidth = width;
        }
        sample.view.first = first;
        sample.view.total = total;
        sample.view.drawBorder = drawBorder;
        sample.size = renderer.WindowSize(textWidth, capacity, total > texts.size());
        return sample;
    }

    HRESULT DrawSample(ID2D1RenderTarget* sheet, CandidateRenderer& renderer,
                       const Sample& sample, const CandidateTheme& theme, float radius)
    {
        const float width = static_cast<float>(sample.size.cx);
        const float height = static_cast<float>(sample.size.cy);
        const float x = static_cast<float>(sample.x);
        const float y = static_cast<float>(sample.y);

        ID2D1BitmapRenderTarget* cell = nullptr;
        ID2D1Bitmap* bitmap = nullptr;
        ID2D1BitmapBrush* brush = nullptr;
        ID2D1SolidColorBrush* line = nullptr;

        HRESULT hr = sheet->CreateCompatibleRenderTarget(D2D1::SizeF(width, height), &cell);
        if (SUCCEEDED(hr))
        {
            cell->BeginDraw();
            renderer.DrawInto(cell, sample.size, sample.view, theme);
            hr = cell->EndDraw();
        }
        if (SUCCEEDED(hr)) hr = cell->GetBitmap(&bitmap);
        if (SUCCEEDED(hr)) hr = sheet->CreateBitmapBrush(bitmap, &brush);
        if (SUCCEEDED(hr)) hr = sheet->CreateSolidColorBrush(theme.border, &line);
        if (SUCCEEDED(hr))
        {
            // As a brush, so that filling a rounded rectangle cuts the corners.
            if (sample.view.drawBorder) radius = 0.0f;
            brush->SetTransform(D2D1::Matrix3x2F::Translation(x, y));
            sheet->FillRoundedRectangle(
                D2D1::RoundedRect(D2D1::RectF(x, y, x + width, y + height), radius, radius), brush);
            if (!sample.view.drawBorder)
            {
                sheet->DrawRoundedRectangle(
                    D2D1::RoundedRect(D2D1::RectF(x - 0.5f, y - 0.5f, x + width + 0.5f, y + height + 0.5f),
                                      radius, radius), line, 1.0f);
            }
        }

        SafeRelease(&line);
        SafeRelease(&brush);
        SafeRelease(&bitmap);
        SafeRelease(&cell);
        return hr;
    }

    HRESULT SavePng(IWICImagingFactory* wic, IWICBitmap* bitmap, const wchar_t* path,
                    UINT width, UINT height)
    {
        IWICStream* stream = nullptr;
        IWICBitmapEncoder* encoder = nullptr;
        IWICBitmapFrameEncode* frame = nullptr;
        WICPixelFormatGUID format = GUID_WICPixelFormatDontCare;

        HRESULT hr = wic->CreateStream(&stream);
        if (SUCCEEDED(hr)) hr = stream->InitializeFromFilename(path, GENERIC_WRITE);
        if (SUCCEEDED(hr)) hr = wic->CreateEncoder(GUID_ContainerFormatPng, nullptr, &encoder);
        if (SUCCEEDED(hr)) hr = encoder->Initialize(stream, WICBitmapEncoderNoCache);
        if (SUCCEEDED(hr)) hr = encoder->CreateNewFrame(&frame, nullptr);
        if (SUCCEEDED(hr)) hr = frame->Initialize(nullptr);
        if (SUCCEEDED(hr)) hr = frame->SetSize(width, height);
        if (SUCCEEDED(hr)) hr = frame->SetPixelFormat(&format);
        if (SUCCEEDED(hr)) hr = frame->WriteSource(bitmap, nullptr);
        if (SUCCEEDED(hr)) hr = frame->Commit();
        if (SUCCEEDED(hr)) hr = encoder->Commit();

        SafeRelease(&frame);
        SafeRelease(&encoder);
        SafeRelease(&stream);
        return hr;
    }

    // Whether the pixel is `color`, give or take rounding.
    bool PixelIs(IWICBitmap* bitmap, int x, int y, const D2D1_COLOR_F& color)
    {
        const WICRect where = { x, y, 1, 1 };
        BYTE bgra[4] = {};
        if (FAILED(bitmap->CopyPixels(&where, sizeof(bgra), sizeof(bgra), bgra))) return false;
        const float channels[3] = { color.b, color.g, color.r };
        for (int i = 0; i < 3; ++i)
        {
            const float difference = static_cast<float>(bgra[i]) - channels[i] * 255.0f;
            if (difference > 2.0f || difference < -2.0f) return false;
        }
        return true;
    }

    // The highlight has to be in the row the window's hit testing calls that
    // row, and in no other.
    bool SelectionIsWhereAClickLands(IWICBitmap* bitmap, const CandidateRenderer& renderer,
                                     const Sample& sample, const CandidateTheme& theme)
    {
        // Just inside the highlight's left edge, clear of the number.
        const int x = sample.x + renderer.RowsTop() + 2;
        for (size_t i = 0; i < sample.view.rows.size(); ++i)
        {
            const int y = sample.y + renderer.RowsTop()
                        + renderer.RowHeight() * static_cast<int>(i) + renderer.RowHeight() / 2;
            if (PixelIs(bitmap, x, y, theme.selectionBackground) != sample.view.rows[i].selected)
            {
                return false;
            }
        }
        return true;
    }

    bool FontIsInstalled(const wchar_t* family)
    {
        IDWriteFactory* factory = nullptr;
        IDWriteFontCollection* fonts = nullptr;
        UINT32 index = 0;
        BOOL exists = FALSE;
        HRESULT hr = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED, __uuidof(IDWriteFactory),
                                         reinterpret_cast<IUnknown**>(&factory));
        if (SUCCEEDED(hr)) hr = factory->GetSystemFontCollection(&fonts, FALSE);
        if (SUCCEEDED(hr)) hr = fonts->FindFamilyName(family, &index, &exists);
        SafeRelease(&fonts);
        SafeRelease(&factory);
        return SUCCEEDED(hr) && exists;
    }

    // Fixed colours, so that the same commit gives the same picture anywhere.
    bool ThemeNamed(const std::wstring& name, CandidateTheme* theme)
    {
        const D2D1_COLOR_F accent = D2D1::ColorF(0x0078D4);
        if (name == L"light") { *theme = CandidateTheme::ForAccent(accent, false); return true; }
        if (name == L"dark") { *theme = CandidateTheme::ForAccent(accent, true); return true; }
        if (name == L"contrast")
        {
            *theme = CandidateTheme::ForHighContrast(
                D2D1::ColorF(0x000000), D2D1::ColorF(0xFFFFFF),
                D2D1::ColorF(0xD6B4FD), D2D1::ColorF(0x2B2B2B));
            return true;
        }
        return false;
    }

    int RenderSheet(const wchar_t* path, const CandidateTheme& theme, UINT dpi)
    {
        CandidateRenderer renderer;
        if (!renderer.Initialize() || !renderer.SetDpi(dpi))
        {
            printf("FAILED: Direct2D/DirectWrite unavailable\n");
            return 1;
        }
        printf("dpi %u, row height %d px, Yu Gothic UI %s\n", dpi, renderer.RowHeight(),
               FontIsInstalled(L"Yu Gothic UI") ? "installed" : "MISSING (substituted)");

        std::vector<Sample> samples;
        // As short as a list gets.
        samples.push_back(MakeSample(renderer, { L"亜", L"阿" }, 0, 2, 0, 2, false));
        samples.push_back(MakeSample(renderer,
            { L"変換", L"返還", L"変換した文章", L"へんかん", L"ヘンカン" }, 0, 5, 1, 5, false));
        // The middle of a long list, and its short last page.
        samples.push_back(MakeSample(renderer,
            { L"公園", L"講演", L"公演", L"後援", L"好演", L"口演", L"香煙", L"高遠", L"紅炎" },
            18, 50, 4, 9, false));
        samples.push_back(MakeSample(renderer,
            { L"コウエン", L"こうえん", L"ｺｳｴﾝ", L"kouen", L"☕" }, 45, 50, 4, 9, false));
        // What Windows 10 gets: square, with a border of our own.
        samples.push_back(MakeSample(renderer, { L"変換", L"返還" }, 0, 2, 1, 2, true));
        // Longer than the window is allowed to be, next to one that is not.
        samples.push_back(MakeSample(renderer,
            { L"今日はいい天気ですね",
              L"明日の会議の資料を昨日のうちに準備しておいたので安心してゆっくり休むことができましたと伝えてください",
              L"明日の会議の資料" }, 0, 3, 1, 3, false));

        const auto scaled = [dpi](int dips) { return MulDiv(dips, static_cast<int>(dpi), 96); };
        const int margin = scaled(24);
        const int wrapAt = scaled(780);
        int x = margin;
        int y = margin;
        int lineHeight = 0;
        int sheetWidth = 0;
        for (size_t i = 0; i < samples.size(); ++i)
        {
            Sample& sample = samples[i];
            if (x > margin && x + sample.size.cx + margin > wrapAt)
            {
                x = margin;
                y += lineHeight + margin;
                lineHeight = 0;
            }
            sample.x = x;
            sample.y = y;
            x += sample.size.cx + margin;
            if (x > sheetWidth) sheetWidth = x;
            if (sample.size.cy > lineHeight) lineHeight = sample.size.cy;
        }
        const int sheetHeight = y + lineHeight + margin;

        IWICImagingFactory* wic = nullptr;
        IWICBitmap* bitmap = nullptr;
        ID2D1Factory* factory = nullptr;
        ID2D1RenderTarget* sheet = nullptr;

        const D2D1_RENDER_TARGET_PROPERTIES properties = D2D1::RenderTargetProperties(
            D2D1_RENDER_TARGET_TYPE_DEFAULT,
            D2D1::PixelFormat(DXGI_FORMAT_B8G8R8A8_UNORM, D2D1_ALPHA_MODE_PREMULTIPLIED),
            96.0f, 96.0f);

        HRESULT hr = CoCreateInstance(CLSID_WICImagingFactory, nullptr, CLSCTX_INPROC_SERVER,
                                      IID_PPV_ARGS(&wic));
        if (SUCCEEDED(hr))
        {
            hr = wic->CreateBitmap(static_cast<UINT>(sheetWidth), static_cast<UINT>(sheetHeight),
                                   GUID_WICPixelFormat32bppPBGRA, WICBitmapCacheOnLoad, &bitmap);
        }
        if (SUCCEEDED(hr)) hr = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, &factory);
        if (SUCCEEDED(hr)) hr = factory->CreateWicBitmapRenderTarget(bitmap, &properties, &sheet);
        if (SUCCEEDED(hr))
        {
            sheet->BeginDraw();
            // Not the window's own colour, or its edge would not show.
            sheet->Clear(theme.highContrast ? D2D1::ColorF(0x000000)
                         : theme.darkMode   ? D2D1::ColorF(0x181818)
                                            : D2D1::ColorF(0xE4E8EC));
            for (size_t i = 0; i < samples.size() && SUCCEEDED(hr); ++i)
            {
                hr = DrawSample(sheet, renderer, samples[i], theme, static_cast<float>(scaled(8)));
            }
            const HRESULT ended = sheet->EndDraw();
            if (SUCCEEDED(hr)) hr = ended;
        }

        bool aligned = SUCCEEDED(hr);
        for (size_t i = 0; i < samples.size() && aligned; ++i)
        {
            aligned = SelectionIsWhereAClickLands(bitmap, renderer, samples[i], theme);
            if (!aligned) printf("FAILED: list %u is not drawn where it is clicked\n",
                                 static_cast<unsigned>(i + 1));
        }

        if (SUCCEEDED(hr))
        {
            hr = SavePng(wic, bitmap, path, static_cast<UINT>(sheetWidth), static_cast<UINT>(sheetHeight));
        }

        SafeRelease(&sheet);
        SafeRelease(&factory);
        SafeRelease(&bitmap);
        SafeRelease(&wic);

        if (FAILED(hr))
        {
            printf("FAILED: 0x%08lX\n", static_cast<unsigned long>(hr));
            return 1;
        }
        printf("wrote %s (%dx%d)\n", Utf8(path).c_str(), sheetWidth, sheetHeight);
        return aligned ? 0 : 1;
    }

    int SheetMain(int argc, wchar_t** argv)
    {
        const wchar_t* path = nullptr;
        std::wstring themeName = L"light";
        int dpi = 96;
        for (int i = 1; i + 1 < argc; i += 2)
        {
            const std::wstring option = argv[i];
            if (option == L"--out") path = argv[i + 1];
            else if (option == L"--theme") themeName = argv[i + 1];
            else if (option == L"--dpi") dpi = _wtoi(argv[i + 1]);
        }

        CandidateTheme theme = CandidateTheme::FromSystem();
        if (!path || dpi < 48 || dpi > 768 || !ThemeNamed(themeName, &theme))
        {
            printf("usage: candidate-preview --out file.png [--theme light|dark|contrast] [--dpi 96]\n");
            return 2;
        }

        const HRESULT com = CoInitializeEx(nullptr, COINIT_APARTMENTTHREADED);
        if (FAILED(com))
        {
            printf("FAILED: COM 0x%08lX\n", static_cast<unsigned long>(com));
            return 1;
        }
        const int result = RenderSheet(path, theme, static_cast<UINT>(dpi));
        CoUninitialize();
        return result;
    }
}

int wmain(int argc, wchar_t** argv)
{
    SetConsoleOutputCP(CP_UTF8);
    if (argc > 1 && wcsncmp(argv[1], L"--", 2) == 0) return SheetMain(argc, argv);
    const wchar_t* outputPath = (argc > 1) ? argv[1] : L"candidate-preview.bmp";

    const CandidateTheme theme = CandidateTheme::FromSystem();
    printf("theme: %s\n", theme.darkMode ? "dark" : "light");
    printf("  accent      rgb(%.0f, %.0f, %.0f)\n",
           theme.selectionBackground.r * 255, theme.selectionBackground.g * 255,
           theme.selectionBackground.b * 255);
    printf("  selection text %s\n", theme.selectionText.r > 0.5f ? "white" : "black");

    CandidateRenderer renderer;
    if (!renderer.Initialize())
    {
        printf("FAILED: Direct2D/DirectWrite unavailable\n");
        return 1;
    }

    // A realistic page: what `へんかん` produces, with a longer entry to show
    // that the width is measured rather than assumed.
    const wchar_t* candidates[] = { L"変換", L"返還", L"変換した文章", L"へんかん", L"ヘンカン" };
    CandidateView view;
    for (int i = 0; i < 5; ++i)
    {
        CandidateRow row;
        row.label = std::to_wstring(i + 1);
        row.text = candidates[i];
        row.selected = (i == 1);
        view.rows.push_back(row);
    }
    view.total = view.rows.size();

    // Width from the widest candidate, so nothing is clipped — the metric the
    // GDI path got wrong by assuming every glyph was tmAveCharWidth across.
    int textWidth = 0;
    for (size_t i = 0; i < view.rows.size(); ++i)
    {
        const std::wstring& text = view.rows[i].text;
        const int measured = renderer.MeasureTextWidth(text.c_str(), text.size());
        if (measured > textWidth) textWidth = measured;
    }
    const SIZE size = renderer.WindowSize(textWidth, static_cast<int>(view.rows.size()), false);
    const int width = size.cx;
    const int height = size.cy;
    printf("row height %d px, measured width %d px -> %dx%d\n",
           renderer.RowHeight(), textWidth, width, height);

    HDC screen = GetDC(nullptr);
    HDC memory = CreateCompatibleDC(screen);
    HBITMAP bitmap = CreateCompatibleBitmap(screen, width, height);
    HGDIOBJ previous = SelectObject(memory, bitmap);

    RECT bounds = { 0, 0, width, height };
    const bool drawn = renderer.Draw(memory, bounds, view);
    printf("draw: %s\n", drawn ? "ok" : "FAILED");

    bool written = false;
    if (drawn)
    {
        SelectObject(memory, previous);
        written = WriteBmp(outputPath, bitmap, memory, width, height);
        printf("wrote %s: %s\n", Utf8(outputPath).c_str(), written ? "ok" : "FAILED");
    }
    else
    {
        SelectObject(memory, previous);
    }

    DeleteObject(bitmap);
    DeleteDC(memory);
    ReleaseDC(nullptr, screen);
    return (drawn && written) ? 0 : 1;
}
