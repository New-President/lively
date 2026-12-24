//! Reads an icon. Slint also hands over fonts for the text of a picture, which are not used.
use crate::tiny_skia::Size;
use std::{fmt, sync::Arc};
use zeno::{Cap, Command, Fill, Join, PathBuilder, PathData, Stroke, Transform};

#[derive(Debug)]
pub enum Error {
    InvalidSize,
    /// Not an icon that this crate can draw, and what is in the way.
    Unsupported(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidSize => f.write_str("the SVG has no valid size"),
            Self::Unsupported(what) => write!(f, "cannot draw this in an SVG: {what}"),
        }
    }
}

impl std::error::Error for Error {}

pub(crate) enum Paint {
    Fill([f32; 4], Fill),
    Stroke([f32; 4], Stroke<'static>),
}

pub(crate) struct Shape {
    pub path: Vec<Command>,
    pub paint: Paint,
    pub multiply: bool,
}

pub struct Tree {
    size: Size,
    /// From the numbers in the file to pixels at this size.
    pub(crate) view: Transform,
    pub(crate) shapes: Vec<Shape>,
}

/// What an element hands on to those in it.
#[derive(Clone)]
struct Look {
    fill: Option<[f32; 3]>,
    fill_opacity: f32,
    rule: Fill,
    stroke: Option<[f32; 3]>,
    stroke_opacity: f32,
    line: Stroke<'static>,
    multiply: bool,
}

type Attributes<'a> = Vec<(&'a str, &'a str)>;

impl Tree {
    pub fn size(&self) -> Size {
        self.size
    }

    pub fn from_data(data: &[u8], _: &Options<'_>) -> Result<Self, Error> {
        let text = std::str::from_utf8(data).map_err(|_| unsupported("not UTF-8"))?;
        let mut tree = None;
        let mut open = vec![Look {
            fill: Some([0.0; 3]),
            fill_opacity: 1.0,
            rule: Fill::NonZero,
            stroke: None,
            stroke_opacity: 1.0,
            line: Stroke::default(),
            multiply: false,
        }];
        // How many shapes were there when a group that multiplies began.
        let mut blended = None;
        for tag in text.split('<').skip(1) {
            let (tag, _) = tag.split_once('>').ok_or_else(|| unsupported(tag))?;
            if tag.starts_with(['?', '!']) {
                continue;
            }
            if tag.starts_with('/') {
                open.pop();
            } else {
                let (tag, alone) = tag.strip_suffix('/').map_or((tag, false), |tag| (tag, true));
                let (name, attributes) = attributes(tag)?;
                let before = open.last().ok_or_else(|| unsupported(name))?;
                let mut look = before.clone();
                let own = look.read(&attributes)?;
                let shapes = tree.as_ref().map_or(0, |tree: &Self| tree.shapes.len());
                if look.multiply && !before.multiply {
                    blended = Some(shapes);
                }
                match (name, &mut tree) {
                    ("svg", None) => tree = Some(Self::new(own)?),
                    ("g", Some(_)) => own.first().map_or(Ok(()), |own| Err(unsupported(own.0)))?,
                    ("path" | "circle", Some(tree)) => {
                        // Several shapes would first have to become one picture.
                        if look.multiply && blended.is_some_and(|first| first < shapes) {
                            return Err(unsupported("mix-blend-mode of several shapes"));
                        }
                        tree.draw(&look, shape(name, own)?);
                    }
                    _ => return Err(unsupported(name)),
                }
                if !alone {
                    open.push(look);
                }
            }
        }
        tree.ok_or(Error::InvalidSize)
    }

    fn new(own: Attributes<'_>) -> Result<Self, Error> {
        let (mut width, mut height, mut view) = (None, None, None);
        for (name, value) in own {
            match name {
                "width" => width = Some(number(value)?),
                "height" => height = Some(number(value)?),
                "viewBox" => {
                    let parts: Result<Vec<_>, _> = value.split_whitespace().map(number).collect();
                    view = <[f32; 4]>::try_from(parts?).ok();
                }
                _ if name == "xmlns" || name.starts_with("xmlns:") => {}
                _ => return Err(unsupported(name)),
            }
        }
        let (Some(width), Some(height)) = (width, height) else {
            return Err(Error::InvalidSize);
        };
        let [left, top, across, down] = view.unwrap_or([0.0, 0.0, width, height]);
        if [width, height, across, down].iter().any(|side| *side <= 0.0) {
            return Err(Error::InvalidSize);
        }
        // As large as fits, in the middle.
        let scale = (width / across).min(height / down);
        let view = Transform::translation(-left - across / 2.0, -top - down / 2.0)
            .then_scale(scale, scale)
            .then_translate(width / 2.0, height / 2.0);
        Ok(Self {
            size: Size { width, height },
            view,
            shapes: Vec::new(),
        })
    }

    fn draw(&mut self, look: &Look, path: Vec<Command>) {
        let opaque = |[r, g, b]: [f32; 3], a: f32| [r * a, g * a, b * a, a];
        let fill = look
            .fill
            .map(|color| Paint::Fill(opaque(color, look.fill_opacity), look.rule));
        let stroke = look
            .stroke
            .map(|color| Paint::Stroke(opaque(color, look.stroke_opacity), look.line));
        for paint in fill.into_iter().chain(stroke) {
            self.shapes.push(Shape {
                path: path.clone(),
                paint,
                multiply: look.multiply,
            });
        }
    }
}

impl Look {
    /// Takes what is handed on and returns the attributes of the element itself.
    fn read<'a>(&mut self, attributes: &[(&'a str, &'a str)]) -> Result<Attributes<'a>, Error> {
        let mut own = Vec::new();
        for &(name, value) in attributes {
            if name == "style" {
                for part in value.split(';').filter(|part| !part.trim().is_empty()) {
                    let (name, value) = part.split_once(':').ok_or_else(|| unsupported(part))?;
                    if !self.set(name.trim(), value.trim())? {
                        return Err(unsupported(name));
                    }
                }
            } else if !self.set(name, value)? {
                own.push((name, value));
            }
        }
        Ok(own)
    }

    fn set(&mut self, name: &str, value: &str) -> Result<bool, Error> {
        match (name, value) {
            ("fill", _) => self.fill = color(value)?,
            ("fill-opacity", _) => self.fill_opacity = number(value)?,
            ("fill-rule", "nonzero") => self.rule = Fill::NonZero,
            ("fill-rule", "evenodd") => self.rule = Fill::EvenOdd,
            ("stroke", _) => self.stroke = color(value)?,
            ("stroke-opacity", _) => self.stroke_opacity = number(value)?,
            ("stroke-width", _) => self.line.width = number(value)?,
            ("stroke-linejoin", "miter") => self.line.join = Join::Miter,
            ("stroke-linejoin", "round") => self.line.join = Join::Round,
            ("stroke-linejoin", "bevel") => self.line.join = Join::Bevel,
            ("stroke-linecap", "butt") => _ = self.line.cap(Cap::Butt),
            ("stroke-linecap", "round") => _ = self.line.cap(Cap::Round),
            ("stroke-linecap", "square") => _ = self.line.cap(Cap::Square),
            // An icon is drawn on nothing, so its outermost group is isolated anyway.
            ("isolation", "isolate") => {}
            ("mix-blend-mode", "multiply") => self.multiply = true,
            _ => return Ok(false),
        }
        Ok(true)
    }
}

fn shape(name: &str, own: Attributes<'_>) -> Result<Vec<Command>, Error> {
    let mut path = Vec::new();
    let (mut x, mut y, mut radius) = (0.0, 0.0, 0.0);
    for (attribute, value) in own {
        match (name, attribute) {
            ("path", "d") => {
                let value = single_arcs(value)?;
                zeno::validate_svg(&value).map_err(|at| {
                    unsupported(value.get(at.saturating_sub(1)..).unwrap_or(&value))
                })?;
                path = value.as_str().commands().collect();
            }
            ("circle", "cx") => x = number(value)?,
            ("circle", "cy") => y = number(value)?,
            ("circle", "r") => radius = number(value)?,
            _ => return Err(unsupported(attribute)),
        }
    }
    if name == "circle" {
        path.add_circle((x, y), radius);
    }
    Ok(path)
}

/// How many bytes the number at the start of `text` has.
fn number_length(text: &str) -> usize {
    let digits = text.trim_start_matches(['-', '+']);
    let mut point = false;
    let end = digits
        .find(|c: char| match c {
            '.' => std::mem::replace(&mut point, true),
            _ => !c.is_ascii_digit(),
        })
        .unwrap_or(digits.len());
    text.len() - digits.len() + end
}

/// Gives every arc its letter: zeno stops at some arcs that share one.
fn single_arcs(path: &str) -> Result<String, Error> {
    let mut result = String::new();
    let mut rest = path;
    while let Some(letter) = rest.chars().next() {
        let after = &rest[letter.len_utf8()..];
        let end = after
            .find(|c: char| c.is_ascii_alphabetic())
            .unwrap_or(after.len());
        let (mut numbers, next) = after.split_at(end);
        rest = next;
        if !matches!(letter, 'a' | 'A') {
            result.push(letter);
            result.push_str(numbers);
            continue;
        }
        let separator = |c: char| c == ',' || c.is_ascii_whitespace();
        while !numbers.trim_start_matches(separator).is_empty() {
            result.push(letter);
            for i in 0..7 {
                numbers = numbers.trim_start_matches(separator);
                let length = match i {
                    // Two of the numbers are only 0 or 1.
                    3 | 4 => numbers.len().min(1),
                    _ => number_length(numbers),
                };
                if length == 0 {
                    return Err(unsupported(path));
                }
                result.push_str(&numbers[..length]);
                result.push(' ');
                numbers = &numbers[length..];
            }
        }
    }
    Ok(result)
}

fn unsupported(what: &str) -> Error {
    Error::Unsupported(what.into())
}

/// The name of an element and its attributes.
fn attributes(tag: &str) -> Result<(&str, Attributes<'_>), Error> {
    let (name, mut rest) = tag
        .split_once(|c: char| c.is_ascii_whitespace())
        .unwrap_or((tag, ""));
    let mut attributes = Vec::new();
    while !rest.trim_start().is_empty() {
        let quoted = rest.split_once('=').and_then(|(name, value)| {
            let value = value.trim_start();
            let quote = value.chars().next().filter(|c| matches!(c, '"' | '\''))?;
            let (value, rest) = value[1..].split_once(quote)?;
            Some((name.trim(), value, rest))
        });
        let (name, value, after) = quoted.ok_or_else(|| unsupported(rest))?;
        attributes.push((name, value));
        rest = after;
    }
    Ok((name, attributes))
}

fn number(value: &str) -> Result<f32, Error> {
    let value = value.trim();
    value
        .strip_suffix("px")
        .unwrap_or(value)
        .parse()
        .map_err(|_| unsupported(value))
}

fn color(value: &str) -> Result<Option<[f32; 3]>, Error> {
    match value {
        "none" => return Ok(None),
        "black" => return Ok(Some([0.0; 3])),
        "white" => return Ok(Some([1.0; 3])),
        _ => {}
    }
    let parts = value
        .strip_prefix('#')
        .filter(|digits| matches!(digits.len(), 3 | 6))
        .and_then(|digits| {
            let all = u32::from_str_radix(digits, 16).ok()?;
            Some(match digits.len() {
                3 => [all >> 8, all >> 4 & 15, all & 15].map(|part| part * 17),
                _ => [all >> 16, all >> 8 & 255, all & 255],
            })
        })
        .ok_or_else(|| unsupported(value))?;
    Ok(Some(parts.map(|part| part as f32 / 255.0)))
}

/// How Slint hands fonts over. Nothing here is ever called.
#[derive(Default)]
pub struct Options<'a> {
    pub font_resolver: FontResolver<'a>,
}

type SelectFont<'a> =
    Box<dyn Fn(&Font, &mut Arc<fontdb::Database>) -> Option<fontdb::ID> + Send + Sync + 'a>;
type SelectFallback<'a> = Box<
    dyn Fn(char, &[fontdb::ID], &mut Arc<fontdb::Database>) -> Option<fontdb::ID>
        + Send
        + Sync
        + 'a,
>;

pub struct FontResolver<'a> {
    pub select_font: SelectFont<'a>,
    pub select_fallback: SelectFallback<'a>,
}

impl Default for FontResolver<'_> {
    fn default() -> Self {
        Self {
            select_font: Box::new(|_, _| None),
            select_fallback: Box::new(|_, _, _| None),
        }
    }
}

pub enum FontFamily {
    Serif,
    SansSerif,
    Cursive,
    Fantasy,
    Monospace,
    Named(String),
}

#[derive(Clone, Copy)]
pub enum FontStyle {
    Normal,
    Italic,
    Oblique,
}

#[derive(Clone, Copy)]
pub enum FontStretch {
    UltraCondensed,
    ExtraCondensed,
    Condensed,
    SemiCondensed,
    Normal,
    SemiExpanded,
    Expanded,
    ExtraExpanded,
    UltraExpanded,
}

pub struct Font {
    families: Vec<FontFamily>,
    style: FontStyle,
    stretch: FontStretch,
    weight: u16,
}

impl Font {
    pub fn families(&self) -> &[FontFamily] {
        &self.families
    }

    pub fn style(&self) -> FontStyle {
        self.style
    }

    pub fn stretch(&self) -> FontStretch {
        self.stretch
    }

    pub fn weight(&self) -> u16 {
        self.weight
    }
}

pub mod fontdb {
    use std::sync::Arc;

    #[derive(Clone, Copy, PartialEq)]
    pub struct ID;

    pub enum Source {
        Binary(Arc<dyn AsRef<[u8]> + Send + Sync>),
    }

    pub struct FaceInfo {
        pub index: u32,
    }

    #[derive(Clone, Default)]
    pub struct Database;

    impl Database {
        pub fn load_font_source(&mut self, _: Source) -> Vec<ID> {
            Vec::new()
        }

        pub fn face(&self, _: ID) -> Option<&FaceInfo> {
            None
        }
    }
}
