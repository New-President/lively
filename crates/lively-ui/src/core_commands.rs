//! RunnerService's line protocol, separate from the protobuf command pipe.
//!
//! The core owns redirected stdin and writes one command followed by `\n`,
//! flushing after each write. Case and CRLF/LF do not matter. EOF only ends this
//! listener; closing the main window remains the core's process/window action.
use std::io::{self, BufRead, Read};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CoreCommand {
    Show,
    LibraryPreview(crate::preview::Preview),
    LibraryPreviewClosed(crate::preview::Closed),
    /// Rust runner extension: physical pixels, including negative monitor origins.
    Rect {
        x: i32,
        y: i32,
        width: u32,
        height: u32,
    },
    Busy(bool),
    /// Upstream calls this SHOWCUSTOMISEPANEL but opens the display control panel.
    ControlPanel,
    Updates,
    ReloadSettings,
    /// Rust extension: built-in wallpapers were added to the library.
    ReloadLibrary,
    /// Rust extension: per cent of the built-in wallpapers fetched, `None` when that has ended.
    Download(Option<u8>),
}

impl CoreCommand {
    pub fn parse(line: &str) -> Option<Self> {
        let mut parts = line.trim().splitn(3, char::is_whitespace);
        if parts.next()?.eq_ignore_ascii_case("WM") {
            let verb = parts.next()?;
            if verb.eq_ignore_ascii_case("LIBRARY_PREVIEW") {
                return crate::preview::Preview::parse(
                    serde_json::from_str(parts.next()?.trim()).ok()?,
                )
                .map(Self::LibraryPreview);
            }
            if verb.eq_ignore_ascii_case("LIBRARY_PREVIEW_CLOSED") {
                return crate::preview::Closed::parse(
                    serde_json::from_str(parts.next()?.trim()).ok()?,
                )
                .map(Self::LibraryPreviewClosed);
            }
        }
        let mut words = line.split_ascii_whitespace();
        let group = words.next()?;
        let command = words.next()?;
        if group.eq_ignore_ascii_case("WM") && command.eq_ignore_ascii_case("RECT") {
            let rect = Self::Rect {
                x: words.next()?.parse().ok()?,
                y: words.next()?.parse().ok()?,
                width: words.next()?.parse().ok().filter(|size| *size > 0)?,
                height: words.next()?.parse().ok().filter(|size| *size > 0)?,
            };
            return words.next().is_none().then_some(rect);
        }
        if group.eq_ignore_ascii_case("LM") && command.eq_ignore_ascii_case("DOWNLOAD") {
            let percent = words.next()?.parse().ok().filter(|value| *value <= 100)?;
            return words
                .next()
                .is_none()
                .then_some(Self::Download(Some(percent)));
        }
        if words.next().is_some() {
            return None;
        }
        if group.eq_ignore_ascii_case("WM") && command.eq_ignore_ascii_case("SHOW") {
            return Some(Self::Show);
        }
        if !group.eq_ignore_ascii_case("LM") {
            return None;
        }
        if command.eq_ignore_ascii_case("SHOWBUSY") {
            Some(Self::Busy(true))
        } else if command.eq_ignore_ascii_case("HIDEBUSY") {
            Some(Self::Busy(false))
        } else if command.eq_ignore_ascii_case("SHOWCUSTOMISEPANEL") {
            Some(Self::ControlPanel)
        } else if command.eq_ignore_ascii_case("SHOWAPPUPDATEPAGE") {
            Some(Self::Updates)
        } else if command.eq_ignore_ascii_case("RELOADSETTINGS") {
            Some(Self::ReloadSettings)
        } else if command.eq_ignore_ascii_case("RELOADLIBRARY") {
            Some(Self::ReloadLibrary)
        } else if command.eq_ignore_ascii_case("DOWNLOADEND") {
            Some(Self::Download(None))
        } else {
            None
        }
    }
}

/// Blocking and allocation-bounded: one waiting reader, no timer or polling.
/// A false dispatch result ends the listener when the UI event loop has closed.
/// Malformed, blank, oversized and unknown lines are ignored independently.
pub fn read_commands(
    mut input: impl BufRead,
    mut dispatch: impl FnMut(CoreCommand) -> bool,
) -> io::Result<()> {
    const MAX_LINE: u64 = 64 * 1024;
    let mut line = Vec::with_capacity(MAX_LINE as usize + 1);
    loop {
        line.clear();
        if input
            .by_ref()
            .take(MAX_LINE + 1)
            .read_until(b'\n', &mut line)?
            == 0
        {
            return Ok(());
        }
        if line.len() > MAX_LINE as usize {
            if !line.ends_with(b"\n") {
                // Drain a single invalid record without retaining its contents.
                loop {
                    let available = input.fill_buf()?;
                    if available.is_empty() {
                        return Ok(());
                    }
                    let end = available.iter().position(|byte| *byte == b'\n');
                    let consumed = end.map_or(available.len(), |index| index + 1);
                    input.consume(consumed);
                    if end.is_some() {
                        break;
                    }
                }
            }
            continue;
        }
        if let Ok(line) = std::str::from_utf8(&line)
            && let Some(command) = CoreCommand::parse(line)
            && !dispatch(command)
        {
            return Ok(());
        }
    }
}
