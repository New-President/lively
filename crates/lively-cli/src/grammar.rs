//! The argument grammar of `CommandlineArgs.cs`, as CommandLineParser 2.9.1 with
//! `Parser.Default` reads it: case-sensitive verbs and long names, `app` as the
//! default verb, automatic `help`/`version`, parsing with the invariant culture.
//!
//! All options of these definitions are "scalar" (nullable bools included), so
//! each takes one value. These library behaviours are kept on purpose, because
//! they decide what upstream accepts:
//!
//! * Unbound words are ignored (`Livelycu foo` is a valid, empty `app` command).
//! * A lone `--` is dropped.
//! * Names and values are paired in order after all other words are removed, so
//!   `--volume --play true` sets the volume to the text `play`, and a trailing
//!   name without a value (`--volume`) is ignored.

use crate::options::*;

/// The verbs, in the order upstream registers them (the order `help` lists).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verb {
    App,
    SetWallpaper,
    CustomiseWallpaper,
    CloseWallpaper,
    ScreenSaver,
    SeekWallpaper,
    Screenshot,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    Bool,
    Int,
    Text,
}

#[derive(Debug)]
pub(crate) struct OptionSpec {
    pub name: &'static str,
    pub kind: Kind,
    pub required: bool,
    pub help: &'static str,
}

const fn optional(name: &'static str, kind: Kind, help: &'static str) -> OptionSpec {
    OptionSpec {
        name,
        kind,
        required: false,
        help,
    }
}

const fn required(name: &'static str, kind: Kind, help: &'static str) -> OptionSpec {
    OptionSpec {
        name,
        kind,
        required: true,
        help,
    }
}

const APP: &[OptionSpec] = &[
    optional("showApp", Kind::Bool, "Open app window (true/false)."),
    optional(
        "showIcons",
        Kind::Bool,
        "Desktop icons visibility (true/false).",
    ),
    optional(
        "volume",
        Kind::Text,
        "Wallpaper audio level (0-100) or +/- for increment/decrement resp.",
    ),
    optional("play", Kind::Bool, "Wallpaper playback state (true/false)."),
    optional("startup", Kind::Bool, "Start with Windows (true/false)."),
    optional("shutdown", Kind::Bool, "Quit application."),
    optional("restart", Kind::Bool, "Quit and relaunch application."),
    optional(
        "layout",
        Kind::Text,
        "Set wallpaper placement method (per, span or duplicate).",
    ),
];

const SET_WALLPAPER: &[OptionSpec] = &[
    required(
        "file",
        Kind::Text,
        "Directory containing LivelyInfo.json project file or path to media file.\nSpecial parameter(s):\nrandom",
    ),
    optional(
        "monitor",
        Kind::Int,
        "Index of the monitor to load the wallpaper on (optional).",
    ),
];

const CUSTOMISE_WALLPAPER: &[OptionSpec] = &[
    required("property", Kind::Text, "syntax: keyvalue=value"),
    optional(
        "monitor",
        Kind::Int,
        "Index of the monitor to apply the wallpaper customisation.",
    ),
];

const CLOSE_WALLPAPER: &[OptionSpec] = &[required(
    "monitor",
    Kind::Int,
    "Index of the monitor to close wallpaper, if -1 all running wallpapers are closed.",
)];

const SCREEN_SAVER: &[OptionSpec] = &[
    optional(
        "preview",
        Kind::Int,
        "Show the ss in the ss selection dialog box, number represents the handle to the parent's window.",
    ),
    optional(
        "configure",
        Kind::Bool,
        "Show the ss configuration dialog box.",
    ),
    optional(
        "show",
        Kind::Bool,
        "Show the ss full-screen, false cancels running ss.",
    ),
    optional(
        "showExclusive",
        Kind::Bool,
        "Show the ss full-screen and avoid running wallpaper (if not running already.) To be used on app startup.",
    ),
    optional(
        "fadeIn",
        Kind::Bool,
        "Show fade-in transition at the start.",
    ),
];

const SEEK_WALLPAPER: &[OptionSpec] = &[
    required(
        "value",
        Kind::Text,
        "Seek percentage, optionally add +/- to seek from current position.",
    ),
    optional(
        "monitor",
        Kind::Int,
        "Index of the monitor to load the wallpaper on (optional).",
    ),
];

const SCREENSHOT: &[OptionSpec] = &[
    required("file", Kind::Text, "Save filepath (.jpg)"),
    optional(
        "monitor",
        Kind::Int,
        "Index of the monitor to capture screenshot.",
    ),
];

impl Verb {
    pub const ALL: [Verb; 7] = [
        Verb::App,
        Verb::SetWallpaper,
        Verb::CustomiseWallpaper,
        Verb::CloseWallpaper,
        Verb::ScreenSaver,
        Verb::SeekWallpaper,
        Verb::Screenshot,
    ];

    /// The word typed on the command line.
    pub const fn name(self) -> &'static str {
        match self {
            Verb::App => "app",
            Verb::SetWallpaper => "setwp",
            Verb::CustomiseWallpaper => "setprop",
            Verb::CloseWallpaper => "closewp",
            Verb::ScreenSaver => "screensaver",
            Verb::SeekWallpaper => "seekwp",
            Verb::Screenshot => "screenshot",
        }
    }

    pub const fn help_text(self) -> &'static str {
        match self {
            Verb::App => "Application controls.",
            Verb::SetWallpaper => "Apply wallpaper.",
            Verb::CustomiseWallpaper => "Customise wallpaper.",
            Verb::CloseWallpaper => "Close wallpaper.",
            Verb::ScreenSaver => "Screen saver control.",
            Verb::SeekWallpaper => "Set wallpaper playback position.",
            Verb::Screenshot => "Take wallpaper screenshot.",
        }
    }

    /// Long option names this verb accepts, without the leading `--`.
    pub fn option_names(self) -> impl Iterator<Item = &'static str> {
        self.options().iter().map(|option| option.name)
    }

    pub(crate) const fn options(self) -> &'static [OptionSpec] {
        match self {
            Verb::App => APP,
            Verb::SetWallpaper => SET_WALLPAPER,
            Verb::CustomiseWallpaper => CUSTOMISE_WALLPAPER,
            Verb::CloseWallpaper => CLOSE_WALLPAPER,
            Verb::ScreenSaver => SCREEN_SAVER,
            Verb::SeekWallpaper => SEEK_WALLPAPER,
            Verb::Screenshot => SCREENSHOT,
        }
    }

    fn from_name(name: &str) -> Option<Verb> {
        Verb::ALL.into_iter().find(|verb| verb.name() == name)
    }
}

/// One reason a command line was not accepted. `Display` gives upstream's text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParseError {
    /// Malformed `--name=value` word.
    BadToken(String),
    UnknownOption(String),
    /// The value of this option could not be converted to its type.
    BadFormat(&'static str),
    MissingRequired(&'static str),
    Repeated(&'static str),
}

impl std::fmt::Display for ParseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::BadToken(token) => write!(f, "Token '{token}' is not recognized."),
            Self::UnknownOption(name) => write!(f, "Option '{name}' is unknown."),
            Self::BadFormat(name) => write!(f, "Option '{name}' is defined with a bad format."),
            Self::MissingRequired(name) => write!(f, "Required option '{name}' is missing."),
            Self::Repeated(name) => write!(f, "Option '{name}' is defined multiple times."),
        }
    }
}

impl std::error::Error for ParseError {}

/// A command line that produced no command: help, version or errors.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Rejection {
    /// Help was asked for; `None` asks for the list of verbs.
    Help(Option<Verb>),
    Version,
    Invalid {
        verb: Verb,
        errors: Vec<ParseError>,
    },
}

/// Parse the arguments that follow the program name.
pub fn parse<S: AsRef<str>>(args: &[S]) -> Result<Command, Rejection> {
    let args: Vec<&str> = args.iter().map(AsRef::as_ref).collect();
    let (verb, rest) = match args.first().copied() {
        None => (Verb::App, &args[..]),
        Some("help" | "--help") => {
            return Err(Rejection::Help(
                args.get(1).and_then(|name| Verb::from_name(name)),
            ));
        }
        Some("version" | "--version") => return Err(Rejection::Version),
        Some(first) => match Verb::from_name(first) {
            Some(verb) => (verb, &args[1..]),
            None => (Verb::App, &args[..]),
        },
    };
    // Only the first word after the verb asks for help or the version.
    match rest.first().copied() {
        Some("--help") => return Err(Rejection::Help(Some(verb))),
        Some("--version") => return Err(Rejection::Version),
        _ => {}
    }
    bind(verb, rest)
        .map(|values| build(verb, values))
        .map_err(|errors| Rejection::Invalid { verb, errors })
}

enum Token<'a> {
    Name(&'a str),
    Value(&'a str),
}

/// `Tokenizer.Tokenize`, before unknown names are removed.
fn tokenize<'a>(args: &[&'a str], errors: &mut Vec<ParseError>) -> Vec<Token<'a>> {
    let mut tokens = Vec::with_capacity(args.len());
    for &arg in args {
        if let Some(text) = arg.strip_prefix("--") {
            if text.is_empty() {
                continue;
            }
            match text.find('=') {
                None | Some(0) => tokens.push(Token::Name(text)),
                Some(index) => {
                    let name = &text[..index];
                    match assigned_value(&text[index + 1..]) {
                        // A one-character name cannot be assigned this way.
                        Some(value) if name.encode_utf16().count() > 1 => {
                            tokens.push(Token::Name(name));
                            tokens.push(Token::Value(value));
                        }
                        _ => errors.push(ParseError::BadToken(arg.to_owned())),
                    }
                }
            }
        } else if let Some(text) = arg.strip_prefix('-') {
            let mut chars = text.chars();
            match chars.next() {
                // A lone dash and negative numbers are values.
                None => tokens.push(Token::Value(arg)),
                Some(first) if first.is_ascii_digit() => tokens.push(Token::Value(arg)),
                // There are no short options: the first letter is taken as an
                // (unknown) name and the rest as its value.
                Some(first) => {
                    tokens.push(Token::Name(&text[..first.len_utf8()]));
                    if !chars.as_str().is_empty() {
                        tokens.push(Token::Value(chars.as_str()));
                    }
                }
            }
        } else {
            tokens.push(Token::Value(arg));
        }
    }
    tokens
}

/// The value part of `--name=value`: the C# pattern is `^([^=]+)=([^ ].*)$`.
fn assigned_value(value: &str) -> Option<&str> {
    let mut chars = value.chars();
    if chars.next()? == ' ' {
        return None;
    }
    // `.` does not match a newline, and `$` may precede one final newline.
    let first_length = value.len() - chars.as_str().len();
    let tail = chars.as_str();
    let tail = tail.strip_suffix('\n').unwrap_or(tail);
    (!tail.contains('\n')).then(|| &value[..first_length + tail.len()])
}

enum Value {
    Bool(bool),
    Int(i32),
    Text(String),
}

fn convert(kind: Kind, text: &str) -> Option<Value> {
    match kind {
        Kind::Text => Some(Value::Text(text.to_owned())),
        // Boolean.Parse.
        Kind::Bool => {
            let text = text.trim_matches(|c: char| c.is_whitespace() || c == '\0');
            if text.eq_ignore_ascii_case("true") {
                Some(Value::Bool(true))
            } else if text.eq_ignore_ascii_case("false") {
                Some(Value::Bool(false))
            } else {
                None
            }
        }
        // Int32.Parse with NumberStyles.Integer.
        Kind::Int => text
            .trim_matches(is_number_space)
            .parse()
            .ok()
            .map(Value::Int),
    }
}

/// The white space .NET number parsing skips.
pub(crate) fn is_number_space(c: char) -> bool {
    matches!(c, '\t'..='\r' | ' ')
}

/// Partition, map and validate the options of one verb.
fn bind(verb: Verb, args: &[&str]) -> Result<Vec<Option<Value>>, Vec<ParseError>> {
    let specs = verb.options();
    let known = |name: &str| specs.iter().find(|spec| spec.name == name);

    let mut errors = Vec::new();
    let tokens = tokenize(args, &mut errors);

    // `flat` alternates name, value. A name whose value is missing makes the
    // following name act as that value, exactly as upstream pairs them.
    let mut flat: Vec<&str> = Vec::new();
    let mut names: Vec<&str> = Vec::new();
    let mut waiting = false;
    for token in &tokens {
        match *token {
            Token::Name(name) if known(name).is_some() => {
                flat.push(name);
                names.push(name);
                waiting = true;
            }
            Token::Name(name) => errors.push(ParseError::UnknownOption(name.to_owned())),
            Token::Value(value) if waiting => {
                flat.push(value);
                waiting = false;
            }
            Token::Value(_) => {}
        }
    }

    let mut values = Vec::with_capacity(specs.len());
    for spec in specs {
        let (pairs, _) = flat.as_chunks::<2>();
        let value = pairs
            .iter()
            .rfind(|pair| pair[0] == spec.name)
            .map(|pair| pair[1]);
        let converted = value.and_then(|text| convert(spec.kind, text));
        if value.is_some() && converted.is_none() {
            errors.push(ParseError::BadFormat(spec.name));
        }
        values.push(converted);
    }

    for (spec, value) in specs.iter().zip(&values) {
        if spec.required && value.is_none() {
            errors.push(ParseError::MissingRequired(spec.name));
        }
    }

    // Repeated options, reported in the order they first appear.
    for (index, &name) in names.iter().enumerate() {
        if names[..index].contains(&name) || names.iter().filter(|&&n| n == name).count() < 2 {
            continue;
        }
        if let Some(position) = specs.iter().position(|spec| spec.name == name)
            && values[position].is_some()
        {
            errors.push(ParseError::Repeated(specs[position].name));
        }
    }

    if errors.is_empty() {
        return Ok(values);
    }
    // The library reports equal errors once (`Enumerable.Except`).
    let mut distinct: Vec<ParseError> = Vec::with_capacity(errors.len());
    for error in errors {
        if !distinct.contains(&error) {
            distinct.push(error);
        }
    }
    Err(distinct)
}

/// Values in the order of the verb's option table.
fn build(verb: Verb, values: Vec<Option<Value>>) -> Command {
    let mut values = values.into_iter();
    let mut next = move || values.next().flatten();
    macro_rules! take {
        ($variant:ident) => {
            match next() {
                Some(Value::$variant(value)) => Some(value),
                _ => None,
            }
        };
    }
    // Required options are present: `bind` rejected the command line otherwise.
    macro_rules! require {
        ($variant:ident) => {
            take!($variant).unwrap_or_default()
        };
    }
    match verb {
        Verb::App => Command::App(AppOptions {
            show_app: take!(Bool),
            show_icons: take!(Bool),
            volume: take!(Text),
            play: take!(Bool),
            startup: take!(Bool),
            shutdown: take!(Bool),
            restart: take!(Bool),
            layout: take!(Text),
        }),
        Verb::SetWallpaper => Command::SetWallpaper(SetWallpaperOptions {
            file: require!(Text),
            monitor: take!(Int),
        }),
        Verb::CustomiseWallpaper => Command::CustomiseWallpaper(CustomiseWallpaperOptions {
            property: require!(Text),
            monitor: take!(Int),
        }),
        Verb::CloseWallpaper => Command::CloseWallpaper(CloseWallpaperOptions {
            monitor: require!(Int),
        }),
        Verb::ScreenSaver => Command::ScreenSaver(ScreenSaverOptions {
            preview: take!(Int),
            configure: take!(Bool),
            show: take!(Bool),
            show_exclusive: take!(Bool),
            fade_in: take!(Bool),
        }),
        Verb::SeekWallpaper => Command::SeekWallpaper(SeekWallpaperOptions {
            value: require!(Text),
            monitor: take!(Int),
        }),
        Verb::Screenshot => Command::Screenshot(ScreenshotOptions {
            file: require!(Text),
            monitor: take!(Int),
        }),
    }
}
