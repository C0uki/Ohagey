// THIS CODE AND INFORMATION IS PROVIDED "AS IS" WITHOUT WARRANTY OF
// ANY KIND, EITHER EXPRESSED OR IMPLIED, INCLUDING BUT NOT LIMITED TO
// THE IMPLIED WARRANTIES OF MERCHANTABILITY AND/OR FITNESS FOR A
// PARTICULAR PURPOSE.
//
// Copyright (c) Microsoft Corporation. All rights reserved


#pragma once

namespace Ohagey { class CandidateRenderer; class CandidateSurface; }

#include "private.h"
#include "BaseWindow.h"
#include "ShadowWindow.h"
#include "ScrollBarWindow.h"
#include "SampleIMEBaseStructure.h"

enum CANDWND_ACTION
{
    CAND_ITEM_SELECT
};

typedef HRESULT (*CANDWNDCALLBACK)(void *pv, enum CANDWND_ACTION action);

class CCandidateWindow : public CBaseWindow
{
public:
    CCandidateWindow(_In_ CANDWNDCALLBACK pfnCallback, _In_ void *pv, _In_ CCandidateRange *pIndexRange, _In_ BOOL isStoreAppMode);
    virtual ~CCandidateWindow();

    BOOL _Create(ATOM atom, _In_ UINT wndWidth, _In_opt_ HWND parentWndHandle);

    void _Move(int x, int y);
    void _Show(BOOL isShowWnd);

    // [Ohagey] Hides CBaseWindow's, to remember the text the window is placed
    // against. The window is resized to its candidates after it was placed, and
    // one that opened above the text has to move as well as change height.
    HRESULT _GetWindowExtent(_In_ const RECT *prcTextExtent, _In_opt_ RECT *prcCandidateExtent, _Inout_ POINT *pptCandidate);

    VOID _SetTextColor(_In_ COLORREF crColor, _In_ COLORREF crBkColor);
    VOID _SetFillColor(_In_ HBRUSH hBrush);

    LRESULT CALLBACK _WindowProcCallback(_In_ HWND wndHandle, UINT uMsg, _In_ WPARAM wParam, _In_ LPARAM lParam);
    void _OnPaint(_In_ HDC dcHandle, _In_ PAINTSTRUCT *pps);
    void _OnLButtonDown(POINT pt);
    void _OnLButtonUp(POINT pt);
    void _OnMouseMove(POINT pt);
    void _OnVScroll(DWORD dwSB, _In_ DWORD nPos);

    void _AddString(_Inout_ CCandidateListItem *pCandidateItem, _In_ BOOL isAddFindKeyCode);
    void _ClearList();
    UINT _GetCount()
    {
        return _candidateList.Count();
    }
    UINT _GetSelection()
    {
        return _currentSelection;
    }
    void _SetScrollInfo(_In_ int nMax, _In_ int nPage);

    DWORD _GetCandidateString(_In_ int iIndex, _Outptr_result_maybenull_z_ const WCHAR **ppwchCandidateString);
    DWORD _GetSelectedCandidateString(_Outptr_result_maybenull_ const WCHAR **ppwchCandidateString);

    BOOL _MoveSelection(_In_ int offSet, _In_ BOOL isNotify);
    BOOL _SetSelection(_In_ int iPage, _In_ BOOL isNotify);
    void _SetSelection(_In_ int nIndex);
    BOOL _MovePage(_In_ int offSet, _In_ BOOL isNotify);
    BOOL _SetSelectionInPage(int nPos);

    HRESULT _GetPageIndex(UINT *pIndex, _In_ UINT uSize, _Inout_ UINT *puPageCnt);
    HRESULT _SetPageIndex(UINT *pIndex, _In_ UINT uPageCnt);
    HRESULT _GetCurrentPage(_Inout_ UINT *pCurrentPage);
    HRESULT _GetCurrentPage(_Inout_ int *pCurrentPage);

private:
    void _HandleMouseMsg(_In_ UINT mouseMsg, _In_ POINT point);
    // [Ohagey] Direct2D/DirectWrite paint path (decisions 0011 / 0012).
    // Returns FALSE when it cannot draw, so _OnPaint falls back to _DrawList.
    BOOL _DrawListWithDirectWrite(_In_ HDC dcHandle, _In_ PAINTSTRUCT *pps);

    // [Ohagey] Creates the renderer on first use. FALSE means the GDI path.
    BOOL _EnsureRenderer();

    // [Ohagey] Sizes the window to its candidates at `dpi`; see _ResizeWindow.
    void _ApplyLayout(_In_ UINT dpi);

    // [Ohagey] The row of the current page under a client point, or -1.
    int _RowFromPoint(_In_ POINT pt);

    void _DrawList(_In_ HDC dcHandle, _In_ UINT iIndex, _In_ RECT *prc);
    void _DrawBorder(_In_ HWND wndHandle, _In_ int cx);
    BOOL _SetSelectionOffset(_In_ int offSet);
    BOOL _AdjustPageIndexForSelection();
    HRESULT _CurrentPageHasEmptyItems(_Inout_ BOOL *pfHasEmptyItems);

	// LightDismiss feature support, it will fire messages lightdismiss-related to the light dismiss layout.
    void _FireMessageToLightDismiss(_In_ HWND wndHandle, _In_ WINDOWPOS *pWndPos);

    BOOL _CreateMainWindow(ATOM atom, _In_opt_ HWND parentWndHandle);
    BOOL _CreateBackGroundShadowWindow();
    BOOL _CreateVScrollWindow();

    HRESULT _AdjustPageIndex(_Inout_ UINT & currentPage, _Inout_ UINT & currentPageIndex);

    void _ResizeWindow();
    void _DeleteShadowWnd();
    void _DeleteVScrollBarWnd();

    friend COLORREF _AdjustTextColor(_In_ COLORREF crColor, _In_ COLORREF crBkColor);

private:
    UINT _currentSelection;
    CSampleImeArray<CCandidateListItem> _candidateList;
    CSampleImeArray<UINT> _PageIndex;

    COLORREF _crTextColor;
    COLORREF _crBkColor;
    HBRUSH _brshBkColor;

    TEXTMETRIC _TextMetric;
    int _cyRow;
    int _cyRowsTop;         // [Ohagey] where the first row starts
    int _cxScrollBar;       // [Ohagey] what the sample's scroll bar takes, or 0
    int _cxTitle;
    UINT _wndWidth;

    CCandidateRange* _pIndexRange;

    CANDWNDCALLBACK _pfnCallback;
    void* _pObj;

    CShadowWindow* _pShadowWnd;
    CScrollBarWindow* _pVScrollBarWnd;

    // ── Ohagey ──────────────────────────────────────────────────────────────
    // Direct2D/DirectWrite renderer, created on first paint. Null while it has
    // not been needed yet or after it failed to start; `_rendererUnavailable`
    // tells those two apart so a failure is not retried on every paint.
    Ohagey::CandidateRenderer* _pRenderer;
    BOOL _rendererUnavailable;

    // DirectComposition surface (decision 0011). Non-null when the window was
    // created for composition; null when we fell back to the HDC path.
    //
    // Built before the window, not after: WS_EX_NOREDIRECTIONBITMAP has to be
    // decided at CreateWindowEx time, and a window created with it cannot be
    // drawn to by GDI if composition later turns out not to work.
    Ohagey::CandidateSurface* _pSurface;

    // Neither the window style nor DWM frames this window, so we draw the edge.
    BOOL _drawOwnBorder;

    // The text the window was last placed against, and where that put it. Only
    // good while the window is still there: _Move drops it otherwise.
    BOOL _hasTextExtent;
    RECT _textExtent;
    POINT _fitPoint;

    // Resizing can cross to a monitor with another DPI, which resizes again.
    BOOL _isResizing;

    BOOL _dontAdjustOnEmptyItemPage;
    BOOL _isStoreAppMode;
};
