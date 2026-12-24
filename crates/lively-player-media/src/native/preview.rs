//! The first picture of a video, calculated without the graphics card, whose driver can need
//! tenths of a second to load. It looks as the shader draws it.

use super::colour::Colour;
use super::filter::{Detail, colours};
use super::media::{Format, Stream};
use super::scale::{Line, Plan};
use super::view::Placed;
use crate::picture::Bitmap;

/// More threads would mostly wait for the memory.
const THREADS: usize = 8;

/// A decoded picture in memory.
#[derive(Clone, Copy)]
pub struct Decoded<'a> {
    pub memory: &'a [u8],
    pub stride: usize,
    pub rows: usize,
}

/// The pixels each point of the window needs in one direction, as many for each.
struct Taps {
    count: usize,
    /// The number of a pixel, and how much it counts.
    all: Vec<(u32, f32)>,
}

impl Taps {
    /// `readings` gives those of a point, each between two neighbours, as the graphics card reads.
    fn new<I>(points: std::ops::Range<i32>, pixels: i32, readings: impl Fn(usize) -> I) -> Self
    where
        I: Iterator<Item = [f32; 2]>,
    {
        let points: Vec<Vec<(u32, f32)>> = points
            .map(|point| {
                let mut taps: Vec<(u32, f32)> = Vec::new();
                for [place, weight] in readings(point as usize) {
                    let place = place * pixels as f32 - 0.5;
                    let part = place - place.floor();
                    for (step, share) in [(0, 1.0 - part), (1, part)] {
                        let pixel = (place.floor() as i32 + step).clamp(0, pixels - 1) as u32;
                        // What the calculation is off by must not cost a pixel.
                        if (weight * share).abs() < 1e-3 {
                            continue;
                        }
                        match taps.iter_mut().find(|(other, _)| *other == pixel) {
                            Some((_, sum)) => *sum += weight * share,
                            None => taps.push((pixel, weight * share)),
                        }
                    }
                }
                taps
            })
            .collect();
        let count = points.iter().map(Vec::len).max().unwrap_or(0).max(1);
        let mut all = Vec::with_capacity(points.len() * count);
        for mut taps in points {
            taps.resize(count, (0, 0.0));
            all.extend(taps);
        }
        Self { count, all }
    }

    fn of(line: &Line, pixels: i32) -> Self {
        Self::new(line.start..line.end, pixels, |point| {
            line.rows.iter().map(move |row| row[point])
        })
    }

    /// One reading for each point, `shift` pixels further.
    fn single(line: &Line, pixels: i32, shift: f32) -> Self {
        let (start, step) = line.places;
        Self::new(line.start..line.end, pixels, |point| {
            let place = start + step * (point as f32 + 0.5) + shift / pixels as f32;
            std::iter::once([place, 1.0])
        })
    }

    fn point(&self, point: usize) -> &[(u32, f32)] {
        &self.all[point * self.count..][..self.count]
    }
}

/// One plane of the picture, with `N` values for each pixel.
struct Plane<'a, const N: usize> {
    memory: &'a [u8],
    stride: usize,
    width: usize,
    across: Taps,
    down: Taps,
}

impl<const N: usize> Plane<'_, N> {
    /// A row of the window. `between` is room for the row in the width of the picture.
    fn row(&self, row: usize, between: &mut Vec<f32>, out: &mut [[f32; N]]) {
        between.clear();
        between.resize(self.width * N, 0.0);
        for (from, weight) in self.down.point(row) {
            if *weight != 0.0 {
                let from = &self.memory[*from as usize * self.stride..][..self.width * N];
                for (sum, value) in between.iter_mut().zip(from) {
                    *sum += f32::from(*value) * weight;
                }
            }
        }
        let between = between.as_chunks::<N>().0;
        for (out, taps) in out
            .iter_mut()
            .zip(self.across.all.chunks(self.across.count))
        {
            *out = [0.0; N];
            for (pixel, weight) in taps {
                let value = between[*pixel as usize];
                for (sum, value) in out.iter_mut().zip(value) {
                    *sum += value * weight;
                }
            }
        }
    }
}

/// Nothing for what only the shader can do.
pub fn calculate(
    stream: &Stream,
    decoded: Decoded<'_>,
    (colour, detail): (&Colour, &Detail),
    placed: &Placed,
    window: (i32, i32),
) -> Option<Bitmap> {
    let Decoded {
        memory,
        stride,
        rows,
    } = decoded;
    let (width, height) = stream.size;
    let half = (width / 2, height / 2);
    let plain = stream.format == Format::Nv12 && !stream.wide && stream.hdr.is_none();
    let fits = half.0 > 0
        && half.1 > 0
        && stride >= width as usize
        && rows >= height as usize
        && memory.len() >= stride * (rows + rows / 2);
    if !plain || !fits || detail.deband || detail.sharpen != 0.0 || placed.turns % 2 == 1 {
        return None;
    }
    let (plan, fine) = Plan::with_colours(placed, stream.size, window);
    if plan.across.start >= plan.across.end || plan.down.start >= plan.down.end {
        return None;
    }
    let luma = Plane::<1> {
        memory,
        stride,
        width: width as usize,
        across: Taps::of(&plan.across, width),
        down: Taps::of(&plan.down, height),
    };
    let (across, down) = match &fine {
        Some(fine) => (Taps::of(&fine.across, half.0), Taps::of(&fine.down, half.1)),
        None => (
            // They lie on the left of the two pixels they belong to.
            Taps::single(&plan.across, half.0, 0.25),
            Taps::single(&plan.down, half.1, 0.0),
        ),
    };
    let chroma = Plane::<2> {
        memory: &memory[stride * rows..],
        stride,
        width: half.0 as usize,
        across,
        down,
    };
    let matrix = colours(stream, colour).map(|row| {
        let [y, b, r, one] = row.map(|value| value as f32);
        [y, b, r, one * 255.0]
    });
    let exponent = colour.exponent() as f32;
    let curve: Option<Vec<u8>> = (exponent != 1.0).then(|| {
        (0..=1023)
            .map(|step| ((step as f32 / 1023.0).powf(exponent) * 255.0).round() as u8)
            .collect()
    });
    let mut pixels = [0, 0, 0, 255].repeat(window.0 as usize * window.1 as usize);
    let (left, right) = (plan.across.start as usize, plan.across.end as usize);
    let (top, bottom) = (plan.down.start as usize, plan.down.end as usize);
    let line = window.0 as usize * 4;
    let threads = std::thread::available_parallelism().map_or(1, |count| count.get().min(THREADS));
    let share = (bottom - top).div_ceil(threads).max(1);
    let paint = |first: usize, part: &mut [u8]| {
        let mut between = Vec::new();
        let mut brightness = vec![[0.0]; right - left];
        let mut colours = vec![[0.0; 2]; right - left];
        for (row, out) in part.chunks_mut(line).enumerate() {
            luma.row(first + row, &mut between, &mut brightness);
            chroma.row(first + row, &mut between, &mut colours);
            let out = &mut out[left * 4..right * 4];
            let values = brightness.iter().zip(&colours);
            for (out, ([y], [b, r])) in out.as_chunks_mut::<4>().0.iter_mut().zip(values) {
                for (row, at) in matrix.iter().zip([2, 1, 0]) {
                    let value = row[0] * y + row[1] * b + row[2] * r + row[3];
                    out[at] = match &curve {
                        None => (value + 0.5) as u8,
                        Some(curve) => {
                            curve[(value.clamp(0.0, 255.0) * (1023.0 / 255.0) + 0.5) as usize]
                        }
                    };
                }
            }
        }
    };
    std::thread::scope(|scope| {
        for (i, part) in pixels[top * line..bottom * line]
            .chunks_mut(share * line)
            .enumerate()
        {
            let paint = &paint;
            scope.spawn(move || paint(i * share, part));
        }
    });
    Some(Bitmap {
        width: window.0,
        height: window.1,
        pixels,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::native::device;
    use crate::native::filter::{Filter, Output, describe, read, texture};
    use crate::native::media::Pixels;
    use windows::Win32::Graphics::Direct3D11::D3D11_BIND_RENDER_TARGET;
    use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;

    /// Waves of all lengths, and a hard edge.
    fn decoded((width, height): (usize, usize), stride: usize, rows: usize) -> Vec<u8> {
        let mut memory = vec![7; stride * (rows + rows / 2)];
        for y in 0..height {
            for x in 0..width {
                let wave = ((x * x + y * y) as f32 / 90.0).sin() * 80.0;
                memory[y * stride + x] = (126.0 + wave) as u8 + if x > width / 2 { 20 } else { 0 };
            }
        }
        for y in 0..height / 2 {
            for x in 0..width / 2 {
                let at = (rows + y) * stride + x * 2;
                memory[at] = (128.0 + (x as f32 / 5.0).sin() * 60.0) as u8;
                memory[at + 1] = (128.0 + (y as f32 / 4.0).cos() * 60.0) as u8;
            }
        }
        memory
    }

    #[test]
    fn it_looks_as_the_shader_draws_it() {
        let size = (320, 180);
        let (stride, rows) = (352, 184);
        let memory = decoded((320, 180), stride, rows);
        let stream = Stream {
            size,
            ..Stream::default()
        };
        let detail = Detail::default();
        let mut bright = Colour::default();
        assert!(bright.set("saturation", 40.0) && bright.set("gamma", 20.0));
        let place = |scale, offset, turns| Placed {
            scale,
            offset,
            turns,
            covers: false,
        };
        let device = device(false).unwrap();
        for (placed, window, colour) in [
            (Placed::WHOLE, size, Colour::default()),
            (
                place((1.5, 1.5), (0.0, 15.0), 0),
                (480, 300),
                Colour::default(),
            ),
            (place((2.0, 1.7), (-60.0, -40.0), 2), (500, 220), bright),
            (
                place((0.6, 0.6), (4.0, 0.0), 0),
                (200, 108),
                Colour::default(),
            ),
        ] {
            let decoded = Decoded {
                memory: &memory,
                stride,
                rows,
            };
            let own = calculate(&stream, decoded, (&colour, &detail), &placed, window).unwrap();
            let mut filter = Filter::new(&device).unwrap();
            let pixels = Pixels::Memory { stride, rows };
            filter.hold(&stream, &pixels, &memory).unwrap();
            filter.place((placed, size, window), stream.format).unwrap();
            let shape = describe(window, DXGI_FORMAT_B8G8R8A8_UNORM, D3D11_BIND_RENDER_TARGET);
            let target = texture(&device, &shape).unwrap();
            filter
                .draw(&target, &stream, &colour, &detail, Output::Normal)
                .unwrap();
            // SAFETY: a live device.
            let context = unsafe { device.GetImmediateContext().unwrap() };
            let shader = read(&context, &target, shape).unwrap();
            assert_eq!((own.width, own.height), (shader.width, shader.height));
            let most = own.pixels.iter().zip(&shader.pixels);
            let most = most.map(|(a, b)| a.abs_diff(*b)).max().unwrap();
            println!("{window:?}: {most} steps of 255 apart at most");
            assert!(most <= 4, "{window:?}: {most}");
        }
    }

    #[test]
    fn what_only_the_shader_can_do_is_left_to_it() {
        let memory = decoded((32, 32), 32, 32);
        let decoded = Decoded {
            memory: &memory,
            stride: 32,
            rows: 32,
        };
        let stream = |wide| Stream {
            size: (32, 32),
            wide,
            ..Stream::default()
        };
        let sharp = Detail {
            sharpen: 1.0,
            ..Detail::default()
        };
        let turned = Placed {
            turns: 1,
            ..Placed::WHOLE
        };
        let try_it = |stream: &Stream, detail: &Detail, placed: &Placed| {
            let look = (&Colour::default(), detail);
            calculate(stream, decoded, look, placed, (32, 32)).is_some()
        };
        assert!(try_it(&stream(false), &Detail::default(), &Placed::WHOLE));
        assert!(!try_it(&stream(true), &Detail::default(), &Placed::WHOLE));
        assert!(!try_it(&stream(false), &sharp, &Placed::WHOLE));
        assert!(!try_it(&stream(false), &Detail::default(), &turned));
    }
}
