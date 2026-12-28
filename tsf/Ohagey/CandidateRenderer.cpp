// See CandidateRenderer.h.

#include "CandidateRenderer.h"

#include <dwmapi.h>

#include <cmath>

namespace Ohagey
{
    namespace
    {
        // Yu Gothic UI is the Japanese UI face on Windows 10 and 11. DirectWrite
        // falls back on its own for anything it does not cover, which is the
        // other reason not to hand-position glyphs.
        const wchar_t* const kFontFamily = L"Yu Gothic UI";

        // Everything below is in DIPs, 1/96 inch, and goes through Pixels().
        const float kFontSize = 16.0f;
        const float kLabelFontSize = 12.0f;

        // Between the window's edge and its rows. Windows 11 rounds the window
        // at 8, so 4 here with a selection rounded at 4 keeps the two corners
        // concentric.
        const float kWindowPadding = 4.0f;
        const float kSelectionCornerRadius = 4.0f;

        const float kRowPaddingY = 5.0f;
        const float kLabelColumnWidth = 28.0f;
        const float kTextPaddingRight = 12.0f;

        // Wide enough that a single kanji does not make a sliver of a window,
        // and about forty characters at most.
        const float kMinTextWidth = 64.0f;
        const float kMaxTextWidth = 640.0f;

        // The strip on the right that holds the scroll thumb, there only when
        // the list has more than one page.
        const float kScrollGutter = 11.0f;
        const float kScrollThumbWidth = 3.0f;
        const float kScrollThumbMinHeight = 24.0f;

        // Values from dwmapi.h that are only declared in newer SDKs. Defined
        // here so the build does not depend on which Windows SDK is installed;
        // the call fails harmlessly on systems that do not know them.
        const DWORD kDwmwaWindowCornerPreference = 33;
        const DWORD kDwmwaUseImmersiveDarkMode = 20;
        const DWORD kDwmwaBorderColor = 34;
        const DWORD kDwmwaSystemBackdropType = 38;
        const DWORD kDwmwcpRound = 2;
        const DWORD kDwmsbtTransientWindow = 3;   // the "acrylic popup" backdrop

        float F(int value) { return static_cast<float>(value); }

        template <typename T>
        void SafeRelease(T** object)
        {
            if (*object)
            {
                (*object)->Release();
                *object = nullptr;
            }
        }
    }

    CandidateRenderer::~CandidateRenderer()
    {
        Release();
    }

    bool CandidateRenderer::Initialize()
    {
        if (IsAvailable()) return true;
        Release();

        // Single-threaded: every call comes from the window's own thread, and
        // the multi-threaded factory would add locking for nothing.
        HRESULT hr = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, &_d2dFactory);
        if (FAILED(hr))
        {
            Release();
            return false;
        }

        hr = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED, __uuidof(IDWriteFactory),
                                 reinterpret_cast<IUnknown**>(&_dwriteFactory));
        if (FAILED(hr))
        {
            Release();
            return false;
        }

        if (!EnsureTextFormats())
        {
            Release();
            return false;
        }
        return true;
    }

    void CandidateRenderer::Release()
    {
        ReleaseTextFormats();
        SafeRelease(&_target);
        SafeRelease(&_dwriteFactory);
        SafeRelease(&_d2dFactory);
    }

    void CandidateRenderer::ReleaseTextFormats()
    {
        SafeRelease(&_labelFormat);
        SafeRelease(&_textFormat);
        _rowHeight = 0;
    }

    bool CandidateRenderer::SetDpi(UINT dpi)
    {
        if (dpi == 0) dpi = 96;
        if (dpi == _dpi) return IsAvailable();
        if (!_dwriteFactory) return false;

        ReleaseTextFormats();
        _dpi = dpi;
        if (!EnsureTextFormats())
        {
            ReleaseTextFormats();
            return false;
        }
        return IsAvailable();
    }

    int CandidateRenderer::Pixels(float dips) const
    {
        return static_cast<int>(dips * static_cast<float>(_dpi) / 96.0f + 0.5f);
    }

    bool CandidateRenderer::EnsureTextFormats()
    {
        if (_textFormat && _labelFormat) return true;

        // The formats are sized in pixels, and every target is drawn to at
        // 96 DPI, so text and geometry share one unit. Letting Direct2D scale
        // instead would put row edges on fractions of a pixel at 125%.
        const float scale = static_cast<float>(_dpi) / 96.0f;

        HRESULT hr = _dwriteFactory->CreateTextFormat(
            kFontFamily, nullptr,
            DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL,
            kFontSize * scale, L"ja-jp", &_textFormat);
        if (FAILED(hr)) return false;

        _textFormat->SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING);
        _textFormat->SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
        // One candidate per row; wrapping would silently change the row height
        // the window sized itself for.
        _textFormat->SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);

        // A candidate cut off mid-character looks like a different candidate.
        // Without the sign the text is merely clipped, so failing is survivable.
        IDWriteInlineObject* ellipsis = nullptr;
        if (SUCCEEDED(_dwriteFactory->CreateEllipsisTrimmingSign(_textFormat, &ellipsis)))
        {
            const DWRITE_TRIMMING trimming = { DWRITE_TRIMMING_GRANULARITY_CHARACTER, 0, 0 };
            _textFormat->SetTrimming(&trimming, ellipsis);
        }
        SafeRelease(&ellipsis);

        hr = _dwriteFactory->CreateTextFormat(
            kFontFamily, nullptr,
            DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL,
            kLabelFontSize * scale, L"ja-jp", &_labelFormat);
        if (FAILED(hr)) return false;

        _labelFormat->SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER);
        _labelFormat->SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
        _labelFormat->SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);

        // Row height from the font's own metrics rather than a constant, so a
        // substituted font does not get its candidates clipped.
        float textHeight = kFontSize * scale;
        IDWriteTextLayout* probe = nullptr;
        hr = _dwriteFactory->CreateTextLayout(L"あ", 1, _textFormat, 1000.0f, 1000.0f, &probe);
        if (SUCCEEDED(hr) && probe)
        {
            DWRITE_TEXT_METRICS metrics = {};
            if (SUCCEEDED(probe->GetMetrics(&metrics)) && metrics.height > textHeight)
            {
                textHeight = metrics.height;
            }
        }
        SafeRelease(&probe);
        _rowHeight = static_cast<int>(std::ceil(textHeight)) + Pixels(kRowPaddingY) * 2;
        return true;
    }

    int CandidateRenderer::RowsTop() const
    {
        return Pixels(kWindowPadding);
    }

    int CandidateRenderer::MaxTextWidth() const
    {
        return Pixels(kMaxTextWidth);
    }

    SIZE CandidateRenderer::WindowSize(int textWidth, int rowCount, bool scrollable) const
    {
        const int narrowest = Pixels(kMinTextWidth);
        const int widest = MaxTextWidth();
        if (textWidth < narrowest) textWidth = narrowest;
        if (textWidth > widest) textWidth = widest;

        SIZE size = {};
        size.cx = Pixels(kWindowPadding) + Pixels(kLabelColumnWidth) + textWidth
                + Pixels(kTextPaddingRight)
                + Pixels(scrollable ? kScrollGutter : kWindowPadding);
        size.cy = RowsTop() * 2 + _rowHeight * rowCount;
        return size;
    }

    int CandidateRenderer::MeasureTextWidth(const wchar_t* text, size_t length) const
    {
        if (!_dwriteFactory || !_textFormat || !text || length == 0) return 0;

        IDWriteTextLayout* layout = nullptr;
        const HRESULT hr = _dwriteFactory->CreateTextLayout(
            text, static_cast<UINT32>(length), _textFormat,
            4096.0f, 4096.0f, &layout);
        if (FAILED(hr) || !layout) return 0;

        DWRITE_TEXT_METRICS metrics = {};
        const HRESULT measured = layout->GetMetrics(&metrics);
        layout->Release();
        if (FAILED(measured)) return 0;

        // Up, never to nearest: half a pixel short and the last character is
        // replaced by an ellipsis.
        return static_cast<int>(std::ceil(metrics.widthIncludingTrailingWhitespace));
    }

    bool CandidateRenderer::Draw(HDC dc, const RECT& bounds, const CandidateView& view)
    {
        if (!IsAvailable() || !dc) return false;

        if (!_target)
        {
            // Alpha mode IGNORE: this target draws onto a plain window DC,
            // which has no alpha channel to blend into. The Fluent translucency
            // comes from the DWM backdrop behind the window, not from here.
            const D2D1_RENDER_TARGET_PROPERTIES properties = D2D1::RenderTargetProperties(
                D2D1_RENDER_TARGET_TYPE_DEFAULT,
                D2D1::PixelFormat(DXGI_FORMAT_B8G8R8A8_UNORM, D2D1_ALPHA_MODE_IGNORE),
                0.0f, 0.0f,
                D2D1_RENDER_TARGET_USAGE_GDI_COMPATIBLE);

            if (FAILED(_d2dFactory->CreateDCRenderTarget(&properties, &_target)))
            {
                return false;
            }
        }

        if (FAILED(_target->BindDC(dc, &bounds)))
        {
            // The target can outlive the DC it was bound to; if rebinding
            // fails it is unusable, so drop it and let the next paint rebuild.
            SafeRelease(&_target);
            return false;
        }

        const CandidateTheme theme = CandidateTheme::FromSystem();
        const SIZE size = { bounds.right - bounds.left, bounds.bottom - bounds.top };

        _target->BeginDraw();
        DrawInto(_target, size, view, theme);

        const HRESULT hr = _target->EndDraw();
        if (hr == D2DERR_RECREATE_TARGET)
        {
            // The device was lost (a display change, a driver reset). Dropping
            // the target is the documented recovery; the next paint rebuilds.
            SafeRelease(&_target);
            return false;
        }
        return SUCCEEDED(hr);
    }

    bool CandidateRenderer::Draw(CandidateSurface& surface, const CandidateView& view)
    {
        if (!IsAvailable() || !surface.IsAvailable()) return false;

        ID2D1DeviceContext* context = surface.Begin();
        if (!context) return false;

        const SIZE size = { static_cast<LONG>(surface.Width()),
                            static_cast<LONG>(surface.Height()) };
        DrawInto(context, size, view, CandidateTheme::FromSystem());
        return surface.End();
    }

    void CandidateRenderer::DrawInto(ID2D1RenderTarget* target, const SIZE& size,
                                     const CandidateView& view, const CandidateTheme& theme)
    {
        if (!target || !IsAvailable()) return;

        // Targets disagree about their default: a DC target takes the system
        // DPI, a device context takes 96. See EnsureTextFormats.
        target->SetDpi(96.0f, 96.0f);
        target->SetAntialiasMode(D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
        target->Clear(theme.background);

        ID2D1SolidColorBrush* brush = nullptr;
        if (FAILED(target->CreateSolidColorBrush(theme.text, &brush)) || !brush) return;

        const bool scrollable = view.total > view.rows.size();
        const int left = Pixels(kWindowPadding);
        const int right = size.cx - Pixels(scrollable ? kScrollGutter : kWindowPadding);

        int top = RowsTop();
        for (size_t i = 0; i < view.rows.size(); ++i)
        {
            DrawRow(target, brush, view.rows[i],
                    D2D1::RectF(F(left), F(top), F(right), F(top + _rowHeight)), theme);
            top += _rowHeight;
        }

        if (scrollable) DrawScrollThumb(target, brush, size, view, theme);

        if (view.drawBorder)
        {
            // Half a pixel in, so a one-pixel line covers one row of pixels
            // instead of half of two.
            brush->SetColor(theme.border);
            target->DrawRectangle(
                D2D1::RectF(0.5f, 0.5f, F(size.cx) - 0.5f, F(size.cy) - 0.5f), brush, 1.0f);
        }

        brush->Release();
    }

    void CandidateRenderer::DrawRow(ID2D1RenderTarget* target, ID2D1SolidColorBrush* brush,
                                    const CandidateRow& row, const D2D1_RECT_F& bounds,
                                    const CandidateTheme& theme)
    {
        if (row.selected)
        {
            brush->SetColor(theme.selectionBackground);
            // Inset and rounded: a full-bleed rectangle reads as a 1990s
            // list selection, and Fluent selection sits inside its row.
            const float radius = F(Pixels(kSelectionCornerRadius));
            const float gap = F(Pixels(1.0f));
            target->FillRoundedRectangle(
                D2D1::RoundedRect(D2D1::RectF(bounds.left, bounds.top + gap,
                                              bounds.right, bounds.bottom - gap),
                                  radius, radius),
                brush);
        }

        const float textLeft = bounds.left + F(Pixels(kLabelColumnWidth));
        const float textRight = bounds.right - F(Pixels(kTextPaddingRight));
        // Only on a work area narrower than the smallest window. An inverted
        // rectangle would fail the whole frame, not just this row.
        if (textRight <= textLeft) return;

        if (!row.label.empty())
        {
            brush->SetColor(row.selected ? theme.selectionText : theme.secondaryText);
            target->DrawText(row.label.c_str(), static_cast<UINT32>(row.label.size()),
                             _labelFormat,
                             D2D1::RectF(bounds.left, bounds.top, textLeft, bounds.bottom),
                             brush, D2D1_DRAW_TEXT_OPTIONS_CLIP);
        }

        if (!row.text.empty())
        {
            brush->SetColor(row.selected ? theme.selectionText : theme.text);
            target->DrawText(row.text.c_str(), static_cast<UINT32>(row.text.size()),
                             _textFormat,
                             D2D1::RectF(textLeft, bounds.top, textRight, bounds.bottom),
                             brush, D2D1_DRAW_TEXT_OPTIONS_CLIP);
        }
    }

    void CandidateRenderer::DrawScrollThumb(ID2D1RenderTarget* target, ID2D1SolidColorBrush* brush,
                                            const SIZE& size, const CandidateView& view,
                                            const CandidateTheme& theme)
    {
        // Page length from the window, not from `rows`: the last page is usually
        // short, and a thumb that shrank there would misreport the list.
        const int perPage = _rowHeight > 0 ? (size.cy - RowsTop() * 2) / _rowHeight : 0;
        if (perPage <= 0) return;

        const float trackTop = F(RowsTop() * 2);
        const float track = F(size.cy) - trackTop * 2.0f;
        float length = track * F(perPage) / static_cast<float>(view.total);
        const float shortest = F(Pixels(kScrollThumbMinHeight));
        if (length < shortest) length = shortest;
        // Also when a caller asks for more rows than the window has room for.
        if (track <= length) return;

        // Against what is left to scroll rather than the total, so the thumb
        // touches the bottom on the last page even when it was lengthened.
        const float remaining = static_cast<float>(view.total - view.rows.size());
        float progress = static_cast<float>(view.first) / remaining;
        if (progress > 1.0f) progress = 1.0f;

        const float width = F(Pixels(kScrollThumbWidth));
        const float left = F(size.cx - Pixels(kScrollGutter))
                         + F((Pixels(kScrollGutter) - Pixels(kScrollThumbWidth)) / 2);
        const float top = trackTop + (track - length) * progress;

        brush->SetColor(theme.secondaryText);
        target->FillRoundedRectangle(
            D2D1::RoundedRect(D2D1::RectF(left, top, left + width, top + length),
                              width * 0.5f, width * 0.5f),
            brush);
    }

    bool ApplyFluentWindowStyle(HWND window)
    {
        if (!window) return false;

        const CandidateTheme theme = CandidateTheme::FromSystem();

        // The border and backdrop are DWM's, and it assumes light unless told.
        const BOOL dark = theme.darkMode ? TRUE : FALSE;
        DwmSetWindowAttribute(window, kDwmwaUseImmersiveDarkMode, &dark, sizeof(dark));

        if (theme.highContrast)
        {
            const COLORREF border = GetSysColor(COLOR_WINDOWTEXT);
            DwmSetWindowAttribute(window, kDwmwaBorderColor, &border, sizeof(border));
        }

        const DWORD backdrop = kDwmsbtTransientWindow;
        DwmSetWindowAttribute(window, kDwmwaSystemBackdropType, &backdrop, sizeof(backdrop));

        const DWORD corner = kDwmwcpRound;
        return SUCCEEDED(DwmSetWindowAttribute(window, kDwmwaWindowCornerPreference,
                                               &corner, sizeof(corner)));
    }

    UINT DpiForWindow(HWND window)
    {
        // Looked up rather than imported: it is Windows 10 1607 and later, and a
        // missing import would keep this DLL from loading at all.
        typedef UINT (WINAPI* GetDpiForWindowFunction)(HWND);
        const HMODULE user32 = GetModuleHandleW(L"user32.dll");
        if (user32 && window)
        {
            const GetDpiForWindowFunction getDpiForWindow =
                reinterpret_cast<GetDpiForWindowFunction>(
                    GetProcAddress(user32, "GetDpiForWindow"));
            const UINT dpi = getDpiForWindow ? getDpiForWindow(window) : 0;
            if (dpi != 0) return dpi;
        }

        UINT dpi = 96;
        const HDC screen = GetDC(nullptr);
        if (screen)
        {
            const int screenDpi = GetDeviceCaps(screen, LOGPIXELSY);
            if (screenDpi > 0) dpi = static_cast<UINT>(screenDpi);
            ReleaseDC(nullptr, screen);
        }
        return dpi;
    }
}
