//! High dynamic range, on a normal screen and on one that has it. The way the brightness is fitted
//! to the screen is that of mpv 0.42 (libplacebo 7.387), so both players show the same picture.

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
/// The brightest value of the PQ scale, in cd/m².
pub const MOST: f64 = 10_000.0;

const M1: f64 = 2610.0 / 16384.0;
const M2: f64 = 2523.0 / 32.0;
const C1: f64 = 3424.0 / 4096.0;
const C2: f64 = 2413.0 / 128.0;
const C3: f64 = 2392.0 / 128.0;

/// cd/m² to the PQ scale from 0 to 1.
fn to_pq(brightness: f64) -> f64 {
    let y = (brightness.max(0.0) / MOST).powf(M1);
    ((C1 + C2 * y) / (1.0 + C3 * y)).powf(M2)
}

fn from_pq(value: f64) -> f64 {
    let p = value.max(0.0).powf(1.0 / M2);
    MOST * ((p - C1).max(0.0) / (C2 - C3 * p)).powf(1.0 / M1)
}

fn mix(a: f64, b: f64, share: f64) -> f64 {
    a + (b - a) * share
}

fn smoothstep(from: f64, to: f64, value: f64) -> f64 {
    let x = ((value - from) / (to - from)).clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// What a screen can show, in cd/m².
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Range {
    pub black: f64,
    pub white: f64,
}

impl Range {
    pub const NORMAL: Self = Self {
        black: WHITE / 1000.0,
        white: WHITE,
    };

    pub fn up_to(white: f64) -> Self {
        Self { black: 0.0, white }
    }
}

impl Hdr {
    /// Light from 0 to 1 for the encoded values, in equal steps.
    pub fn table(&self, steps: usize) -> Vec<f32> {
        let light = |value: f64| match self.encoding {
            Encoding::Pq => from_pq(value) / MOST,
            Encoding::Hlg if value <= 0.5 => value * value / 3.0,
            Encoding::Hlg => (((value - 0.559_910_73) / 0.178_832_77).exp() + 0.284_668_92) / 12.0,
        };
        (0..steps)
            .map(|i| light(i as f64 / (steps - 1) as f64) as f32)
            .collect()
    }

    /// How many times brighter than white the scale reaches.
    pub fn reach(&self) -> f64 {
        let most = match self.encoding {
            Encoding::Pq => self.peak.unwrap_or(MOST),
            Encoding::Hlg => USUAL_PEAK,
        };
        most / WHITE
    }

    /// What a screen makes of that light: the brightest value as a share of [`MOST`], and by which
    /// power of the brightness the light grows further.
    pub fn system(&self, screen: Range) -> (f64, f64) {
        match self.encoding {
            Encoding::Pq => (1.0, 0.0),
            // An HDR screen is told to be the one the picture was made for.
            Encoding::Hlg => {
                let peak = if screen == Range::NORMAL || screen.white == MOST {
                    USUAL_PEAK
                } else {
                    screen.white
                };
                let gamma = 1.2 * 1.111_f64.powf((peak / USUAL_PEAK).log2());
                (peak / MOST, gamma - 1.0)
            }
        }
    }
}

/// How bright a part of the video is, on the PQ scale except for `light`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Scene {
    /// The largest red, green or blue.
    pub peak: f64,
    pub average: f64,
    /// Average of the largest colours, in cd/m².
    pub light: f64,
}

impl Scene {
    /// Where nothing can be measured.
    pub fn unknown(hdr: &Hdr) -> Self {
        let peak = to_pq(hdr.peak.unwrap_or(USUAL_PEAK));
        Self {
            peak,
            average: 0.4 * peak,
            light: 0.0,
        }
    }

    /// Go towards what the next picture has: slowly, so nothing pumps, but at once if the scene
    /// changed. `share` of the picture is not black.
    pub fn follow(&mut self, next: Self, share: f64) {
        let slow = 1.0 - (-1.0_f64 / 20.0).exp();
        let average = mix(self.average, next.average, slow);
        let change = smoothstep(0.01, 0.03, share * (next.average - average).abs());
        let speed = mix(slow, 1.0, change);
        self.peak = mix(self.peak, next.peak, speed);
        self.average = mix(self.average, next.average, speed);
        self.light = from_pq(mix(to_pq(self.light), to_pq(next.light), speed));
    }

    pub fn is_near(&self, other: &Self) -> bool {
        let near = |a: f64, b: f64| (a - b).abs() < 1e-4;
        near(self.peak, other.peak)
            && near(self.average, other.average)
            && near(to_pq(self.light), to_pq(other.light))
    }
}

/// How the brightness of a scene is fitted to a screen. Light is given as a share of [`MOST`].
pub struct Mapping {
    /// The end of the table on the PQ scale.
    pub reach: f64,
    /// Light on the screen in equal steps of the PQ scale.
    pub table: Vec<f32>,
    /// What the screen shows as black.
    pub flare: f64,
    /// All of the picture gets darker by this, to leave room for the bright parts.
    pub exposure: f64,
    /// From this light on, bright colours turn to white,
    pub knee: f64,
    /// and here is how much of it the screen shows there.
    pub knee_gain: f64,
}

impl Mapping {
    pub fn new(scene: &Scene, screen: Range, steps: usize) -> Self {
        let mut black = to_pq(screen.black);
        let mut white = to_pq(screen.white);
        let mut exposure = 1.0;
        let reach = scene.peak.max(white);
        if reach > white + 1e-4 {
            let wanted = to_pq(scene.light) - 0.09;
            let target = 0.5 * (white + wanted) + (0.5 * (white - wanted)).hypot(0.04);
            if target > white + 1e-4 && target < reach - 1e-4 {
                exposure = screen.white / from_pq(target);
                black = to_pq(screen.black / exposure);
                white = target;
            }
        }
        // The average of the scene stays about as bright as it is.
        let knee = scene.average.clamp(0.1 * reach, 0.8 * reach);
        let place = knee / reach;
        let least = mix(black, white, 0.1);
        let far = 1.0 - smoothstep(0.8, 0.4, place) * smoothstep(0.1, 0.4, place);
        let adapted = mix(1.0, mix(0.4, 1.0, far), smoothstep(black, least, knee));
        let shown =
            mix(knee, mix(black, white, place), adapted).clamp(least, mix(black, white, 0.8));
        let bend = (1.5 * (reach / white - 1.0)).clamp(0.2, 1.2);
        let slope = ((shown - black) / knee).powf(0.5 * bend);
        // A hyperbola on each side of the knee.
        let below = (shown - black - slope * knee) / ((black - shown) * -knee);
        let above = (slope * (reach - knee) - (white - shown))
            / ((white - shown) * (reach - knee)).max(1e-9);
        let curve = |value: f64| {
            let x = value - knee;
            let bow = if x > 0.0 { above } else { below };
            (shown + slope * x / (1.0 + bow * x)).clamp(black, white)
        };
        let flare = from_pq(black) / MOST;
        let knee_light = from_pq(knee) / MOST;
        Self {
            reach,
            table: (0..steps)
                .map(|i| from_pq(curve(reach * i as f64 / (steps - 1) as f64)) / MOST)
                .map(|light| light as f32)
                .collect(),
            flare,
            exposure,
            knee: knee_light,
            knee_gain: (from_pq(shown) / MOST - flare).max(1e-9) / knee_light.max(1e-9),
        }
    }
}

/// Linear BT.2020 and BT.709 from the three cones of the eye (the space of `IPT` in `filter.hlsl`).
const FROM_CONES: [[[f64; 3]; 3]; 2] = [
    [
        [3.436974, -2.506918, 0.069943],
        [-0.791080, 1.983623, -0.192543],
        [-0.025726, -0.099143, 1.124869],
    ],
    [
        [6.173805, -5.321142, 0.147337],
        [-1.324075, 2.560308, -0.236233],
        [-0.011599, -0.264921, 1.276520],
    ],
];

/// Light in the colours of a normal screen (1) or of BT.2020 (0), from brightness and colour.
fn light(of: usize, [i, p, t]: [f64; 3]) -> [f64; 3] {
    let cones = [
        i + 0.097_569 * p + 0.205_226 * t,
        i - 0.113_876 * p + 0.133_217 * t,
        i + 0.032_615 * p - 0.676_887 * t,
    ]
    .map(from_pq);
    FROM_CONES[of].map(|row| (0..3).map(|k| row[k] * cones[k]).sum::<f64>() / MOST)
}

/// The strongest colour for a hue that `of` can show on a normal screen, with its brightness.
fn strongest(of: usize, hue: f64) -> [f64; 2] {
    let (black, white) = (to_pq(Range::NORMAL.black), to_pq(WHITE));
    let limits = [
        Range::NORMAL.black / MOST - 1e-6,
        Range::NORMAL.white / MOST + 1e-6,
    ];
    let strength = |brightness: f64| {
        let (mut low, mut high) = (0.0, 0.5);
        for _ in 0..12 {
            let middle = (low + high) / 2.0;
            let colour = light(of, [brightness, middle * hue.cos(), middle * hue.sin()]);
            if colour.iter().all(|c| (limits[0]..=limits[1]).contains(c)) {
                low = middle;
            } else {
                high = middle;
            }
        }
        low
    };
    // It grows up to one brightness and falls after it.
    let (mut low, mut high) = (black, white);
    while high - low > 0.004 {
        let (a, b) = (mix(low, high, 0.4), mix(low, high, 0.6));
        if strength(a) > strength(b) {
            high = b;
        } else {
            low = a;
        }
    }
    let brightness = (low + high) / 2.0;
    [strength(brightness), brightness]
}

/// For each hue in equal steps around the circle: the strongest colour there is, and the most red,
/// green or blue a normal screen would need for the strongest one of BT.2020.
pub fn hues(steps: usize) -> [Vec<f32>; 2] {
    let mut tables = [Vec::with_capacity(steps), Vec::with_capacity(steps)];
    for i in 0..steps {
        let hue = std::f64::consts::TAU * (i as f64 / (steps - 1) as f64 - 0.5);
        let [wide, brightness] = strongest(0, hue);
        let [narrow, _] = strongest(1, hue);
        let needed = light(1, [brightness, wide * hue.cos(), wide * hue.sin()]);
        tables[0].push(wide.max(narrow) as f32);
        tables[1].push(needed.into_iter().fold(0.0, f64::max) as f32);
    }
    tables
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What mpv 0.42 shows in 9 places of grey ramps, some with a bright or grey area below.
    #[test]
    fn grey_is_as_bright_as_in_mpv() {
        use Encoding::*;
        for (encoding, end, area, expected) in [
            (Pq, 1.0, None, [0, 17, 32, 55, 91, 137, 181, 220, 255]),
            (Pq, 0.75, None, [0, 17, 32, 53, 84, 125, 168, 211, 254]),
            (Pq, 0.6, None, [0, 16, 29, 46, 69, 102, 143, 193, 255]),
            (Pq, 1.0, Some(1.0), [0, 13, 24, 38, 59, 95, 148, 202, 254]),
            (
                Pq,
                0.75,
                Some(0.75),
                [0, 16, 29, 47, 71, 108, 158, 207, 254],
            ),
            (Hlg, 0.75, None, [0, 31, 56, 82, 111, 139, 168, 205, 254]),
            (
                Hlg,
                1.0,
                Some(0.5),
                [0, 30, 55, 80, 108, 139, 176, 215, 254],
            ),
        ] {
            let hdr = Hdr {
                encoding,
                peak: None,
            };
            let table = hdr.table(1025);
            let (scale, power) = hdr.system(Range::NORMAL);
            let shine = |value: f64| {
                let light = f64::from(table[(value * 1024.0).round() as usize]);
                MOST * scale * light * light.powf(power)
            };
            let ramp = |i: usize| shine(end * i as f64 / 1000.0);
            // The area is three tenths of the picture.
            let mut picture: Vec<_> = (0..=1000).map(ramp).collect();
            picture.extend(vec![area.map_or(0.0, shine); area.map_or(0, |_| 430)]);
            let count = picture.len() as f64;
            let scene = Scene {
                peak: picture.iter().copied().map(to_pq).fold(0.0, f64::max),
                average: picture.iter().copied().map(to_pq).sum::<f64>() / count,
                light: picture.iter().sum::<f64>() / count,
            };
            let mapping = Mapping::new(&scene, Range::NORMAL, 256);
            for (i, expected) in expected.into_iter().enumerate() {
                let place = to_pq(ramp(i * 125)) / mapping.reach * 255.0;
                let (low, high) = (place.floor() as usize, place.ceil() as usize);
                let at = |i: usize| f64::from(mapping.table[i.min(255)]);
                let light = mix(at(low), at(high), place.fract()) * MOST * mapping.exposure;
                let light = (light - Range::NORMAL.black) / (WHITE - Range::NORMAL.black);
                let shown = (light.max(0.0).powf(1.0 / 2.2) * 255.0).round() as i32;
                assert!(
                    (shown - expected).abs() <= 2,
                    "{encoding:?} {end} {area:?}: {shown}, not {expected}, at {i}"
                );
            }
        }
    }

    #[test]
    fn an_hdr_screen_gets_what_it_can_show() {
        let scene = |peak: f64| Scene {
            peak: to_pq(peak),
            average: to_pq(50.0),
            light: 100.0,
        };
        let shown = |peak: f64, screen: f64, value: f64| {
            let mapping = Mapping::new(&scene(peak), Range::up_to(screen), 4096);
            let place = (to_pq(value) / mapping.reach * 4095.0).round() as usize;
            f64::from(mapping.table[place]) * mapping.exposure * MOST
        };
        // It reaches as far as the scene, so nothing changes.
        for value in [1.0, 50.0, 203.0, 1000.0] {
            for screen in [1000.0, MOST] {
                let shown = shown(1000.0, screen, value);
                assert!((shown / value - 1.0).abs() < 0.01, "{shown}, not {value}");
            }
        }
        // What libplacebo's formula gives for a screen of 600 cd/m².
        for (value, expected) in [(10.0, 7.6), (50.0, 38.6), (203.0, 149.5), (1000.0, 600.0)] {
            let shown = shown(1000.0, 600.0, value);
            assert!((shown / expected - 1.0).abs() < 0.02, "{value}: {shown}");
        }
        // HLG is made for the screen, and its white is at three quarters (ITU-R BT.2408).
        let hlg = Hdr {
            encoding: Encoding::Hlg,
            peak: None,
        };
        let (scale, power) = hlg.system(Range::up_to(MOST));
        let white = f64::from(hlg.table(5)[3]);
        let white = MOST * scale * white * white.powf(power);
        assert!((white / WHITE - 1.0).abs() < 0.01, "{white}");
        assert_eq!(hlg.system(Range::up_to(600.0)).0, 0.06);
    }

    #[test]
    fn a_new_scene_counts_at_once() {
        let scene = |average| Scene {
            peak: 0.7,
            average,
            light: 100.0,
        };
        let mut shown = scene(0.3);
        shown.follow(scene(0.305), 1.0);
        assert!((0.3001..0.301).contains(&shown.average));
        shown.follow(scene(0.5), 1.0);
        assert!((shown.average - 0.5).abs() < 1e-9);
        // The same change in a tenth of the picture is not a new scene.
        shown.follow(scene(0.4), 0.1);
        assert!(shown.average > 0.49);
    }

    #[test]
    fn pq_goes_both_ways() {
        for brightness in [0.01, 1.0, 203.0, 1000.0, 10_000.0] {
            assert!((from_pq(to_pq(brightness)) / brightness - 1.0).abs() < 1e-9);
        }
    }
}
