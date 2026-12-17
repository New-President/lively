//! Command line grammar of Lively, shared by `Livelycu` and by the core, which
//! receives the same words over IPC and parses them with [`parse`].
//!
//! ```
//! use lively_cli::{Command, parse};
//! let Ok(Command::CloseWallpaper(options)) = parse(&["closewp", "--monitor", "-1"]) else {
//!     panic!("not a close command");
//! };
//! assert_eq!(options.monitor, -1);
//! ```

pub mod client;
mod grammar;
mod help;
pub mod lifecycle;
mod options;

pub use grammar::{ParseError, Rejection, Verb, parse};
pub use options::*;
