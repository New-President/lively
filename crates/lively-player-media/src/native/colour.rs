//! The colour properties of the media wallpapers, with the ranges and meaning they have in mpv.

/// Values from -100 to 100, 0 leaving the picture as it is.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Colour {
    pub brightness: f64,
    pub contrast: f64,
    pub saturation: f64,
    pub hue: f64,
    pub gamma: f64,
}

/// Weights of red and blue in the luma of the picture.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Luma {
    pub red: f64,
    pub blue: f64,
}

pub const BT601: Luma = Luma {
    red: 0.299,
    blue: 0.114,
};
pub const BT709: Luma = Luma {
    red: 0.2126,
    blue: 0.0722,
};
pub const BT2020: Luma = Luma {
    red: 0.2627,
    blue: 0.0593,
};

/// Rows give red, green and blue from red, green, blue and one.
pub type Matrix = [[f64; 4]; 3];

impl Colour {
    /// Change one property. Returns false for a name that is not a colour property.
    pub fn set(&mut self, name: &str, value: f64) -> bool {
        let field = match name {
            "brightness" => &mut self.brightness,
            "contrast" => &mut self.contrast,
            "saturation" => &mut self.saturation,
            "hue" => &mut self.hue,
            "gamma" => &mut self.gamma,
            _ => return false,
        };
        *field = value.clamp(-100.0, 100.0);
        true
    }

    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    /// Everything but gamma. A picture that is stored as RGB has no chroma to turn, so only
    /// brightness and contrast act on it, as in mpv.
    pub fn matrix(&self, luma: Option<Luma>) -> Matrix {
        let contrast = (self.contrast + 100.0) / 100.0;
        let brightness = self.brightness / 100.0;
        let mut matrix = [[0.0; 4]; 3];
        if let Some(Luma { red, blue }) = luma {
            let green = 1.0 - red - blue;
            let weights = [red, green, blue];
            let (sine, cosine) = (self.hue / 100.0 * std::f64::consts::PI).sin_cos();
            let saturation = (self.saturation + 100.0) / 100.0;
            // Chroma of each input channel, scaled so that its range is one.
            let chroma: [[f64; 3]; 2] = [
                std::array::from_fn(|i| {
                    (f64::from(u8::from(i == 2)) - weights[i]) / (2.0 * (1.0 - blue))
                }),
                std::array::from_fn(|i| {
                    (f64::from(u8::from(i == 0)) - weights[i]) / (2.0 * (1.0 - red))
                }),
            ];
            let out = [
                [0.0, 2.0 * (1.0 - red)],
                [
                    -2.0 * blue * (1.0 - blue) / green,
                    -2.0 * red * (1.0 - red) / green,
                ],
                [2.0 * (1.0 - blue), 0.0],
            ];
            for (row, [from_blue, from_red]) in matrix.iter_mut().zip(out) {
                for i in 0..3 {
                    let turned_blue = saturation * (cosine * chroma[0][i] + sine * chroma[1][i]);
                    let turned_red = saturation * (cosine * chroma[1][i] - sine * chroma[0][i]);
                    row[i] =
                        contrast * (weights[i] + from_blue * turned_blue + from_red * turned_red);
                }
            }
        } else {
            for (i, row) in matrix.iter_mut().enumerate() {
                row[i] = contrast;
            }
        }
        for row in &mut matrix {
            row[3] = brightness;
        }
        matrix
    }

    /// The exponent that is applied last.
    pub fn exponent(&self) -> f64 {
        (-(8f64.ln()) * self.gamma / 100.0).exp()
    }

    /// Change a BGRA picture in memory.
    pub fn apply(&self, luma: Option<Luma>, pixels: &mut [u8]) {
        if self.is_default() {
            return;
        }
        let matrix = self.matrix(luma);
        let exponent = self.exponent();
        for pixel in pixels.as_chunks_mut::<4>().0 {
            let input = [pixel[2], pixel[1], pixel[0]].map(|v| f64::from(v) / 255.0);
            for (row, at) in matrix.iter().zip([2, 1, 0]) {
                let value = row[0] * input[0] + row[1] * input[1] + row[2] * input[2] + row[3];
                pixel[at] = (value.clamp(0.0, 1.0).powf(exponent) * 255.0).round() as u8;
            }
        }
    }
}
