//! Sizes and the target of a drawing.

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Size {
    pub(crate) width: f32,
    pub(crate) height: f32,
}

impl Size {
    pub fn width(&self) -> f32 {
        self.width
    }

    pub fn height(&self) -> f32 {
        self.height
    }

    pub fn to_int_size(&self) -> IntSize {
        IntSize {
            width: (self.width.round() as u32).max(1),
            height: (self.height.round() as u32).max(1),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct IntSize {
    width: u32,
    height: u32,
}

impl IntSize {
    pub fn from_wh(width: u32, height: u32) -> Option<Self> {
        (width > 0 && height > 0).then_some(Self { width, height })
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    pub fn to_size(&self) -> Size {
        Size {
            width: self.width as f32,
            height: self.height as f32,
        }
    }

    /// The largest size with the same proportions that fits into `to`.
    pub fn scale_to(&self, to: Self) -> Self {
        let (width, height) = (self.width as f32, self.height as f32);
        let across = (to.height as f32 * width / height).ceil() as u32;
        if across < to.width {
            Self {
                width: across,
                height: to.height,
            }
        } else {
            Self {
                width: to.width,
                height: (to.width as f32 * height / width).ceil() as u32,
            }
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Transform {
    pub(crate) across: f32,
    pub(crate) down: f32,
}

impl Transform {
    pub fn from_scale(across: f32, down: f32) -> Self {
        Self { across, down }
    }
}

impl Default for Transform {
    fn default() -> Self {
        Self::from_scale(1.0, 1.0)
    }
}

/// RGBA, the colours multiplied by the opacity.
pub struct PixmapMut<'a> {
    pub(crate) pixels: &'a mut [u8],
    pub(crate) width: u32,
    pub(crate) height: u32,
}

impl<'a> PixmapMut<'a> {
    pub fn from_bytes(pixels: &'a mut [u8], width: u32, height: u32) -> Option<Self> {
        let size = (width as usize).checked_mul(height as usize)?.checked_mul(4)?;
        (size > 0 && pixels.len() == size).then_some(Self {
            pixels,
            width,
            height,
        })
    }
}
