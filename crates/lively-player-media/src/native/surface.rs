//! What the desktop compositor shows in the player's window. The compositor also applies the
//! colour properties, so this process draws nothing for them.

use super::colour::{Colour, Luma};
use crate::picture::Bitmap;
use windows::Win32::Foundation::{HANDLE, HWND, POINT};
use windows::Win32::Graphics::Direct2D::Common::D2D_MATRIX_5X4_F;
use windows::Win32::Graphics::Direct3D11::{ID3D11Device, ID3D11Texture2D};
use windows::Win32::Graphics::DirectComposition::*;
use windows::Win32::Graphics::Dxgi::Common::{DXGI_ALPHA_MODE_IGNORE, DXGI_FORMAT_B8G8R8A8_UNORM};
use windows::Win32::Graphics::Dxgi::IDXGIDevice;
use windows::core::{Interface, Result};

/// Steps of the gamma curve. The compositor draws straight lines between them.
const STEPS: usize = 256;

pub struct Surface {
    device: IDCompositionDesktopDevice,
    /// Holds a black area and the content above it.
    root: IDCompositionVisual2,
    black: IDCompositionVisual2,
    visual: IDCompositionVisual2,
    _target: IDCompositionTarget,
    picture: Option<(IDCompositionSurface, (i32, i32))>,
}

impl Surface {
    pub fn new(device: &ID3D11Device, window: HWND) -> Result<Self> {
        // SAFETY: plain object creation for a window that outlives this value.
        unsafe {
            let device: IDCompositionDesktopDevice =
                DCompositionCreateDevice3(&device.cast::<IDXGIDevice>()?)?;
            let target = device.CreateTargetForHwnd(window, true)?;
            let root = device.CreateVisual()?;
            let black = device.CreateVisual()?;
            let visual = device.CreateVisual()?;
            target.SetRoot(&root)?;
            root.AddVisual(&visual, true, None)?;
            let mut surface = Self {
                device,
                root,
                black,
                visual,
                _target: target,
                picture: None,
            };
            let content = surface.fill(&Bitmap {
                width: 1,
                height: 1,
                pixels: vec![0, 0, 0, 255],
            })?;
            surface.black.SetContent(&content)?;
            surface.picture = None;
            Ok(surface)
        }
    }

    /// Show a swap chain that another component fills.
    pub fn show(&self, swap_chain: HANDLE) -> Result<()> {
        // SAFETY: the handle is live; the surface holds what it needs of it.
        unsafe {
            let content = self.device.CreateSurfaceFromHandle(swap_chain)?;
            self.visual.SetContent(&content)?;
            self.device.Commit()
        }
    }

    /// Show a picture, replacing the last one.
    pub fn draw(&mut self, bitmap: &Bitmap) -> Result<()> {
        let old = self.picture.as_ref().map(|(surface, _)| surface.clone());
        let surface = self.fill(bitmap)?;
        // SAFETY: live objects.
        unsafe {
            if old.is_none_or(|old| old != surface) {
                self.visual.SetContent(&surface)?;
            }
            self.device.Commit()
        }
    }

    /// Black behind the content, for a window of this size that the content does not cover.
    pub fn black(&self, size: Option<(i32, i32)>) -> Result<()> {
        // SAFETY: live objects and scalar values.
        unsafe {
            self.root.RemoveVisual(&self.black).ok();
            if let Some(size) = size {
                self.scale(&self.black, (size.0 as f32, size.1 as f32))?;
                self.root.AddVisual(&self.black, false, &self.visual)?;
            }
            Ok(())
        }
    }

    unsafe fn scale(&self, visual: &IDCompositionVisual2, scale: (f32, f32)) -> Result<()> {
        // SAFETY: live objects and scalar values.
        unsafe {
            let transform = self.device.CreateScaleTransform()?;
            transform.SetScaleX2(scale.0)?;
            transform.SetScaleY2(scale.1)?;
            visual.SetBorderMode(DCOMPOSITION_BORDER_MODE_HARD)?;
            visual.SetTransform(&transform)
        }
    }

    /// Copy a picture to the compositor, into the last surface if the size is the same.
    fn fill(&mut self, bitmap: &Bitmap) -> Result<IDCompositionSurface> {
        let size = (bitmap.width, bitmap.height);
        // SAFETY: the pixels cover the whole surface, and drawing ends before the commit.
        unsafe {
            let surface = match self.picture.take() {
                Some((surface, old)) if old == size => surface,
                _ => self.device.CreateSurface(
                    size.0 as u32,
                    size.1 as u32,
                    DXGI_FORMAT_B8G8R8A8_UNORM,
                    DXGI_ALPHA_MODE_IGNORE,
                )?,
            };
            let mut offset = POINT::default();
            let texture: ID3D11Texture2D = surface.BeginDraw(None, &mut offset)?;
            let copied = copy(&texture, offset, bitmap);
            surface.EndDraw()?;
            copied?;
            self.picture = Some((surface.clone(), size));
            Ok(surface)
        }
    }

    /// Scale the content and move it, with hard pixels if `sharp`.
    pub fn place(&self, scale: (f32, f32), offset: (f32, f32), sharp: bool) -> Result<()> {
        // SAFETY: live visual and scalar values.
        unsafe {
            self.visual.SetBitmapInterpolationMode(if sharp {
                DCOMPOSITION_BITMAP_INTERPOLATION_MODE_NEAREST_NEIGHBOR
            } else {
                DCOMPOSITION_BITMAP_INTERPOLATION_MODE_LINEAR
            })?;
            self.scale(&self.visual, scale)?;
            self.visual.SetOffsetX2(offset.0)?;
            self.visual.SetOffsetY2(offset.1)?;
            self.device.Commit()
        }
    }

    /// Apply the colour properties, or nothing at all while they have their defaults.
    pub fn colour(&self, colour: &Colour, luma: Option<Luma>) -> Result<()> {
        // SAFETY: the effects keep copies of the values and references to each other.
        unsafe {
            if colour.is_default() {
                self.visual.SetEffect(None)?;
                return self.device.Commit();
            }
            let device: IDCompositionDevice3 = self.device.cast()?;
            let matrix = device.CreateColorMatrixEffect()?;
            let mut values = D2D_MATRIX_5X4_F::default();
            // Columns of this matrix are the outputs, its rows the inputs.
            for (output, row) in colour.matrix(luma).iter().enumerate() {
                for (input, value) in row.iter().enumerate() {
                    let input = if input == 3 { 4 } else { input };
                    values.Anonymous.m[input * 4 + output] = *value as f32;
                }
            }
            values.Anonymous.m[3 * 4 + 3] = 1.0;
            matrix.SetMatrix(&values)?;
            matrix.SetClampOutput(true)?;
            let exponent = colour.exponent();
            if exponent == 1.0 {
                self.visual.SetEffect(&matrix)?;
            } else {
                let curve: [f32; STEPS] =
                    std::array::from_fn(|i| (i as f64 / (STEPS - 1) as f64).powf(exponent) as f32);
                let gamma = device.CreateTableTransferEffect()?;
                gamma.SetRedTable(&curve)?;
                gamma.SetGreenTable(&curve)?;
                gamma.SetBlueTable(&curve)?;
                gamma.SetAlphaDisable(true)?;
                gamma.SetInput(0, &matrix, 0)?;
                self.visual.SetEffect(&gamma)?;
            }
            self.device.Commit()
        }
    }
}

/// Copy a whole picture into a texture at `offset`.
unsafe fn copy(texture: &ID3D11Texture2D, offset: POINT, bitmap: &Bitmap) -> Result<()> {
    use windows::Win32::Graphics::Direct3D11::D3D11_BOX;
    // SAFETY: the caller owns the texture for drawing; the box has the bitmap's size.
    unsafe {
        let context = texture.GetDevice()?.GetImmediateContext()?;
        context.UpdateSubresource(
            texture,
            0,
            Some(&D3D11_BOX {
                left: offset.x as u32,
                top: offset.y as u32,
                front: 0,
                right: (offset.x + bitmap.width) as u32,
                bottom: (offset.y + bitmap.height) as u32,
                back: 1,
            }),
            bitmap.pixels.as_ptr().cast(),
            bitmap.width as u32 * 4,
            0,
        );
    }
    Ok(())
}
