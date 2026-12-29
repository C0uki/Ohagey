//! The candidate window itself: what it is made of, where it is, and clicks.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::{Mutex, PoisonError};

use ohagey_core::candidates::Candidates;
use ohagey_core::placement::{Area, beside};
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Direct2D::Common::{D2D1_ALPHA_MODE_IGNORE, D2D1_PIXEL_FORMAT};
use windows::Win32::Graphics::Direct2D::{
    D2D1_RENDER_TARGET_PROPERTIES, D2D1_RENDER_TARGET_USAGE_GDI_COMPATIBLE, ID2D1RenderTarget,
};
use windows::Win32::Graphics::Dwm::{
    DWMSBT_TRANSIENTWINDOW, DWMWA_BORDER_COLOR, DWMWA_SYSTEMBACKDROP_TYPE, DWMWA_USE_IMMERSIVE_DARK_MODE,
    DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DWMWINDOWATTRIBUTE, DwmSetWindowAttribute,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::{
    BeginPaint, COLOR_WINDOWTEXT, EndPaint, GetMonitorInfoW, GetSysColor, HDC, InvalidateRect,
    MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromRect, MonitorFromWindow, PAINTSTRUCT, ScreenToClient,
};
use windows::Win32::UI::Accessibility::NotifyWinEvent;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, Result, w};

use crate::apartment::Slot;
use crate::appearance;
use crate::guard::guard;
use crate::log::log;
use crate::module;
use crate::painter::{Layout, Painter, Size};
use crate::surface::{Device, Surface};

const CLASS: PCWSTR = w!("Ohagey.Candidates");

/// The class of the window, for as long as there is one. Windows would keep it
/// after the DLL is unloaded, with a pointer into where the DLL was.
struct Class;

static WINDOWS: Mutex<usize> = Mutex::new(0);

impl Class {
    fn register() -> Result<Self> {
        let mut windows = WINDOWS.lock().unwrap_or_else(PoisonError::into_inner);
        if *windows == 0 {
            let class = WNDCLASSEXW {
                cbSize: size_of::<WNDCLASSEXW>() as u32,
                style: CS_IME | CS_HREDRAW | CS_VREDRAW,
                lpfnWndProc: Some(procedure),
                hInstance: instance()?,
                lpszClassName: CLASS,
                ..Default::default()
            };
            // SAFETY: complete, and the procedure is there until `drop`.
            if unsafe { RegisterClassExW(&class) } == 0 {
                return Err(windows::core::Error::from_thread());
            }
        }
        *windows += 1;
        Ok(Self)
    }
}

impl Drop for Class {
    fn drop(&mut self) {
        let mut windows = WINDOWS.lock().unwrap_or_else(PoisonError::into_inner);
        *windows -= 1;
        if *windows == 0 {
            // SAFETY: the last window is gone.
            let _ = instance().and_then(|instance| unsafe { UnregisterClassW(CLASS, Some(instance)) });
        }
    }
}

fn instance() -> Result<HINSTANCE> {
    Ok(HINSTANCE(module::handle()?.0))
}

type Clicked = Box<dyn Fn(usize)>;

struct State {
    window: Cell<HWND>,
    painter: Painter,
    /// Drawn by the compositor, and so impossible to draw with GDI.
    is_composed: bool,
    surface: Slot<Rc<Surface>>,
    /// Nothing else draws a frame around it.
    draws_border: Cell<bool>,
    layout: Slot<Rc<Layout>>,
    candidates: Slot<Rc<Candidates>>,
    /// The text that it belongs to, on the screen.
    text: Cell<Option<RECT>>,
    is_fitting: Cell<bool>,
    clicked: Clicked,
}

/// Goes away when dropped.
pub struct Popup {
    state: Rc<State>,
    _class: Class,
}

// SAFETY, for every `unsafe` below: the window is ours and alive until `Popup`
// is dropped, and pointers are to values that outlive the call.
impl Popup {
    /// Not visible yet. `clicked` gets a position in the whole list.
    pub fn new(owner: Option<HWND>, candidates: Candidates, clicked: Clicked) -> Result<Self> {
        let class = Class::register()?;
        let painter = Painter::new()?;
        let device = Device::new(&painter.direct2d)
            .inspect_err(|error| log!("candidates: no compositor, {}", error.code()))
            .ok();

        let mut extended = WS_EX_TOPMOST | WS_EX_TOOLWINDOW;
        let mut style = WS_POPUP;
        if device.is_some() {
            extended |= WS_EX_NOREDIRECTIONBITMAP;
        } else {
            style |= WS_BORDER;
        }
        let state = Rc::new(State {
            window: Cell::default(),
            painter,
            is_composed: device.is_some(),
            surface: Slot::default(),
            draws_border: Cell::default(),
            layout: Slot::default(),
            candidates: Slot::default(),
            text: Cell::default(),
            is_fitting: Cell::default(),
            clicked,
        });
        state.candidates.set(Some(Rc::new(candidates)));
        let window = unsafe {
            CreateWindowExW(extended, CLASS, None, style, 0, 0, 0, 0, owner, None, Some(instance()?), None)?
        };
        state.window.set(window);
        let popup = Self { state, _class: class };
        unsafe { SetWindowLongPtrW(window, GWLP_USERDATA, Rc::as_ptr(&popup.state) as isize) };

        let is_framed = frame(window);
        popup.state.draws_border.set(popup.state.is_composed && !is_framed);
        popup.state.fit()?;
        if let Some(device) = device {
            // If this fails it is tried again when there is something to draw.
            let surface = device.show_on(window, popup.state.size()?);
            popup.state.surface.set(surface.ok().map(Rc::new));
        }
        Ok(popup)
    }

    /// The same list, with another one chosen.
    pub fn choose(&self, candidates: Candidates) {
        self.state.candidates.set(Some(Rc::new(candidates)));
        self.state.redraw();
    }

    pub fn put_beside(&self, text: RECT) {
        if self.state.text.replace(Some(text)) != Some(text)
            && let Err(error) = self.state.fit()
        {
            log!("candidates: not placed, {}", error.code());
        }
    }

    pub fn show(&self, visible: bool) {
        let how = if visible { SW_SHOWNA } else { SW_HIDE };
        let _ = unsafe { ShowWindow(self.state.window.get(), how) };
    }

    pub fn is_visible(&self) -> bool {
        unsafe { IsWindowVisible(self.state.window.get()) }.as_bool()
    }
}

impl Drop for Popup {
    fn drop(&mut self) {
        let window = self.state.window.get();
        // Windows destroys it along with the window that owns it.
        if !window.is_invalid() {
            let _ = unsafe { DestroyWindow(window) };
        }
    }
}

impl State {
    fn redraw(&self) {
        let _ = unsafe { InvalidateRect(Some(self.window.get()), None, false) };
    }

    fn size(&self) -> Result<Size> {
        let mut client = RECT::default();
        unsafe { GetClientRect(self.window.get(), &mut client)? };
        Ok(Size { width: client.right, height: client.bottom })
    }

    fn layout(&self, dpi: u32) -> Result<Rc<Layout>> {
        if let Some(layout) = self.layout.get().filter(|layout| layout.dpi == dpi) {
            return Ok(layout);
        }
        let layout = Rc::new(self.painter.layout(dpi)?);
        self.layout.set(Some(layout.clone()));
        Ok(layout)
    }

    /// Makes it as large as the candidates need, and puts it next to the text.
    fn fit(&self) -> Result<()> {
        if self.is_fitting.replace(true) {
            return Ok(());
        }
        // Moving it may put it on a screen that is finer or less fine. Twice at
        // most: across the border between two it might never settle.
        let mut fitted = Ok(());
        for _ in 0..2 {
            let dpi = self.dpi();
            fitted = self.fit_at(dpi);
            if fitted.is_err() || self.dpi() == dpi {
                break;
            }
        }
        self.is_fitting.set(false);
        fitted
    }

    fn dpi(&self) -> u32 {
        // 0 for a window that is gone.
        unsafe { GetDpiForWindow(self.window.get()) }.max(96)
    }

    fn fit_at(&self, dpi: u32) -> Result<()> {
        let Some(candidates) = self.candidates.get() else { return Ok(()) };
        let window = self.window.get();
        let size = self.layout(dpi)?.window(candidates.words());

        let mut around = RECT { left: 0, top: 0, right: size.width, bottom: size.height };
        let mut monitor = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let text = self.text.get();
        unsafe {
            let style = WINDOW_STYLE(GetWindowLongPtrW(window, GWL_STYLE) as u32);
            let extended = WINDOW_EX_STYLE(GetWindowLongPtrW(window, GWL_EXSTYLE) as u32);
            AdjustWindowRectEx(&mut around, style, false, extended)?;
            let nearest = match &text {
                Some(text) => MonitorFromRect(text, MONITOR_DEFAULTTONEAREST),
                None => MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST),
            };
            GetMonitorInfoW(nearest, &mut monitor).ok()?;
        }
        let screen = area(monitor.rcWork);
        // What does not fit any more ends in an ellipsis.
        let width = (around.right - around.left).min(screen.right - screen.left);
        let height = around.bottom - around.top;
        let (x, y, stay) = match text {
            Some(text) => {
                let (x, y) = beside(area(text), screen, width, height);
                (x, y, SET_WINDOW_POS_FLAGS(0))
            }
            None => (0, 0, SWP_NOMOVE),
        };
        unsafe { SetWindowPos(window, None, x, y, width, height, SWP_NOACTIVATE | SWP_NOZORDER | stay) }
    }

    fn paint(&self) -> Result<()> {
        let mut paint = PAINTSTRUCT::default();
        let window = self.window.get();
        let context = unsafe { BeginPaint(window, &mut paint) };
        let drawn = self.draw(context);
        let _ = unsafe { EndPaint(window, &paint) };
        drawn
    }

    fn draw(&self, context: HDC) -> Result<()> {
        let Some(candidates) = self.candidates.get() else { return Ok(()) };
        let size = self.size()?;
        let layout = self.layout(self.dpi())?;
        let theme = appearance::theme();
        let border = self.draws_border.get();
        let draw = |target: &ID2D1RenderTarget| layout.draw(target, size, &candidates, &theme, border);

        if !self.is_composed {
            return self.draw_with_gdi(context, size, draw);
        }
        // Taken, so that one that fails is not used again.
        if let Some(surface) = self.surface.take()
            && surface.draw(size, draw).is_ok()
        {
            self.surface.set(Some(surface));
            return Ok(());
        }
        let surface = Device::new(&self.painter.direct2d)?.show_on(self.window.get(), size)?;
        surface.draw(size, draw)?;
        self.surface.set(Some(Rc::new(surface)));
        Ok(())
    }

    /// Where there is no compositor to be had. It looks the same but for the
    /// transparency.
    fn draw_with_gdi(
        &self,
        context: HDC,
        size: Size,
        draw: impl Fn(&ID2D1RenderTarget) -> Result<()>,
    ) -> Result<()> {
        let properties = D2D1_RENDER_TARGET_PROPERTIES {
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_IGNORE,
            },
            usage: D2D1_RENDER_TARGET_USAGE_GDI_COMPATIBLE,
            ..Default::default()
        };
        let all = RECT { left: 0, top: 0, right: size.width, bottom: size.height };
        unsafe {
            let target = self.painter.direct2d.CreateDCRenderTarget(&properties)?;
            target.BindDC(context, &all)?;
            target.BeginDraw();
            let drawn = draw(&target);
            drawn.and(target.EndDraw(None, None))
        }
    }

    /// Which one of the whole list is at this point of the window.
    fn at(&self, point: POINT) -> Option<usize> {
        let size = self.size().ok()?;
        if !(0..size.width).contains(&point.x) {
            return None;
        }
        let candidates = self.candidates.get()?;
        let (first, page) = candidates.page();
        let row = self.layout.get()?.row_at(point.y)?;
        (row < page.len()).then_some(first + row)
    }

    /// Nothing if Windows should do what it usually does.
    fn receive(&self, message: u32, second: LPARAM) -> Option<LRESULT> {
        match message {
            WM_PAINT => {
                if let Err(error) = self.paint() {
                    log!("candidates: not drawn, {}", error.code());
                }
                Some(LRESULT(0))
            }
            // All of it is painted.
            WM_ERASEBKGND => Some(LRESULT(1)),
            WM_DPICHANGED => {
                // The size that Windows suggests is the old one, scaled. Text
                // does not scale exactly.
                let _ = self.fit();
                self.redraw();
                Some(LRESULT(0))
            }
            WM_SETCURSOR => {
                let mut point = POINT::default();
                unsafe {
                    let _ = GetCursorPos(&mut point);
                    let _ = ScreenToClient(self.window.get(), &mut point);
                    let shape = if self.at(point).is_some() { IDC_HAND } else { IDC_ARROW };
                    SetCursor(LoadCursorW(None, shape).ok());
                }
                Some(LRESULT(1))
            }
            WM_LBUTTONDOWN => {
                let [x, y] = [second.0, second.0 >> 16].map(|half| i32::from(half as i16));
                if let Some(index) = self.at(POINT { x, y }) {
                    // This may well be the end of the window.
                    (self.clicked)(index);
                }
                Some(LRESULT(0))
            }
            // The application must keep the focus, or there is nothing to type
            // into.
            WM_MOUSEACTIVATE => Some(LRESULT(MA_NOACTIVATE as isize)),
            WM_POINTERACTIVATE => Some(LRESULT(PA_NOACTIVATE as isize)),
            WM_WINDOWPOSCHANGED => {
                // SAFETY: what this message carries.
                self.announce(unsafe { &*(second.0 as *const WINDOWPOS) }.flags);
                None
            }
            _ => None,
        }
    }

    /// The Start menu and the like close when a window appears over them, but
    /// not for the window of an input method that says so.
    fn announce(&self, flags: SET_WINDOW_POS_FLAGS) {
        let window = self.window.get();
        let event = if flags.contains(SWP_SHOWWINDOW) {
            EVENT_OBJECT_IME_SHOW
        } else if flags.contains(SWP_HIDEWINDOW) {
            EVENT_OBJECT_IME_HIDE
        } else if unsafe { IsWindowVisible(window) }.as_bool() {
            EVENT_OBJECT_IME_CHANGE
        } else {
            return;
        };
        unsafe { NotifyWinEvent(event, window, OBJID_CLIENT.0, CHILDID_SELF as i32) };
    }
}

fn area(rectangle: RECT) -> Area {
    let RECT { left, top, right, bottom } = rectangle;
    Area { left, top, right, bottom }
}

/// Asks for the round corners of Windows 11, which come with a thin border and
/// a shadow. False on Windows 10, which has none of it.
fn frame(window: HWND) -> bool {
    let set = |what: DWMWINDOWATTRIBUTE, value: u32| unsafe {
        DwmSetWindowAttribute(window, what, (&raw const value).cast(), size_of::<u32>() as u32)
    };
    let _ = set(DWMWA_USE_IMMERSIVE_DARK_MODE, appearance::theme().dark.into());
    if appearance::is_high_contrast() {
        let _ = set(DWMWA_BORDER_COLOR, unsafe { GetSysColor(COLOR_WINDOWTEXT) });
    }
    let _ = set(DWMWA_SYSTEMBACKDROP_TYPE, DWMSBT_TRANSIENTWINDOW.0 as u32);
    set(DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND.0 as u32).is_ok()
}

unsafe extern "system" fn procedure(window: HWND, message: u32, first: WPARAM, second: LPARAM) -> LRESULT {
    let received = guard(None, || {
        let state = unsafe { GetWindowLongPtrW(window, GWLP_USERDATA) } as *const State;
        // Before it is set, and after it is cleared.
        if state.is_null() {
            return None;
        }
        // Held on to, because a click ends with the window destroyed.
        // SAFETY: `Popup` holds one for as long as this is set.
        let state = unsafe {
            Rc::increment_strong_count(state);
            Rc::from_raw(state)
        };
        if message == WM_NCDESTROY {
            unsafe { SetWindowLongPtrW(window, GWLP_USERDATA, 0) };
            state.window.set(HWND::default());
        }
        state.receive(message, second)
    });
    // SAFETY: just as they came.
    received.unwrap_or_else(|| unsafe { DefWindowProcW(window, message, first, second) })
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use windows::Win32::Graphics::Gdi::UpdateWindow;

    use super::*;

    fn candidates(selected: usize) -> Candidates {
        let mut list = Candidates::new((0..13).map(|n| format!("候補{n}")).collect()).expect("not empty");
        assert!(list.select(selected));
        list
    }

    fn click(window: HWND, x: i32, y: i32) {
        let point = LPARAM(((y << 16) | (x & 0xFFFF)) as isize);
        unsafe { SendMessageW(window, WM_LBUTTONDOWN, None, Some(point)) };
    }

    #[test]
    fn it_is_drawn_beside_the_text_and_can_be_clicked() {
        let clicks = Rc::new(RefCell::new(vec![]));
        let seen = clicks.clone();
        let popup = Popup::new(None, candidates(0), Box::new(move |index| seen.borrow_mut().push(index)))
            .unwrap_or_else(|error| panic!("{}", error.code()));
        let window = popup.state.window.get();
        assert!(!popup.is_visible());

        popup.put_beside(RECT { left: 100, top: 100, right: 160, bottom: 120 });
        popup.show(true);
        assert!(popup.is_visible());
        let mut place = RECT::default();
        unsafe { GetWindowRect(window, &mut place) }.expect("a window");
        assert_eq!((place.left, place.top), (100, 120));

        popup.state.paint().unwrap_or_else(|error| panic!("not drawn: {}", error.code()));
        assert_eq!(popup.state.is_composed, popup.state.surface.get().is_some());

        let layout = popup.state.layout.get().expect("measured");
        let row = |row: i32| layout.rows_top() + layout.row_height * row + layout.row_height / 2;
        click(window, 20, row(3));
        popup.choose(candidates(11));
        let _ = unsafe { UpdateWindow(window) };
        click(window, 20, row(2));
        // Where there is nothing on the last page, and outside.
        click(window, 20, row(3));
        click(window, -5, row(0));
        click(window, 20, 0);
        assert_eq!(*clicks.borrow(), [3, 12]);

        drop(popup);
        assert!(!unsafe { IsWindow(Some(window)) }.as_bool());
    }

    #[test]
    fn a_click_may_be_the_end_of_it() {
        let popup: Rc<Slot<Rc<Popup>>> = Rc::default();
        let inner = popup.clone();
        let made = Popup::new(None, candidates(0), Box::new(move |_| drop(inner.take())))
            .unwrap_or_else(|error| panic!("{}", error.code()));
        let window = made.state.window.get();
        let layout = made.state.layout.get().expect("measured");
        popup.set(Some(Rc::new(made)));
        click(window, 20, layout.rows_top() + 5);
        assert!(popup.get().is_none());
        assert!(!unsafe { IsWindow(Some(window)) }.as_bool());
    }

    #[test]
    fn it_can_do_without_the_compositor() {
        let popup = Popup::new(None, candidates(0), Box::new(|_| ()))
            .unwrap_or_else(|error| panic!("{}", error.code()));
        let size = popup.state.size().expect("a size");
        let theme = appearance::theme();
        let layout = popup.state.layout.get().expect("measured");
        // SAFETY: made and deleted here.
        unsafe {
            use windows::Win32::Graphics::Gdi::*;
            let context = CreateCompatibleDC(None);
            let screen = GetDC(None);
            let bitmap = CreateCompatibleBitmap(screen, size.width, size.height);
            let before = SelectObject(context, bitmap.into());
            let drawn = popup.state.draw_with_gdi(context, size, |target| {
                layout.draw(target, size, &candidates(0), &theme, false)
            });
            assert!(drawn.is_ok(), "{}", drawn.expect_err("failed").code());
            SelectObject(context, before);
            let _ = DeleteObject(bitmap.into());
            ReleaseDC(None, screen);
            let _ = DeleteDC(context);
        }
    }
}
