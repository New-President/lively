//! Where the picture goes in the window, with the names and the meaning mpv gives to it.

use crate::geometry::{Area, Layout};
use lively_models::WallpaperScaler;

/// mpv's options for the place of a picture.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct View {
    /// Without it the picture is stretched to the window, and nothing else counts.
    keep_aspect: bool,
    unscaled: bool,
    /// How much of the free border is filled by cutting the picture, from 0 to 1.
    panscan: f64,
    zoom: f64,
    pan: (f64, f64),
    scale: (f64, f64),
    /// From -1 for left and top to 1 for right and bottom.
    align: (f64, f64),
    /// Quarter turns clockwise.
    turns: usize,
}

/// How the picture gets from its own pixels to those of the window.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placed {
    /// Window pixels for one of the picture, after it was turned.
    pub scale: (f32, f32),
    /// The top left of the turned picture in the window.
    pub offset: (f32, f32),
    pub turns: usize,
    /// It covers the whole window.
    pub covers: bool,
}

impl Placed {
    /// A picture as it is, in a window of its size.
    pub const WHOLE: Self = Self {
        scale: (1.0, 1.0),
        offset: (0.0, 0.0),
        turns: 0,
        covers: true,
    };
}

impl View {
    pub fn new(scaler: WallpaperScaler) -> Self {
        let mut view = Self {
            keep_aspect: true,
            unscaled: false,
            panscan: 0.0,
            zoom: 0.0,
            pan: (0.0, 0.0),
            scale: (1.0, 1.0),
            align: (0.0, 0.0),
            turns: 0,
        };
        view.scaler(scaler);
        view
    }

    /// What `mpv::commands::scaler` sets in mpv.
    pub fn scaler(&mut self, scaler: WallpaperScaler) {
        (self.unscaled, self.keep_aspect, self.panscan) = match scaler {
            WallpaperScaler::none => (true, true, 0.0),
            WallpaperScaler::fill => (false, false, 0.0),
            WallpaperScaler::uniform => (false, true, 0.0),
            WallpaperScaler::uniformFill => (false, true, 1.0),
            _ => return,
        };
    }

    fn number(&mut self, name: &str) -> Option<(&mut f64, f64, f64)> {
        Some(match name {
            "panscan" => (&mut self.panscan, 0.0, 1.0),
            "video-zoom" => (&mut self.zoom, -20.0, 20.0),
            "video-pan-x" => (&mut self.pan.0, f64::MIN, f64::MAX),
            "video-pan-y" => (&mut self.pan.1, f64::MIN, f64::MAX),
            "video-scale-x" => (&mut self.scale.0, 0.0, 10_000.0),
            "video-scale-y" => (&mut self.scale.1, 0.0, 10_000.0),
            "video-align-x" => (&mut self.align.0, -1.0, 1.0),
            "video-align-y" => (&mut self.align.1, -1.0, 1.0),
            _ => return None,
        })
    }

    /// Change one option. Returns false if it does not exist here or cannot be this value.
    pub fn set(&mut self, name: &str, value: f64) -> bool {
        match name {
            "keepaspect" => self.keep_aspect = value != 0.0,
            "video-unscaled" => self.unscaled = value != 0.0,
            // mpv turns by other angles only with a filter.
            "video-rotate" if value % 90.0 == 0.0 && (0.0..360.0).contains(&value) => {
                self.turns = (value / 90.0) as usize;
            }
            _ => match self.number(name) {
                // mpv refuses a value outside the range.
                Some((field, least, most)) if (least..=most).contains(&value) => *field = value,
                _ => return false,
            },
        }
        true
    }

    pub fn turns(&self) -> usize {
        self.turns
    }

    /// The visible part of a picture that is `size` large after it was turned.
    pub fn layout(&self, size: (i32, i32), window: (i32, i32)) -> Option<Layout> {
        let upright = Self { turns: 0, ..*self };
        let placed = upright.place(size, size, window)?;
        // Start and length in the picture and in the window, for one direction.
        let cut = |size: i32, window: i32, scale: f32, offset: f32| {
            let (size, scale) = (f64::from(size), f64::from(scale));
            let offset = f64::from(offset);
            let from = offset.max(0.0);
            let to = (offset + size * scale).min(f64::from(window));
            let first = ((from - offset) / scale).round().min(size - 1.0);
            let last = ((to - offset) / scale).round().clamp(first + 1.0, size);
            let (start, end) = (from.round() as i32, to.round() as i32);
            (end > start).then_some((first as i32, (last - first) as i32, start, end - start))
        };
        let across = cut(size.0, window.0, placed.scale.0, placed.offset.0)?;
        let down = cut(size.1, window.1, placed.scale.1, placed.offset.1)?;
        Some(Layout {
            source: Area {
                x: across.0,
                y: down.0,
                width: across.1,
                height: down.1,
            },
            target: Area {
                x: across.2,
                y: down.2,
                width: across.3,
                height: down.3,
            },
        })
    }

    /// `pixels` is the size of the picture in memory and `shape` the size it is meant to be
    /// seen in. Returns `None` while something has no area.
    pub fn place(
        &self,
        pixels: (i32, i32),
        shape: (i32, i32),
        window: (i32, i32),
    ) -> Option<Placed> {
        let turn = |(x, y)| if self.turns % 2 == 1 { (y, x) } else { (x, y) };
        let (pixels, shape) = (turn(pixels), turn(shape));
        if [pixels, shape, window].iter().any(|s| s.0 <= 0 || s.1 <= 0) {
            return None;
        }
        let float = |(x, y): (i32, i32)| (f64::from(x), f64::from(y));
        let (pixels, shape, window) = (float(pixels), float(shape), float(window));
        let mut size = window;
        let mut start = (0.0, 0.0);
        if self.keep_aspect {
            size = if self.unscaled {
                shape
            } else {
                // mpv cuts every size to whole pixels.
                let inside = (
                    window.0.min((window.1 * shape.0 / shape.1).trunc()),
                    window.1.min((window.0 * shape.1 / shape.0).trunc()),
                );
                let ratio = inside.0 / inside.1.max(1.0);
                let (across, down) = if inside.1 < window.1 {
                    let left = (window.1 - inside.1) * self.panscan;
                    (left * ratio, left)
                } else {
                    let left = (window.0 - inside.0) * self.panscan;
                    (left, left / ratio.max(f64::MIN_POSITIVE))
                };
                ((inside.0 + across).trunc(), (inside.1 + down).trunc())
            };
            let zoom = self.zoom.exp2();
            size.0 = (size.0 * zoom * self.scale.0).trunc().max(1.0);
            size.1 = (size.1 * zoom * self.scale.1).trunc().max(1.0);
            let place = |window: f64, size: f64, align: f64, pan: f64| {
                ((window - size) * (align + 1.0) / 2.0 + pan * size).trunc()
            };
            start.0 = place(window.0, size.0, self.align.0, self.pan.0);
            start.1 = place(window.1, size.1, self.align.1, self.pan.1);
        }
        let covers = start.0 <= 0.0
            && start.1 <= 0.0
            && start.0 + size.0 >= window.0
            && start.1 + size.1 >= window.1;
        Some(Placed {
            scale: ((size.0 / pixels.0) as f32, (size.1 / pixels.1) as f32),
            offset: (start.0 as f32, start.1 as f32),
            turns: self.turns,
            covers,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area(view: &View, shape: (i32, i32)) -> [i32; 4] {
        let placed = view.place(shape, shape, (1920, 1080)).unwrap();
        let shape = if view.turns % 2 == 1 {
            (shape.1, shape.0)
        } else {
            shape
        };
        [
            placed.offset.0 as i32,
            placed.offset.1 as i32,
            (placed.scale.0 * shape.0 as f32).round() as i32,
            (placed.scale.1 * shape.1 as f32).round() as i32,
        ]
    }

    #[test]
    fn scalers_place_the_picture_as_mpv_does() {
        for (scaler, expected) in [
            (WallpaperScaler::none, [640, 300, 640, 480]),
            (WallpaperScaler::fill, [0, 0, 1920, 1080]),
            (WallpaperScaler::uniform, [240, 0, 1440, 1080]),
            (WallpaperScaler::uniformFill, [0, -180, 1920, 1440]),
        ] {
            let view = View::new(scaler);
            assert_eq!(area(&view, (640, 480)), expected, "{scaler:?}");
        }
        let view = View::new(WallpaperScaler::uniform);
        assert_eq!(view.place((0, 1), (1, 1), (1, 1)), None);
        // Pixels that are not square.
        let placed = view.place((720, 576), (1024, 576), (1920, 1080)).unwrap();
        assert_eq!((placed.scale.0 * 720.0).round(), 1920.0);
        assert!(placed.covers);
    }

    #[test]
    fn a_still_picture_is_cut_to_what_is_visible() {
        let layout = |scaler| {
            let found = View::new(scaler).layout((640, 480), (1920, 1080)).unwrap();
            [found.source, found.target].map(|a| [a.x, a.y, a.width, a.height])
        };
        for (scaler, expected) in [
            (
                WallpaperScaler::none,
                [[0, 0, 640, 480], [640, 300, 640, 480]],
            ),
            (
                WallpaperScaler::uniform,
                [[0, 0, 640, 480], [240, 0, 1440, 1080]],
            ),
            (
                WallpaperScaler::uniformFill,
                [[0, 60, 640, 360], [0, 0, 1920, 1080]],
            ),
        ] {
            assert_eq!(layout(scaler), expected, "{scaler:?}");
        }
        // Moved out of the window.
        let mut view = View::new(WallpaperScaler::uniform);
        view.set("video-pan-x", 5.0);
        assert_eq!(view.layout((640, 480), (1920, 1080)), None);
    }

    #[test]
    fn options_of_mpv_move_the_picture() {
        for (options, expected) in [
            (&[("panscan", 0.5)][..], [120, -90, 1680, 1260]),
            (&[("video-zoom", 1.0)], [-480, -540, 2880, 2160]),
            (&[("video-pan-x", 0.25)], [600, 0, 1440, 1080]),
            (&[("video-pan-y", -0.5)], [240, -540, 1440, 1080]),
            (&[("video-align-x", -1.0)], [0, 0, 1440, 1080]),
            (&[("video-align-x", 1.0)], [480, 0, 1440, 1080]),
            (&[("video-scale-y", 0.5)], [240, 270, 1440, 540]),
            (&[("video-rotate", 90.0)], [555, 0, 810, 1080]),
            (&[("video-unscaled", 1.0)], [640, 300, 640, 480]),
            (
                &[("keepaspect", 0.0), ("video-zoom", 1.0)],
                [0, 0, 1920, 1080],
            ),
        ] {
            let mut view = View::new(WallpaperScaler::uniform);
            for (name, value) in options {
                assert!(view.set(name, *value), "{name}");
            }
            assert_eq!(area(&view, (640, 480)), expected, "{options:?}");
        }
        let mut view = View::new(WallpaperScaler::uniform);
        for (name, value) in [("panscan", 1.5), ("video-rotate", 45.0), ("deband", 1.0)] {
            assert!(!view.set(name, value), "{name}");
        }
        assert_eq!(view, View::new(WallpaperScaler::uniform));
    }
}
