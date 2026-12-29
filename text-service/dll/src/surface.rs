//! What the candidate window is drawn on: a swap chain that the compositor
//! shows directly (decision 0011). It has real transparency, and is not copied
//! once more on the way as a GDI window is.

use std::cell::Cell;
use std::mem::ManuallyDrop;

use windows::Win32::Foundation::{HMODULE, HWND};
use windows::Win32::Graphics::Direct2D::Common::{D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_PIXEL_FORMAT};
use windows::Win32::Graphics::Direct2D::{
    D2D1_BITMAP_OPTIONS_CANNOT_DRAW, D2D1_BITMAP_OPTIONS_TARGET, D2D1_BITMAP_PROPERTIES1,
    D2D1_DEVICE_CONTEXT_OPTIONS_NONE, ID2D1DeviceContext, ID2D1Factory1, ID2D1RenderTarget,
};
use windows::Win32::Graphics::Direct3D::{D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP};
use windows::Win32::Graphics::Direct3D11::{
    D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_SDK_VERSION, D3D11CreateDevice, ID3D11Device,
};
use windows::Win32::Graphics::DirectComposition::{
    DCompositionCreateDevice, IDCompositionDevice, IDCompositionTarget, IDCompositionVisual,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_ALPHA_MODE_PREMULTIPLIED, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_UNKNOWN, DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Dxgi::{
    DXGI_PRESENT, DXGI_SWAP_CHAIN_DESC1, DXGI_SWAP_CHAIN_FLAG, DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
    DXGI_USAGE_RENDER_TARGET_OUTPUT, IDXGIAdapter, IDXGIDevice, IDXGIFactory2, IDXGISurface, IDXGISwapChain1,
};
use windows::core::{Interface, Result};

use crate::painter::Size;

/// The part that needs no window. Whether there is one of these decides how the
/// window is made, and that cannot be changed afterwards.
pub struct Device {
    direct3d: ID3D11Device,
    context: ID2D1DeviceContext,
    swap_chains: IDXGIFactory2,
    compositor: IDCompositionDevice,
}

pub struct Surface {
    device: Device,
    swap_chain: IDXGISwapChain1,
    size: Cell<Size>,
    // These show it for as long as they live.
    _target: IDCompositionTarget,
    _visual: IDCompositionVisual,
}

// SAFETY, for every `unsafe` below: live objects, and pointers to values that
// outlive the call.
impl Device {
    pub fn new(direct2d: &ID2D1Factory1) -> Result<Self> {
        // On the processor if need be: some remote sessions have no adapter.
        let direct3d = [D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP].map(|kind| {
            let mut device = None;
            let made = unsafe {
                D3D11CreateDevice(
                    None::<&IDXGIAdapter>,
                    kind,
                    HMODULE::default(),
                    D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                    None,
                    D3D11_SDK_VERSION,
                    Some(&mut device),
                    None,
                    None,
                )
            };
            made.map(|()| device)
        });
        let [hardware, software] = direct3d;
        let direct3d: ID3D11Device =
            hardware.or(software)?.ok_or(windows::Win32::Foundation::E_UNEXPECTED)?;
        let dxgi: IDXGIDevice = direct3d.cast()?;
        unsafe {
            Ok(Self {
                context: direct2d
                    .CreateDevice(&dxgi)?
                    .CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?,
                swap_chains: dxgi.GetAdapter()?.GetParent()?,
                compositor: DCompositionCreateDevice(&dxgi)?,
                direct3d,
            })
        }
    }

    /// The window has to have been made with `WS_EX_NOREDIRECTIONBITMAP`.
    pub fn show_on(self, window: HWND, size: Size) -> Result<Surface> {
        let description = DXGI_SWAP_CHAIN_DESC1 {
            Width: size.width.max(1) as u32,
            Height: size.height.max(1) as u32,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
            BufferCount: 2,
            SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
            AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED,
            ..Default::default()
        };
        unsafe {
            let swap_chain =
                self.swap_chains.CreateSwapChainForComposition(&self.direct3d, &description, None)?;
            let target = self.compositor.CreateTargetForHwnd(window, true)?;
            let visual = self.compositor.CreateVisual()?;
            visual.SetContent(&swap_chain)?;
            target.SetRoot(&visual)?;
            self.compositor.Commit()?;
            Ok(Surface { device: self, swap_chain, size: Cell::new(size), _target: target, _visual: visual })
        }
    }
}

impl Surface {
    /// An error usually means that the display changed under it. It has to be
    /// made again then.
    pub fn draw(&self, size: Size, draw: impl FnOnce(&ID2D1RenderTarget) -> Result<()>) -> Result<()> {
        let context = &self.device.context;
        unsafe {
            if self.size.get() != size {
                let (width, height) = (size.width.max(1) as u32, size.height.max(1) as u32);
                self.swap_chain.ResizeBuffers(
                    0,
                    width,
                    height,
                    DXGI_FORMAT_UNKNOWN,
                    DXGI_SWAP_CHAIN_FLAG(0),
                )?;
                self.size.set(size);
            }
            let buffer: IDXGISurface = self.swap_chain.GetBuffer(0)?;
            let properties = D2D1_BITMAP_PROPERTIES1 {
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: 96.0,
                dpiY: 96.0,
                bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
                colorContext: ManuallyDrop::new(None),
            };
            let bitmap = context.CreateBitmapFromDxgiSurface(&buffer, Some(&properties))?;
            context.SetTarget(&bitmap);
            context.BeginDraw();
            let drawn = draw(context);
            let ended = context.EndDraw(None, None);
            // Nothing may hold on to the buffer when it is next resized.
            context.SetTarget(None);
            drawn.and(ended)?;
            // Without waiting for the screen: this is the thread that types.
            self.swap_chain.Present(0, DXGI_PRESENT(0)).ok()?;
            self.device.compositor.Commit()
        }
    }
}
