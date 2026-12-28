// Candidate window drawing with Direct2D + DirectWrite (decisions 0011 / 0012).
//
// Replaces the sample's ExtTextOut/FillRect painting. DirectWrite matters here
// beyond looks: it shapes and measures Japanese properly, where the GDI path
// positioned everything on a grid of `tmAveCharWidth` cells and assumed every
// glyph fit one.
//
// STEP ONE OF TWO. This draws onto the window's HDC through an
// ID2D1DCRenderTarget, so the existing WM_PAINT plumbing keeps working.
// Decision 0011 wants DirectComposition, which needs a differently created
// window (WS_EX_NOREDIRECTIONBITMAP and a visual tree) and touches BaseWindow.
// Everything below the render target — layout, text formats, brushes, the
// drawing itself — carries over unchanged when that happens.

#pragma once

#include <windows.h>
#include <d2d1.h>
#include <dwrite.h>

#include <string>
#include <vector>

#include "CandidateTheme.h"
#include "CandidateSurface.h"

namespace Ohagey
{
    struct CandidateRow
    {
        // The digit the user presses to pick this candidate.
        std::wstring label;
        std::wstring text;
        bool selected = false;
    };

    // One page, and where it sits in the whole list.
    struct CandidateView
    {
        std::vector<CandidateRow> rows;
        // Index of rows[0] in the whole list, and the length of that list. A
        // scroll thumb is drawn when there is more than what `rows` holds.
        size_t first = 0;
        size_t total = 0;
        // For a window nothing else frames: see ApplyFluentWindowStyle.
        bool drawBorder = false;
    };

    class CandidateRenderer
    {
    public:
        CandidateRenderer() = default;
        ~CandidateRenderer();

        CandidateRenderer(const CandidateRenderer&) = delete;
        CandidateRenderer& operator=(const CandidateRenderer&) = delete;

        // Creates the device-independent resources. Failing is survivable: the
        // caller falls back to the GDI path rather than leaving the user
        // without a candidate window.
        bool Initialize();
        void Release();
        bool IsAvailable() const
        {
            return _dwriteFactory != nullptr && _d2dFactory != nullptr
                && _textFormat != nullptr && _labelFormat != nullptr;
        }

        // Lays everything out for a monitor's DPI. Rebuilds the text formats only
        // when the value changes. False means nothing can be drawn.
        bool SetDpi(UINT dpi);

        // Draws the whole window onto a window DC. `bounds` is in pixels,
        // client-relative. The fallback path; see CandidateSurface.h.
        bool Draw(HDC dc, const RECT& bounds, const CandidateView& view);

        // Draws onto a DirectComposition surface (decision 0011).
        bool Draw(CandidateSurface& surface, const CandidateView& view);

        // Draws into any Direct2D target, which is the whole of what this class
        // does; the two `Draw` overloads above differ only in where the target
        // comes from. Public so a harness can point it at its own target.
        void DrawInto(ID2D1RenderTarget* target, const SIZE& size,
                      const CandidateView& view, const CandidateTheme& theme);

        // ── Geometry, in whole physical pixels ──────────────────────────────
        //
        // Whole pixels because the window's hit testing uses the same numbers.
        // A fractional row height here and a rounded one there drift apart down
        // the list, until a click near the bottom picks the row above.

        int RowHeight() const { return _rowHeight; }

        // Where the first row starts, below the window's padding.
        int RowsTop() const;

        // The client size for `rowCount` rows whose widest text is `textWidth`.
        SIZE WindowSize(int textWidth, int rowCount, bool scrollable) const;

        // Width needed to show the text without trimming it.
        int MeasureTextWidth(const wchar_t* text, size_t length) const;

        // The widest a candidate is allowed to make the window. Anything longer
        // is trimmed with an ellipsis.
        int MaxTextWidth() const;

    private:
        bool EnsureTextFormats();
        void ReleaseTextFormats();
        int Pixels(float dips) const;
        void DrawRow(ID2D1RenderTarget* target, ID2D1SolidColorBrush* brush,
                     const CandidateRow& row, const D2D1_RECT_F& bounds,
                     const CandidateTheme& theme);
        void DrawScrollThumb(ID2D1RenderTarget* target, ID2D1SolidColorBrush* brush,
                             const SIZE& size, const CandidateView& view,
                             const CandidateTheme& theme);

        ID2D1Factory* _d2dFactory = nullptr;
        IDWriteFactory* _dwriteFactory = nullptr;
        ID2D1DCRenderTarget* _target = nullptr;
        IDWriteTextFormat* _textFormat = nullptr;
        IDWriteTextFormat* _labelFormat = nullptr;
        UINT _dpi = 96;
        int _rowHeight = 0;
    };

    // Asks DWM for rounded corners and a Fluent backdrop (decision 0012).
    //
    // All of it is Windows 11; on anything older DwmSetWindowAttribute fails and
    // the window keeps square corners. Returns whether DWM took the corners on,
    // because it draws the thin border and the shadow along with them — without
    // it, a window that has no frame of its own needs `drawBorder`.
    bool ApplyFluentWindowStyle(HWND window);

    // The DPI `window` is laid out at: its monitor's where the host application
    // is per-monitor aware, and whatever Windows is scaling from where it is not.
    UINT DpiForWindow(HWND window);
}
