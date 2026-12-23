//! High dynamic range on a normal screen. The media engine cuts off what is brighter than the
//! screen, so it only passes the encoded values on, and the compositor applies the curve below.

/// How the brightness is encoded in the file.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Encoding {
    /// SMPTE ST 2084.
    Pq,
    /// Hybrid log-gamma of ITU-R BT.2100.
    Hlg,
}

/// A video with a high dynamic range.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hdr {
    pub encoding: Encoding,
    /// The brightest value in cd/m², if the file tells.
    pub peak: Option<f64>,
}

/// Brightness of white in a normal picture, in cd/m² (ITU-R BT.2408).
const WHITE: f64 = 203.0;
/// What most files are made for.
const USUAL_PEAK: f64 = 1000.0;
const HLG_PEAK: f64 = 1250.0;
/// The gamma of a normal screen.
const GAMMA: f64 = 2.2;
/// Points of the tables. The compositor draws straight lines between them.
const STEPS: usize = 1024;

/// Linear BT.2020 to linear BT.709 (ITU-R BT.2087). Rows give red, green and blue.
pub const TO_BT709: [[f64; 3]; 3] = [
    [1.6605, -0.5876, -0.0728],
    [-0.1246, 1.1329, -0.0083],
    [-0.0182, -0.1006, 1.1187],
];

const M1: f64 = 2610.0 / 16384.0;
const M2: f64 = 2523.0 / 32.0;
const C1: f64 = 3424.0 / 4096.0;
const C2: f64 = 2413.0 / 128.0;
const C3: f64 = 2392.0 / 128.0;

/// cd/m² to the PQ scale from 0 to 1.
fn to_pq(brightness: f64) -> f64 {
    let y = (brightness / 10_000.0).powf(M1);
    ((C1 + C2 * y) / (1.0 + C3 * y)).powf(M2)
}

fn from_pq(value: f64) -> f64 {
    let p = value.powf(1.0 / M2);
    10_000.0 * ((p - C1).max(0.0) / (C2 - C3 * p)).powf(1.0 / M1)
}

/// The cubic curve through two points with these slopes.
fn curve(x: f64, from: (f64, f64, f64), to: (f64, f64, f64)) -> f64 {
    let length = to.0 - from.0;
    let t = (x - from.0) / length;
    from.1 * (1.0 + 2.0 * t) * (1.0 - t).powi(2)
        + from.2 * length * t * (1.0 - t).powi(2)
        + to.1 * t * t * (3.0 - 2.0 * t)
        + to.2 * length * t * t * (t - 1.0)
}

/// Maps brightness up to `peak` to that of a normal screen, both on the PQ scale. The numbers were
/// fitted to what mpv 0.42 shows of grey ramps with peaks of 200, 1000, 4000 and 10000 cd/m².
fn tone(value: f64, peak: f64) -> f64 {
    let white = to_pq(WHITE);
    let above = (peak - white).max(0.0);
    let pivot_x = 0.2892 + 0.322 * above;
    let pivot = (
        pivot_x,
        pivot_x * (1.0644 - 0.6465 * above - 0.4117 * above * above),
        0.9808 - 0.2645 * above,
    );
    let mapped = if value < pivot_x {
        curve(value, (0.0, 0.0286, 1.0739), pivot)
    } else {
        let slope = 0.9217 - 3.8668 * above + 5.372 * above * above;
        curve(value.min(peak), pivot, (peak, white, slope.max(0.0)))
    };
    mapped.clamp(0.0, white)
}

/// What a screen makes of an HLG value. Its peak and gamma were fitted to mpv like the curve above.
fn hlg_brightness(value: f64) -> f64 {
    let (a, b, c) = (0.178_832_77, 0.284_668_92, 0.559_910_73);
    let light = if value <= 0.5 {
        value * value / 3.0
    } else {
        (((value - c) / a).exp() + b) / 12.0
    };
    HLG_PEAK * light.powf(1.3)
}

impl Hdr {
    /// Linear light from 0 to 1 for an encoded value.
    fn light(&self, value: f64) -> f64 {
        let (value, peak) = match self.encoding {
            Encoding::Pq => (
                value,
                self.peak.unwrap_or(USUAL_PEAK).clamp(WHITE, 10_000.0),
            ),
            Encoding::Hlg => (to_pq(hlg_brightness(value)), HLG_PEAK),
        };
        (from_pq(tone(value, to_pq(peak).max(to_pq(WHITE) + 0.001))) / WHITE).min(1.0)
    }

    /// [`Self::light`] in equal steps, for each colour.
    pub fn table(&self) -> Vec<f32> {
        (0..STEPS)
            .map(|i| self.light(i as f64 / (STEPS - 1) as f64) as f32)
            .collect()
    }

    /// Linear light to the values of a normal screen.
    pub fn screen_table() -> Vec<f32> {
        (0..STEPS)
            .map(|i| (i as f64 / (STEPS - 1) as f64).powf(1.0 / GAMMA) as f32)
            .collect()
    }

    /// The same for a BGRA picture in memory.
    pub fn apply(&self, pixels: &mut [u8]) {
        let light: Vec<_> = (0..256).map(|i| self.light(f64::from(i) / 255.0)).collect();
        for pixel in pixels.as_chunks_mut::<4>().0 {
            let input = [pixel[2], pixel[1], pixel[0]].map(|v| light[usize::from(v)]);
            for (row, at) in TO_BT709.iter().zip([2, 1, 0]) {
                let value = row[0] * input[0] + row[1] * input[1] + row[2] * input[2];
                pixel[at] = (value.clamp(0.0, 1.0).powf(1.0 / GAMMA) * 255.0).round() as u8;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What mpv 0.42 shows in 17 places of a grey ramp that ends at the peak.
    #[test]
    fn grey_is_as_bright_as_in_mpv() {
        for (encoding, peak, expected) in [
            (
                Encoding::Pq,
                994.0,
                [
                    0, 11, 17, 24, 32, 42, 52, 66, 85, 105, 124, 147, 168, 190, 212, 233, 255,
                ],
            ),
            (
                Encoding::Pq,
                4015.0,
                [
                    4, 12, 18, 26, 35, 45, 58, 75, 96, 118, 142, 163, 184, 203, 222, 239, 255,
                ],
            ),
            (
                Encoding::Hlg,
                1000.0,
                [
                    4, 19, 31, 42, 55, 67, 80, 95, 109, 124, 140, 158, 177, 196, 216, 236, 255,
                ],
            ),
        ] {
            let hdr = Hdr {
                encoding,
                peak: Some(peak),
            };
            let end = match encoding {
                Encoding::Pq => to_pq(peak),
                Encoding::Hlg => 1.0,
            };
            for (i, expected) in expected.into_iter().enumerate() {
                let light = hdr.light(i as f64 / 16.0 * end);
                let shown = (light.powf(1.0 / GAMMA) * 255.0).round() as i32;
                assert!(
                    (shown - expected).abs() <= 6,
                    "{encoding:?} {peak}: {shown}, not {expected}, at {i}"
                );
            }
        }
    }

    #[test]
    fn pq_goes_both_ways() {
        for brightness in [0.01, 1.0, 203.0, 1000.0, 10_000.0] {
            assert!((from_pq(to_pq(brightness)) / brightness - 1.0).abs() < 1e-9);
        }
    }
}
