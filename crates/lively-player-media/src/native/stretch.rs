//! Changes the speed of sound but not its pitch: pieces of the sound are laid over each other
//! where they fit best (WSOLA), as mpv does.

/// Length of a piece, and how far around its place a better one is searched, in milliseconds.
const PIECE: usize = 12;
const SEARCH: usize = 10;
/// Only every so many samples are compared.
const STRIDE: usize = 4;

pub struct Stretch {
    channels: usize,
    speed: f64,
    piece: usize,
    search: usize,
    input: Vec<f32>,
    /// Where the next piece should start in the input.
    at: f64,
    /// Where the sound would go on after the last piece.
    onward: usize,
}

impl Stretch {
    pub fn new(rate: u32, channels: usize, speed: f64) -> Self {
        let samples = |ms: usize| (rate as usize * ms / 1000).max(1);
        Self {
            channels,
            speed,
            piece: samples(PIECE),
            search: samples(SEARCH),
            input: Vec::new(),
            at: 0.0,
            onward: 0,
        }
    }

    pub fn clear(&mut self) {
        self.input.clear();
        (self.at, self.onward) = (0.0, 0);
    }

    /// New samples go to the end of this.
    pub fn input(&mut self) -> &mut Vec<f32> {
        &mut self.input
    }

    /// Samples of the input that are still to be heard.
    pub fn waiting(&self) -> f64 {
        (self.input.len() / self.channels) as f64 - self.at
    }

    /// How much two places of the input are alike.
    fn likeness(&self, a: usize, b: usize) -> f32 {
        let part = |from: usize| {
            self.input[from * self.channels..][..self.piece * self.channels]
                .iter()
                .step_by(STRIDE * self.channels)
        };
        let (mut both, mut power) = (0.0, 1e-9);
        for (x, y) in part(a).zip(part(b)) {
            both += x * y;
            power += y * y;
        }
        both / power.sqrt()
    }

    pub fn output(&mut self, out: &mut Vec<f32>) {
        let held = self.input.len() / self.channels;
        loop {
            let ideal = self.at as usize;
            if ideal.max(self.onward) + self.search + self.piece > held {
                break;
            }
            let best = (ideal.saturating_sub(self.search)..=ideal + self.search)
                .step_by(2)
                .map(|place| (place, self.likeness(self.onward, place)))
                .max_by(|a, b| a.1.total_cmp(&b.1))
                .map_or(ideal, |(place, _)| place);
            for i in 0..self.piece {
                let share = i as f32 / self.piece as f32;
                for channel in 0..self.channels {
                    let sample = |from: usize| self.input[(from + i) * self.channels + channel];
                    out.push(sample(self.onward) * (1.0 - share) + sample(best) * share);
                }
            }
            self.onward = best + self.piece;
            self.at += self.piece as f64 * self.speed;
        }
        let used = (self.at as usize)
            .saturating_sub(self.search)
            .min(self.onward)
            .min(held);
        self.input.drain(..used * self.channels);
        self.at -= used as f64;
        self.onward -= used;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_length_changes_and_the_pitch_does_not() {
        let rate = 48_000;
        let tone = |i: usize| (i as f32 * 440.0 * std::f32::consts::TAU / rate as f32).sin();
        for speed in [0.25, 0.7, 1.5, 5.0] {
            let mut stretch = Stretch::new(rate, 2, speed);
            let mut out = Vec::new();
            for second in (0..rate as usize * 4).collect::<Vec<_>>().chunks(4800) {
                for i in second {
                    stretch.input().extend([tone(*i); 2]);
                }
                stretch.output(&mut out);
            }
            let left: Vec<_> = out.iter().step_by(2).copied().collect();
            let expected = 4.0 / speed;
            let length = left.len() as f64 / f64::from(rate);
            assert!(
                (length - expected).abs() < 0.2 / speed,
                "{speed}: {length} s"
            );
            let ups = left
                .windows(2)
                .filter(|w| w[0] < 0.0 && w[1] >= 0.0)
                .count();
            let pitch = ups as f64 / length;
            assert!((pitch - 440.0).abs() < 6.0, "{speed}: {pitch} Hz");
            // Pieces that do not fit would nearly cancel each other.
            let middle = &left[left.len() / 4..left.len() / 4 + 4800];
            let power = middle.iter().map(|v| v * v).sum::<f32>() / 4800.0;
            assert!((0.42..0.55).contains(&power), "{speed}: {power}");
        }
    }
}
