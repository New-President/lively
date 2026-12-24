//! What each point of the window needs of a picture that has another size. One reading of the
//! graphics card already mixes two neighbours, so few readings are enough.

use super::view::Placed;

/// Smaller pictures than this share leave out some points. Nobody can see what they show.
const MOST: f64 = 8.0;

/// The readings for every point of the window in one direction.
#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    /// The first point of the window that shows the picture, and the one after the last.
    pub start: i32,
    pub end: i32,
    pub window: i32,
    /// The place in the picture at the start of the window, and the way to the next point, of 1.
    pub places: (f32, f32),
    /// Rows with one reading for each point: its place, of 1, and how much it counts.
    pub rows: Vec<Vec<[f32; 2]>>,
}

/// How far a pixel is seen, and how much at each distance.
#[derive(Clone, Copy)]
struct Curve(f64, fn(f64) -> f64);

/// Lanczos, which mpv enlarges with as well.
const ENLARGE: Curve = Curve(3.0, |distance| {
    let angle = std::f64::consts::PI * distance;
    if angle.abs() < 1e-9 {
        return 1.0;
    }
    3.0 * angle.sin() * (angle / 3.0).sin() / (angle * angle)
});

/// Keys' curve, a little sharper than usual. It takes fewer readings, and a smaller picture shows
/// no difference.
const REDUCE: Curve = Curve(2.0, |distance| {
    let x = distance.abs();
    if x < 1.0 {
        (1.4 * x - 2.4) * x * x + 1.0
    } else {
        ((-0.6 * x + 3.0) * x - 4.8) * x + 2.4
    }
});

/// The readings around a place in a line of pixels, which has its first pixel from 0 to 1.
fn readings(place: f64, pixels: f64, width: f64) -> Vec<[f32; 2]> {
    let Curve(reach, curve) = if width > 1.0 { REDUCE } else { ENLARGE };
    let first = (place - 0.5 - reach * width).ceil();
    let last = (place - 0.5 + reach * width).floor();
    let weights: Vec<_> = (0..=(last - first) as i32)
        .map(|i| first + f64::from(i) + 0.5)
        .map(|middle| (middle, curve((middle - place) / width)))
        .filter(|(_, weight)| weight.abs() > 1e-6)
        .collect();
    let sum: f64 = weights.iter().map(|(_, weight)| weight).sum();
    let mut readings = Vec::new();
    let mut rest = &weights[..];
    while let [(middle, weight), others @ ..] = rest {
        rest = others;
        let (mut middle, mut weight) = (*middle, *weight);
        if let [(_, next), others @ ..] = rest
            && weight * next > 0.0
        {
            middle += next / (weight + next);
            weight += next;
            rest = others;
        }
        readings.push([(middle / pixels) as f32, (weight / sum) as f32]);
    }
    readings
}

impl Line {
    /// `scale` is the length of a pixel in the window, where the picture starts at `offset`.
    /// `back`: it runs from right to left, or upwards. `shift`: the pixels lie this much further.
    fn new(pixels: i32, scale: f64, offset: f64, back: bool, window: i32, shift: f64) -> Self {
        let pixels = f64::from(pixels);
        let end = (offset + pixels * scale).min(f64::from(window));
        let (start, end) = (offset.max(0.0).round() as i32, end.round() as i32);
        let place = |point: f64| {
            let place = (point - offset) / scale;
            shift + if back { pixels - place } else { place }
        };
        let width = (1.0 / scale).clamp(1.0, MOST);
        let points: Vec<_> = (start..end)
            .map(|point| {
                let place = place(f64::from(point) + 0.5);
                let readings = if (scale - 1.0).abs() < 1e-6 {
                    vec![[(place / pixels) as f32, 1.0]]
                } else {
                    readings(place, pixels, width)
                };
                (point as usize, readings)
            })
            .collect();
        let most = points.iter().map(|(_, readings)| readings.len()).max();
        let mut rows = vec![vec![[0.0; 2]; window as usize]; most.unwrap_or(0)];
        for (point, readings) in points {
            for (row, reading) in rows.iter_mut().zip(readings) {
                row[point] = reading;
            }
        }
        Self {
            start,
            end,
            window,
            places: (
                (place(0.0) / pixels) as f32,
                ((place(1.0) - place(0.0)) / pixels) as f32,
            ),
            rows,
        }
    }
}

/// How to draw a picture into a window: across and down in the window. A quarter turn makes
/// each the other in the picture.
#[derive(Debug, Clone, PartialEq)]
pub struct Plan {
    pub across: Line,
    pub down: Line,
    pub turned: bool,
    /// The length of the picture down in the window.
    pub height: i32,
}

impl Plan {
    /// Each point shows one of the picture.
    pub fn is_whole(&self) -> bool {
        self.across.rows.len() <= 1 && self.down.rows.len() <= 1
    }

    /// The rows of the picture that are read, from the first to the one after the last.
    pub fn read(&self) -> (i32, i32) {
        let places = self
            .down
            .rows
            .iter()
            .flatten()
            .filter(|[_, weight]| *weight != 0.0);
        let places = places.map(|[place, _]| place * self.height as f32);
        let (low, high) = places.fold((f32::MAX, 0.0f32), |(low, high), place| {
            (low.min(place), high.max(place))
        });
        let row = |place: f32| (place as i32).clamp(0, self.height);
        (row(low - 1.0), row(high + 2.0))
    }

    pub fn new(placed: &Placed, size: (i32, i32), window: (i32, i32)) -> Self {
        Self::shifted(placed, size, window, 0.0)
    }

    /// Another one for the colours, stored in half the size, if the picture is enlarged. Otherwise
    /// nobody can see more of them than one reading shows. Both have as many rows.
    pub fn with_colours(
        placed: &Placed,
        size: (i32, i32),
        window: (i32, i32),
    ) -> (Self, Option<Self>) {
        let mut plan = Self::new(placed, size, window);
        let (across, down) = placed.scale;
        if plan.is_whole() || across < 1.0 || down < 1.0 {
            return (plan, None);
        }
        let placed = Placed {
            scale: (across * 2.0, down * 2.0),
            ..*placed
        };
        // They lie on the left of the two pixels they belong to.
        let mut colours = Self::shifted(&placed, (size.0 / 2, size.1 / 2), window, 0.25);
        for (a, b) in [
            (&mut plan.across, &mut colours.across),
            (&mut plan.down, &mut colours.down),
        ] {
            let empty = vec![[0.0; 2]; a.window as usize];
            let most = a.rows.len().max(b.rows.len());
            a.rows.resize(most, empty.clone());
            b.rows.resize(most, empty);
        }
        (plan, Some(colours))
    }

    fn shifted(
        placed: &Placed,
        (width, height): (i32, i32),
        window: (i32, i32),
        shift: f64,
    ) -> Self {
        let turned = placed.turns % 2 == 1;
        let (across, down) = if turned {
            (height, width)
        } else {
            (width, height)
        };
        let line = |pixels: i32, scale: f32, offset: f32, back: bool, window: i32, shift: f64| {
            // The size in whole points tells the scale better than its rounded number.
            let length = (f64::from(scale) * f64::from(pixels)).round().max(1.0);
            let scale = length / f64::from(pixels);
            Line::new(pixels, scale, f64::from(offset), back, window, shift)
        };
        let (right, below) = if turned { (0.0, shift) } else { (shift, 0.0) };
        let ((x, y), (left, top)) = (placed.scale, placed.offset);
        Self {
            across: line(
                across,
                x,
                left,
                matches!(placed.turns, 1 | 2),
                window.0,
                right,
            ),
            down: line(down, y, top, matches!(placed.turns, 2 | 3), window.1, below),
            turned,
            height: down,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(pixels: i32, length: f64, offset: f64, back: bool, window: i32) -> Line {
        Line::new(
            pixels,
            length / f64::from(pixels),
            offset,
            back,
            window,
            0.0,
        )
    }

    /// What a point shows of a line of pixels, read as a graphics card does.
    fn shown(line: &Line, pixels: &[f64], point: usize) -> f64 {
        let read = |place: f32| {
            let place = f64::from(place) * pixels.len() as f64 - 0.5;
            let at = |i: f64| pixels[i.clamp(0.0, pixels.len() as f64 - 1.0) as usize];
            let share = place - place.floor();
            at(place.floor()) * (1.0 - share) + at(place.floor() + 1.0) * share
        };
        let rows = line.rows.iter().map(|row| row[point]);
        rows.map(|[place, weight]| read(place) * f64::from(weight))
            .sum()
    }

    #[test]
    fn a_picture_in_its_own_size_is_read_as_it_is() {
        let plan = Plan::new(&Placed::WHOLE, (4, 2), (4, 2));
        assert_eq!(plan.across.rows.len(), 1);
        let row = vec![[0.125, 1.0], [0.375, 1.0], [0.625, 1.0], [0.875, 1.0]];
        assert_eq!(plan.across.rows, [row]);
        assert_eq!(plan.across.places, (0.0, 0.25));
        assert_eq!(plan.down.rows, [[[0.25, 1.0], [0.75, 1.0]]]);
        assert_eq!((plan.down.start, plan.down.end), (0, 2));
    }

    #[test]
    fn each_point_gets_the_whole_curve_with_few_readings() {
        for (length, most) in [(150.0, 5), (400.0, 5), (79.0, 4), (50.0, 4), (25.0, 8)] {
            let line = line(100, length, 0.0, false, length as i32);
            assert!(line.rows.len() <= most, "{length}: {}", line.rows.len());
            let pixels: Vec<_> = (0..100).map(f64::from).collect();
            for point in 0..length as usize {
                let sum: f32 = line.rows.iter().map(|row| row[point][1]).sum();
                assert!((sum - 1.0).abs() < 1e-4, "{length}: {sum} at {point}");
                // A straight slope stays one, away from the ends.
                let place = (point as f64 + 0.5) * 100.0 / length - 0.5;
                if (12.0..87.0).contains(&place) {
                    let shown = shown(&line, &pixels, point);
                    assert!(
                        (shown - place).abs() < 0.02,
                        "{length}: {shown}, not {place}"
                    );
                }
            }
        }
        // Next to nothing of a very large picture is no reason for endless readings.
        assert!(line(8000, 2.0, 0.0, false, 2).rows.len() <= 20);
    }

    #[test]
    fn a_part_of_the_window_or_of_the_picture_is_drawn() {
        let inside = line(10, 20.0, 5.0, false, 40);
        assert_eq!((inside.start, inside.end), (5, 25));
        let cut = line(10, 80.0, -20.0, false, 40);
        assert_eq!((cut.start, cut.end), (0, 40));
        assert_eq!(cut.places, (0.25, 0.0125));
        let outside = line(10, 20.0, 50.0, false, 40);
        assert!(outside.end <= outside.start, "{outside:?}");
        let gone = line(10, 20.0, -50.0, false, 40);
        assert!(gone.end <= gone.start && gone.rows.is_empty());
    }

    #[test]
    fn colours_are_read_as_often_and_lie_beside_the_brightness() {
        let placed = |scale| Placed {
            scale: (scale, scale),
            ..Placed::WHOLE
        };
        let plans = |scale, window| Plan::with_colours(&placed(scale), (64, 32), window);
        assert!(plans(1.0, (64, 32)).1.is_none());
        assert!(plans(0.5, (32, 16)).1.is_none());
        for (scale, window) in [(1.5, (96, 48)), (2.0, (128, 64)), (4.0, (256, 128))] {
            let (plan, colours) = plans(scale, window);
            let colours = colours.unwrap();
            assert_eq!(colours.across.rows.len(), plan.across.rows.len());
            assert_eq!(colours.down.rows.len(), plan.down.rows.len());
            let right = colours.across.places.0 - plan.across.places.0;
            assert!((right - 0.25 / 32.0).abs() < 1e-5, "{right}");
            assert_eq!(colours.down.places, plan.down.places);
        }
    }

    #[test]
    fn quarter_turns_change_the_directions() {
        let first = |turns| {
            let placed = Placed {
                turns,
                ..Placed::WHOLE
            };
            let window = if turns % 2 == 1 { (2, 4) } else { (4, 2) };
            let plan = Plan::new(&placed, (4, 2), window);
            (
                plan.turned,
                plan.across.rows[0][0][0],
                plan.down.rows[0][0][0],
            )
        };
        // The top left of the window shows the bottom left of the picture after one turn.
        assert_eq!(first(0), (false, 0.125, 0.25));
        assert_eq!(first(1), (true, 0.75, 0.125));
        assert_eq!(first(2), (false, 0.875, 0.75));
        assert_eq!(first(3), (true, 0.25, 0.875));
    }
}
