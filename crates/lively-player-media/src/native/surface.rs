//! What the desktop compositor shows in the player's window.

use super::view::Placed;
use crate::picture::Bitmap;
use crate::window::Hidden;
use windows::Win32::Foundation::{E_POINTER, HWND, POINT, RECT};
use windows::Win32::Graphics::Direct3D11::{ID3D11Device, ID3D11Texture2D};
use windows::Win32::Graphics::DirectComposition::*;
use windows::Win32::Graphics::Dxgi::Common::{DXGI_ALPHA_MODE_IGNORE, DXGI_FORMAT_B8G8R8A8_UNORM};
use windows::Win32::Graphics::Dxgi::{IDXGIDevice, IDXGISwapChain1};
use windows::core::{IUnknown, Interface, Result};

pub struct Surface {
    device: IDCompositionDesktopDevice,
    /// Makes surfaces, with a graphics device that can become another one.
    factory: Option<IDCompositionSurfaceFactory>,
    /// Holds a black area and the content above it.
    root: IDCompositionVisual2,
    black: IDCompositionVisual2,
    /// The size of the black area, if it is needed.
    uncovered: Option<(i32, i32)>,
    visual: IDCompositionVisual2,
    _target: IDCompositionTarget,
    picture: Option<(IDCompositionSurface, (i32, i32))>,
}

impl Surface {
    pub fn new(window: HWND) -> Result<Self> {
        // SAFETY: plain object creation for a window that outlives this value.
        unsafe {
            let device: IDCompositionDesktopDevice = DCompositionCreateDevice3(None::<&IUnknown>)?;
            let target = device.CreateTargetForHwnd(window, true)?;
            let root = device.CreateVisual()?;
            let black = device.CreateVisual()?;
            let visual = device.CreateVisual()?;
            target.SetRoot(&root)?;
            root.AddVisual(&visual, true, None)?;
            Ok(Self {
                device,
                factory: None,
                root,
                black,
                uncovered: None,
                visual,
                _target: target,
                picture: None,
            })
        }
    }

    /// Use this graphics device from now on, and nothing of the last one.
    pub fn draw_with(&mut self, device: &ID3D11Device) -> Result<()> {
        // SAFETY: live objects.
        unsafe {
            let device: IDXGIDevice = device.cast()?;
            self.factory = Some(self.device.CreateSurfaceFactory(&device)?);
        }
        self.picture = None;
        self.lay_black()
    }

    /// Show a swap chain that another thread fills.
    pub fn show(&mut self, chain: &IDXGISwapChain1) -> Result<()> {
        // SAFETY: live objects.
        unsafe {
            self.draw_with(&chain.GetDevice()?)?;
            self.visual.SetContent(chain)?;
            self.device.Commit()
        }
    }

    /// Wait until what was given is on the screen.
    pub fn wait(&self) {
        // SAFETY: a live device. A failure means that there is no screen to wait for.
        let _ = unsafe { self.device.WaitForCommitCompletion() };
    }

    /// Show the picture of a hidden window, which must stay until something else is shown. It covers
    /// everything, and nothing of the last graphics device is kept.
    pub fn show_window(&mut self, hidden: &Hidden) -> Result<()> {
        // SAFETY: live objects. Removing fails if it is not there.
        unsafe {
            let content = self.device.CreateSurfaceFromHwnd(hidden.hwnd())?;
            self.visual.SetContent(&content)?;
            let _ = self.root.RemoveVisual(&self.black);
            self.black.SetContent(None)?;
            (self.factory, self.picture) = (None, None);
            self.device.Commit()
        }
    }

    /// Show a picture, replacing the last one. With `changed` it differs only there.
    pub fn draw(&mut self, bitmap: &Bitmap, changed: Option<RECT>) -> Result<()> {
        let old = self.picture.as_ref().map(|(surface, _)| surface.clone());
        let surface = self.fill(bitmap, changed)?;
        // SAFETY: live objects.
        unsafe {
            if old.is_none_or(|old| old != surface) {
                self.visual.SetContent(&surface)?;
            }
            self.device.Commit()
        }
    }

    /// Black behind the content, for a window of this size that the content does not cover.
    pub fn black(&mut self, size: Option<(i32, i32)>) -> Result<()> {
        if size == self.uncovered {
            return Ok(());
        }
        self.uncovered = size;
        self.lay_black()
    }

    fn lay_black(&mut self) -> Result<()> {
        // SAFETY: live objects and scalar values. Removing fails if it is not there.
        unsafe {
            let _ = self.root.RemoveVisual(&self.black);
            // Without a device there is no content yet, and it comes here again.
            let (Some((width, height)), Some(_)) = (self.uncovered, &self.factory) else {
                return Ok(());
            };
            let picture = self.picture.take();
            let content = self.fill(
                &Bitmap {
                    width: 1,
                    height: 1,
                    pixels: vec![0, 0, 0, 255],
                },
                None,
            )?;
            self.picture = picture;
            self.black.SetContent(&content)?;
            let transform = self.device.CreateScaleTransform()?;
            transform.SetScaleX2(width as f32)?;
            transform.SetScaleY2(height as f32)?;
            self.black.SetBorderMode(DCOMPOSITION_BORDER_MODE_HARD)?;
            self.black.SetTransform(&transform)?;
            self.root.AddVisual(&self.black, false, &self.visual)
        }
    }

    /// Copy a picture to the compositor, into the last surface if the size is the same.
    fn fill(&mut self, bitmap: &Bitmap, changed: Option<RECT>) -> Result<IDCompositionSurface> {
        let size = (bitmap.width, bitmap.height);
        let mut area = RECT {
            left: 0,
            top: 0,
            right: size.0,
            bottom: size.1,
        };
        // SAFETY: the pixels cover the whole surface, and drawing ends before the commit.
        unsafe {
            let surface = match self.picture.take() {
                Some((surface, old)) if old == size => {
                    area = changed.unwrap_or(area);
                    if area.right <= area.left || area.bottom <= area.top {
                        self.picture = Some((surface.clone(), size));
                        return Ok(surface);
                    }
                    surface
                }
                _ => self.factory.as_ref().ok_or(E_POINTER)?.CreateSurface(
                    size.0 as u32,
                    size.1 as u32,
                    DXGI_FORMAT_B8G8R8A8_UNORM,
                    DXGI_ALPHA_MODE_IGNORE,
                )?,
            };
            let mut offset = POINT::default();
            let texture: ID3D11Texture2D = surface.BeginDraw(Some(&area), &mut offset)?;
            let copied = copy(&texture, offset, bitmap, area);
            surface.EndDraw()?;
            copied?;
            self.picture = Some((surface.clone(), size));
            Ok(surface)
        }
    }

    /// Turn, scale and move content of this size, whose pixels stay hard.
    pub fn place(&mut self, placed: &Placed, size: (i32, i32)) -> Result<()> {
        // The scale of the content as it lies before it is turned.
        let (across, down) = if placed.turns % 2 == 1 {
            (placed.scale.1, placed.scale.0)
        } else {
            placed.scale
        };
        let (width, height) = (size.0 as f32 * across, size.1 as f32 * down);
        // Where the axes of the content go, and its corner.
        let matrix = match placed.turns {
            1 => [[0.0, across], [-down, 0.0], [height, 0.0]],
            2 => [[-across, 0.0], [0.0, -down], [width, height]],
            3 => [[0.0, -across], [down, 0.0], [0.0, width]],
            _ => [[across, 0.0], [0.0, down], [0.0, 0.0]],
        };
        // SAFETY: live objects and scalar values.
        unsafe {
            let transform = self.device.CreateMatrixTransform()?;
            for (row, column, value) in elements(matrix) {
                transform.SetMatrixElement2(row, column, value)?;
            }
            self.visual.SetTransform(&transform)?;
            self.visual.SetBitmapInterpolationMode(
                DCOMPOSITION_BITMAP_INTERPOLATION_MODE_NEAREST_NEIGHBOR,
            )?;
            self.visual.SetBorderMode(DCOMPOSITION_BORDER_MODE_HARD)?;
            self.visual.SetOffsetX2(placed.offset.0)?;
            self.visual.SetOffsetY2(placed.offset.1)?;
            self.device.Commit()
        }
    }
}

/// The parts of a matrix with their places.
fn elements(matrix: [[f32; 2]; 3]) -> impl Iterator<Item = (i32, i32, f32)> {
    (0..6).map(move |i| (i / 2, i % 2, matrix[i as usize / 2][i as usize % 2]))
}

/// Copy a part of a picture into a texture at `offset`.
unsafe fn copy(
    texture: &ID3D11Texture2D,
    offset: POINT,
    bitmap: &Bitmap,
    area: RECT,
) -> Result<()> {
    use windows::Win32::Graphics::Direct3D11::D3D11_BOX;
    // SAFETY: the caller owns the texture for drawing; the box has the size of
    // the part, which lies in the bitmap.
    unsafe {
        let first = (area.top * bitmap.width + area.left) as usize * 4;
        let context = texture.GetDevice()?.GetImmediateContext()?;
        context.UpdateSubresource(
            texture,
            0,
            Some(&D3D11_BOX {
                left: offset.x as u32,
                top: offset.y as u32,
                front: 0,
                right: (offset.x + area.right - area.left) as u32,
                bottom: (offset.y + area.bottom - area.top) as u32,
                back: 1,
            }),
            bitmap.pixels[first..].as_ptr().cast(),
            bitmap.width as u32 * 4,
            0,
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::window::HostWindow;
    use windows::Win32::Graphics::Gdi::*;
    use windows::Win32::Storage::Xps::{PRINT_WINDOW_FLAGS, PrintWindow};

    /// Two points of a window as `0x00BBGGRR`.
    fn points(window: HWND, size: (i32, i32)) -> [u32; 2] {
        // SAFETY: the objects are made, used and released here.
        unsafe {
            let screen = GetDC(None);
            let memory = CreateCompatibleDC(Some(screen));
            let bitmap = CreateCompatibleBitmap(screen, size.0, size.1);
            let old = SelectObject(memory, bitmap.into());
            // 2 = PW_RENDERFULLCONTENT.
            let _ = PrintWindow(window, memory, PRINT_WINDOW_FLAGS(2));
            let _ = GdiFlush();
            let points = [(0, 0), (size.0 - 1, size.1 - 1)].map(|(x, y)| GetPixel(memory, x, y).0);
            SelectObject(memory, old);
            let _ = DeleteObject(bitmap.into());
            let _ = DeleteDC(memory);
            ReleaseDC(None, screen);
            points
        }
    }

    #[test]
    fn a_picture_is_shown_without_a_graphics_device() {
        let size = (320, 200);
        let host = HostWindow::composed("still", size, false).unwrap();
        host.show();
        let mut surface = Surface::new(host.hwnd()).unwrap();
        // Transparent zeros must not matter.
        let mut pixels = [50, 100, 200, 0].repeat((size.0 * size.1) as usize);
        pixels[..4].copy_from_slice(&[10, 20, 30, 0]);
        let picture = Bitmap {
            width: size.0,
            height: size.1,
            pixels,
        };
        let hidden = Hidden::new(&picture).unwrap();
        surface.show_window(&hidden).unwrap();
        let expected = [0x0A_141E, 0x32_64C8];
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while points(host.hwnd(), size) != expected && std::time::Instant::now() < deadline {
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert_eq!(points(host.hwnd(), size), expected);
    }

    fn references(device: &ID3D11Device) -> u32 {
        type Count = unsafe extern "system" fn(*mut std::ffi::c_void) -> u32;
        let raw = device.as_raw();
        // SAFETY: every COM object begins with its functions, of which the second adds a
        // reference and the third takes one away.
        unsafe {
            let functions = *raw.cast::<*const [Count; 3]>();
            ((*functions)[1])(raw);
            ((*functions)[2])(raw)
        }
    }

    #[test]
    fn a_hidden_picture_keeps_no_graphics_device() {
        let host = HostWindow::composed("still", (320, 200), false).unwrap();
        host.show();
        let mut surface = Surface::new(host.hwnd()).unwrap();
        let picture = Bitmap {
            width: 64,
            height: 64,
            pixels: vec![255; 64 * 64 * 4],
        };
        let device = crate::native::device(false).unwrap();
        let alone = references(&device);
        surface.black(Some((320, 200))).unwrap();
        surface.draw_with(&device).unwrap();
        surface.draw(&picture, None).unwrap();
        assert!(references(&device) > alone);
        let hidden = Hidden::new(&picture).unwrap();
        surface.show_window(&hidden).unwrap();
        surface.wait();
        assert_eq!(references(&device), alone);
    }

    #[test]
    fn one_swap_chain_shows_on_two_windows() {
        use windows::Win32::Graphics::Direct3D11::ID3D11RenderTargetView;
        use windows::Win32::Graphics::Dxgi::Common::{DXGI_ALPHA_MODE_IGNORE, DXGI_SAMPLE_DESC};
        use windows::Win32::Graphics::Dxgi::{
            DXGI_PRESENT, DXGI_SCALING_STRETCH, DXGI_SWAP_CHAIN_DESC1,
            DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL, DXGI_USAGE_RENDER_TARGET_OUTPUT, IDXGIFactory2,
        };

        let size = (160, 120);
        let first = HostWindow::composed("first", size, false).unwrap();
        let second = HostWindow::composed("second", size, false).unwrap();
        first.show();
        second.show();

        let device = crate::native::device(false).unwrap();
        // SAFETY: local D3D11/DXGI objects created and used on this thread for the test.
        let chain = unsafe {
            let context = device.GetImmediateContext().unwrap();
            let adapter = device.cast::<IDXGIDevice>().unwrap().GetAdapter().unwrap();
            let factory: IDXGIFactory2 = adapter.GetParent().unwrap();
            let desc = DXGI_SWAP_CHAIN_DESC1 {
                Width: size.0 as u32,
                Height: size.1 as u32,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC {
                    Count: 1,
                    Quality: 0,
                },
                BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                BufferCount: 2,
                Scaling: DXGI_SCALING_STRETCH,
                SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
                AlphaMode: DXGI_ALPHA_MODE_IGNORE,
                ..Default::default()
            };
            let chain = factory
                .CreateSwapChainForComposition(&device, &desc, None)
                .unwrap();
            let back: ID3D11Texture2D = chain.GetBuffer(0).unwrap();
            let mut rtv: Option<ID3D11RenderTargetView> = None;
            device
                .CreateRenderTargetView(&back, None, Some(&mut rtv))
                .unwrap();
            let rtv = rtv.unwrap();
            // RGBA = (0x32, 0x64, 0xC8, 0xFF) -> COLORREF 0x00C86432
            context.ClearRenderTargetView(&rtv, &[50.0 / 255.0, 100.0 / 255.0, 200.0 / 255.0, 1.0]);
            chain.Present(0, DXGI_PRESENT(0)).ok().unwrap();
            chain
        };

        let mut surface_a = Surface::new(first.hwnd()).unwrap();
        let mut surface_b = Surface::new(second.hwnd()).unwrap();
        surface_a.show(&chain).unwrap();
        surface_b.show(&chain).unwrap();
        surface_a.wait();
        surface_b.wait();

        let expected = [0x00C8_6432, 0x00C8_6432];
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while (points(first.hwnd(), size) != expected || points(second.hwnd(), size) != expected)
            && std::time::Instant::now() < deadline
        {
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert_eq!(points(first.hwnd(), size), expected);
        assert_eq!(points(second.hwnd(), size), expected);
    }
}
