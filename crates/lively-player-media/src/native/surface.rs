//! What the desktop compositor shows in the player's window. The compositor also applies the
//! colour properties, so this process draws nothing for them.

use super::colour::{Colour, Luma, Matrix};
use super::hdr::{Hdr, TO_BT709};
use crate::picture::Bitmap;
use windows::Win32::Foundation::{HANDLE, HWND, POINT};
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct3D11::{ID3D11Device, ID3D11Texture2D};
use windows::Win32::Graphics::DirectComposition::*;
use windows::Win32::Graphics::Dxgi::Common::{DXGI_ALPHA_MODE_IGNORE, DXGI_FORMAT_B8G8R8A8_UNORM};
use windows::Win32::Graphics::Dxgi::IDXGIDevice;
use windows::core::{Interface, Result};

/// Steps of the gamma curve. The compositor draws straight lines between them.
const STEPS: usize = 256;
/// Of 1. This came closest to a drawing that was made in the larger size, and more is worse.
const SHARPNESS: f32 = 0.05;

pub struct Surface {
    device: IDCompositionDesktopDevice,
    /// Holds a black area and the content above it.
    root: IDCompositionVisual2,
    black: IDCompositionVisual2,
    visual: IDCompositionVisual2,
    _target: IDCompositionTarget,
    picture: Option<(IDCompositionSurface, (i32, i32))>,
    /// Matrix and exponent, if a colour property is not at its default.
    colour: Option<(Matrix, f64)>,
    hdr: Option<Hdr>,
    /// How far an effect enlarges the content, as the compositor itself only does it linearly.
    smooth: Option<(f32, f32)>,
}

/// How pixels are made between those of the content.
#[derive(Clone, Copy, PartialEq)]
pub enum Filter {
    Nearest,
    Linear,
    Cubic,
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
                colour: None,
                hdr: None,
                smooth: None,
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

    /// Scale the content and move it.
    pub fn place(&mut self, scale: (f32, f32), offset: (f32, f32), filter: Filter) -> Result<()> {
        let smooth = (filter == Filter::Cubic).then_some(scale);
        if smooth != self.smooth {
            self.smooth = smooth;
            self.apply_effects()?;
        }
        // SAFETY: live visual and scalar values.
        unsafe {
            self.visual.SetBitmapInterpolationMode(match filter {
                Filter::Nearest => DCOMPOSITION_BITMAP_INTERPOLATION_MODE_NEAREST_NEIGHBOR,
                _ => DCOMPOSITION_BITMAP_INTERPOLATION_MODE_LINEAR,
            })?;
            let scale = if smooth.is_some() { (1.0, 1.0) } else { scale };
            self.scale(&self.visual, scale)?;
            self.visual.SetOffsetX2(offset.0)?;
            self.visual.SetOffsetY2(offset.1)?;
            self.device.Commit()
        }
    }

    /// Apply the colour properties, or nothing at all while they have their defaults.
    pub fn colour(&mut self, colour: &Colour, luma: Luma, hdr: Option<Hdr>) -> Result<()> {
        self.hdr = hdr;
        self.colour = (!colour.is_default()).then(|| (colour.matrix(luma), colour.exponent()));
        self.apply_effects()?;
        // SAFETY: live device.
        unsafe { self.device.Commit() }
    }

    /// What the compositor does to the content before it places it.
    fn apply_effects(&self) -> Result<()> {
        // SAFETY: the effects keep copies of the values and references to each other.
        unsafe {
            let device: IDCompositionDevice3 = self.device.cast()?;
            let mut last: Option<IDCompositionEffect> = None;
            if let Some((colours, exponent)) = &self.colour {
                last = Some(colour_matrix(&device, colours, None)?);
                if *exponent != 1.0 {
                    let curve: Vec<_> = (0..STEPS)
                        .map(|i| (i as f64 / (STEPS - 1) as f64).powf(*exponent) as f32)
                        .collect();
                    last = Some(table(&device, &curve, last)?);
                }
            }
            if let Some(hdr) = &self.hdr {
                let light = table(&device, &hdr.table(), last)?;
                let narrower = TO_BT709.map(|[red, green, blue]| [red, green, blue, 0.0]);
                let narrower = colour_matrix(&device, &narrower, Some(light))?;
                last = Some(table(&device, &Hdr::screen_table(), Some(narrower))?);
            }
            if let Some((across, down)) = self.smooth {
                let enlarge = device.CreateAffineTransform2DEffect()?;
                enlarge.SetInterpolationMode(
                    D2D1_2DAFFINETRANSFORM_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC,
                )?;
                enlarge.SetSharpness2(SHARPNESS)?;
                enlarge.SetBorderMode(D2D1_BORDER_MODE_HARD)?;
                enlarge.SetTransformMatrixElement2(0, 0, across)?;
                enlarge.SetTransformMatrixElement2(1, 1, down)?;
                if let Some(before) = &last {
                    enlarge.SetInput(0, before, 0)?;
                }
                last = Some(enlarge.cast()?);
            }
            self.visual.SetEffect(last.as_ref())
        }
    }
}

/// An effect that mixes the colours of its input.
unsafe fn colour_matrix(
    device: &IDCompositionDevice3,
    colours: &Matrix,
    input: Option<IDCompositionEffect>,
) -> Result<IDCompositionEffect> {
    // SAFETY: live objects; the effect copies the values.
    unsafe {
        let effect = device.CreateColorMatrixEffect()?;
        let mut values = D2D_MATRIX_5X4_F::default();
        // Columns of this matrix are the outputs, its rows the inputs.
        for (output, row) in colours.iter().enumerate() {
            for (input, value) in row.iter().enumerate() {
                let input = if input == 3 { 4 } else { input };
                values.Anonymous.m[input * 4 + output] = *value as f32;
            }
        }
        values.Anonymous.m[3 * 4 + 3] = 1.0;
        effect.SetMatrix(&values)?;
        effect.SetClampOutput(true)?;
        if let Some(input) = &input {
            effect.SetInput(0, input, 0)?;
        }
        effect.cast()
    }
}

/// An effect that looks each colour up in a table.
unsafe fn table(
    device: &IDCompositionDevice3,
    curve: &[f32],
    input: Option<IDCompositionEffect>,
) -> Result<IDCompositionEffect> {
    // SAFETY: live objects; the effect copies the values.
    unsafe {
        let effect = device.CreateTableTransferEffect()?;
        effect.SetRedTable(curve)?;
        effect.SetGreenTable(curve)?;
        effect.SetBlueTable(curve)?;
        effect.SetAlphaDisable(true)?;
        if let Some(input) = &input {
            effect.SetInput(0, input, 0)?;
        }
        effect.cast()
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
