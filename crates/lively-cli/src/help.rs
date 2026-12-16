//! Help, version and error text in the layout of CommandLineParser's
//! `HelpText.AutoBuild` at its redirected-output width of 80 columns.

use crate::grammar::{ParseError, Rejection, Verb};

const WIDTH: usize = 80;
const HELP: (&str, &str) = ("help", "Display this help screen.");
const HELP_VERB: (&str, &str) = ("help", "Display more information on a specific command.");
const VERSION: (&str, &str) = ("version", "Display version information.");

impl Rejection {
    /// The text upstream writes to standard error for this command line.
    /// `program` and `version` form the first line.
    pub fn render(&self, program: &str, version: &str) -> String {
        let mut text = format!("{program} {version}\n");
        if matches!(self, Rejection::Version) {
            return text;
        }
        text.push_str("License GPL-3.0-only");
        let verb = match self {
            Rejection::Version => unreachable!("handled above"),
            Rejection::Help(verb) => *verb,
            Rejection::Invalid { verb, errors } => {
                // A `--help` that came too late is not reported: the help below
                // is the answer to it.
                let mut reported = errors
                    .iter()
                    .filter(|error| {
                        !matches!(error, ParseError::UnknownOption(name)
                            if name.eq_ignore_ascii_case("help"))
                    })
                    .peekable();
                if reported.peek().is_some() {
                    text.push_str("\n\nERROR(S):");
                }
                for error in reported {
                    text.push('\n');
                    text.push_str(&wrap(&format!("  {error}"), WIDTH).join("\n"));
                }
                Some(*verb)
            }
        };
        text.push_str("\n\n");

        let rows: Vec<(String, String)> = match verb {
            Some(verb) => verb
                .options()
                .iter()
                .map(|option| {
                    let required = if option.required { "Required. " } else { "" };
                    (
                        format!("--{}", option.name),
                        format!("{required}{}", option.help),
                    )
                })
                .chain([HELP, VERSION].map(|(n, h)| (format!("--{n}"), h.to_owned())))
                .collect(),
            None => Verb::ALL
                .into_iter()
                .map(|verb| {
                    let default = if verb == Verb::App {
                        "(Default Verb) "
                    } else {
                        ""
                    };
                    (
                        verb.name().to_owned(),
                        format!("{default}{}", verb.help_text()),
                    )
                })
                .chain([HELP_VERB, VERSION].map(|(n, h)| (n.to_owned(), h.to_owned())))
                .collect(),
        };

        let longest = rows.iter().map(|row| row.0.len()).max().unwrap_or(0);
        let indent = longest + 6;
        for (name, help) in rows {
            let wrapped = wrap(&help, WIDTH - indent).join(&format!("\n{:indent$}", ""));
            text.push_str(&format!("  {name:<longest$}    {wrapped}\n\n"));
        }
        text
    }
}

/// `TextWrapper.WordWrap`: greedy, keeping each line's own leading spaces.
fn wrap(text: &str, width: usize) -> Vec<String> {
    let mut lines = Vec::new();
    for line in text.trim_end().replace('\r', "").split('\n') {
        let body = line.trim_start();
        let indent = (line.chars().count() - body.chars().count()).min(width.saturating_sub(1));
        let width = width.saturating_sub(indent).max(1);
        let mut wrapped: Vec<String> = Vec::new();
        for mut word in body.split(' ') {
            let length = word.chars().count();
            match wrapped.last_mut() {
                Some(last) if length == 0 || last.chars().count() + length <= width => {
                    last.push_str(word);
                    last.push(' ');
                }
                _ => loop {
                    let split = word.char_indices().nth(width).map_or(word.len(), |c| c.0);
                    let (head, tail) = word.split_at(split);
                    wrapped.push(format!("{head} "));
                    word = tail;
                    if word.is_empty() {
                        break;
                    }
                },
            }
        }
        lines.extend(
            wrapped
                .iter()
                .map(|l| format!("{:indent$}{}", "", l.trim_end())),
        );
    }
    lines
}
