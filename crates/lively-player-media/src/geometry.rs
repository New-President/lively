//! Where the picture goes for each `WallpaperScaler`, as WPF's `Stretch` does
//! with the video centred in the window.

use lively_models::WallpaperScaler;

/// A rectangle in pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Area {
    /// Left edge.
    pub x: i32,
    /// Top edge.
    pub y: i32,
    /// Width.
    pub width: i32,
    /// Height.
    pub height: i32,
}

/// A part of the source picture mapped onto a part of the window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Layout {
    /// Visible part of the picture, in picture pixels.
    pub source: Area,
    /// Where it is drawn, in window pixels.
    pub target: Area,
}

fn scaled(length: i32, numerator: i32, denominator: i32) -> i32 {
    let value = i64::from(length) * i64::from(numerator);
    let half = i64::from(denominator) / 2;
    ((value + half) / i64::from(denominator)).clamp(1, i64::from(i32::MAX)) as i32
}

fn centred(width: i32, height: i32, outer_width: i32, outer_height: i32) -> Area {
    Area {
        x: (outer_width - width) / 2,
        y: (outer_height - height) / 2,
        width,
        height,
    }
}

/// Lay a `video` sized picture into a `window`. Returns `None` while either has
/// no area. `auto` and unknown values are treated as `uniform`.
pub fn layout(scaler: WallpaperScaler, video: (i32, i32), window: (i32, i32)) -> Option<Layout> {
    let ((vw, vh), (ww, wh)) = (video, window);
    if vw <= 0 || vh <= 0 || ww <= 0 || wh <= 0 {
        return None;
    }
    let whole_source = Area {
        x: 0,
        y: 0,
        width: vw,
        height: vh,
    };
    let whole_window = Area {
        x: 0,
        y: 0,
        width: ww,
        height: wh,
    };
    // True when the picture is relatively wider than the window.
    let wider = i64::from(vw) * i64::from(wh) > i64::from(ww) * i64::from(vh);
    Some(match scaler {
        WallpaperScaler::fill => Layout {
            source: whole_source,
            target: whole_window,
        },
        WallpaperScaler::uniformFill => {
            let (width, height) = if wider {
                (scaled(vh, ww, wh), vh)
            } else {
                (vw, scaled(vw, wh, ww))
            };
            Layout {
                source: centred(width.min(vw), height.min(vh), vw, vh),
                target: whole_window,
            }
        }
        WallpaperScaler::none => {
            let (width, height) = (vw.min(ww), vh.min(wh));
            Layout {
                source: centred(width, height, vw, vh),
                target: centred(width, height, ww, wh),
            }
        }
        _ => {
            let (width, height) = if wider {
                (ww, scaled(ww, vh, vw))
            } else {
                (scaled(wh, vw, vh), wh)
            };
            Layout {
                source: whole_source,
                target: centred(width.min(ww), height.min(wh), ww, wh),
            }
        }
    })
}
