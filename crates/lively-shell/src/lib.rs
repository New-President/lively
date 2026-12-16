//! The Windows shell parts of the Lively core process: tray icon and menu,
//! startup registration and tasks, per-run logs, session end, theme watching,
//! the update timer and taskbar theming.
//!
//! The core holds one [`native::shell::Shell`] on its message-loop thread; see
//! `examples/wiring.rs`. The other modules are policies without Win32 calls
//! (except the log's clock), behind traits where they change the system.
pub mod logging;
pub mod native;
pub mod startup;
pub mod taskbar;
pub mod tray;

pub use native::shell::{Backends, Shell, ShellConfig, ShellEvent};
