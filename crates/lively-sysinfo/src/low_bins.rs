//! The lowest frequencies of a Fourier transform of any length.
//!
//! A general library brings code for every length and processor, 0.7 MB of it; the spectrum needs
//! 128 frequencies ten times a second.
use std::f64::consts::TAU;

pub(crate) const BINS: usize = 128;
type Complex = [f64; 2];

#[derive(Default)]
pub(crate) struct LowBins {
    /// The unit circle in as many steps as there are samples.
    circle: Vec<Complex>,
    /// The samples are read as rows of this many columns. The columns are transformed side by
    /// side, which suits vector instructions, and then put together for the wanted bins only.
    columns: usize,
    work: Vec<Complex>,
}

impl LowBins {
    /// The magnitudes of the first bins, not normalised. Needs at least `BINS` samples.
    pub fn magnitudes(&mut self, samples: &[f32]) -> [f64; BINS] {
        let length = samples.len();
        if self.circle.len() != length {
            self.circle = (0..length)
                .map(|step| {
                    let (sin, cos) = (-TAU * step as f64 / length as f64).sin_cos();
                    [cos, sin]
                })
                .collect();
            self.columns = (1..=length / BINS)
                .rev()
                .find(|columns| length.is_multiple_of(*columns))
                .expect("at least BINS samples");
            // The parts of each level are at most half as long as the level.
            self.work = vec![[0.; 2]; 2 * length];
        }
        let mut work = std::mem::take(&mut self.work);
        let (rows, rest) = work.split_at_mut(length);
        self.transform(samples, 1, rows, rest);
        let bins = std::array::from_fn(|bin| {
            let (mut sum, mut step) = ([0.; 2], 0);
            for &value in &rows[bin * self.columns..][..self.columns] {
                add_turned(&mut sum, value, self.circle[step]);
                step = (step + bin) % length;
            }
            f64::hypot(sum[0], sum[1])
        });
        self.work = work;
        bins
    }

    /// Transform the columns of every `step`th row into `out`, by the factors of its length.
    fn transform(&self, samples: &[f32], step: usize, out: &mut [Complex], rest: &mut [Complex]) {
        let columns = self.columns;
        let length = out.len() / columns;
        let turn = |steps: usize| self.circle[steps % length * step * columns];
        // Only the first bins are wanted in the end.
        let wanted = if step == 1 { BINS } else { length };
        let parts = (2..=length)
            .find(|parts| length.is_multiple_of(*parts))
            .unwrap_or(1);
        let part = length / parts * columns;
        if part == columns {
            for (bin, row) in out.chunks_exact_mut(columns).take(wanted).enumerate() {
                row.fill([0.; 2]);
                for index in 0..length {
                    let [cos, sin] = turn(index * bin);
                    for (sum, &sample) in row.iter_mut().zip(&samples[index * step * columns..]) {
                        sum[0] += f64::from(sample) * cos;
                        sum[1] += f64::from(sample) * sin;
                    }
                }
            }
            return;
        }
        let (other, rest) = rest.split_at_mut(part);
        self.transform(samples, step * parts, &mut out[..part], rest);
        for index in 1..parts {
            out.copy_within(..part, index * part);
        }
        for index in 1..parts {
            let samples = &samples[index * step * columns..];
            self.transform(samples, step * parts, other, rest);
            if parts == 2 {
                // The most frequent case: the second half needs the same products, subtracted.
                let (low, high) = out.split_at_mut(part);
                for (bin, ((low, high), other)) in low
                    .chunks_exact_mut(columns)
                    .zip(high.chunks_exact_mut(columns))
                    .zip(other.chunks_exact(columns))
                    .enumerate()
                {
                    let turn = turn(bin);
                    for ((low, high), &other) in low.iter_mut().zip(high).zip(other) {
                        let mut turned = [0.; 2];
                        add_turned(&mut turned, other, turn);
                        *high = [low[0] - turned[0], low[1] - turned[1]];
                        *low = [low[0] + turned[0], low[1] + turned[1]];
                    }
                }
            } else {
                for (bin, row) in out.chunks_exact_mut(columns).take(wanted).enumerate() {
                    let turn = turn(index * bin);
                    for (sum, &other) in row.iter_mut().zip(&other[bin * columns % part..]) {
                        add_turned(sum, other, turn);
                    }
                }
            }
        }
    }
}

/// Add `value`, turned by a point on the unit circle.
#[inline(always)]
fn add_turned(sum: &mut Complex, value: Complex, turn: Complex) {
    sum[0] += value[0] * turn[0] - value[1] * turn[1];
    sum[1] += value[0] * turn[1] + value[1] * turn[0];
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bins_match_the_definition_at_any_length() {
        let mut bins = LowBins::default();
        // The usual sound formats, the smallest length, powers, odd lengths and a prime.
        for length in [4800, 4410, 2205, 1102, 128, 256, 135, 19_200, 1009] {
            let samples: Vec<f32> = (0..length)
                .map(|index| (index * index * 7919 % 1000) as f32 / 500. - 1.)
                .collect();
            let shown = bins.magnitudes(&samples);
            for (bin, shown) in shown.into_iter().enumerate() {
                let mut sum = [0.; 2];
                for (index, &sample) in samples.iter().enumerate() {
                    let angle = -TAU * (index * bin % length) as f64 / length as f64;
                    add_turned(
                        &mut sum,
                        [f64::from(sample), 0.],
                        [angle.cos(), angle.sin()],
                    );
                }
                let expected = f64::hypot(sum[0], sum[1]);
                assert!(
                    (shown - expected).abs() < 1e-8,
                    "{length} samples, bin {bin}"
                );
            }
        }
    }
}
