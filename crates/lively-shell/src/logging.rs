//! Per-run log files as upstream's NLog 6 writes them (`Nlog.config`):
//! `yyyyMMdd_HHmmss.txt`, then `_01`, `_02`, ... past 50 MB, Debug and up in
//! the file, Info and up also on the console. Writes are synchronous: there is
//! no appender thread and nothing to flush on exit.
//!
//! `lively_common::logging::rolling_dispatch` rotates daily and is not used.
use std::{
    backtrace::Backtrace,
    fmt,
    fs::{File, OpenOptions},
    io::{self, Write},
    path::{Path, PathBuf},
    sync::{Arc, Mutex, TryLockError},
    time::{Duration, UNIX_EPOCH},
};

use tracing::{Event, Level, Metadata, Subscriber};
use tracing_subscriber::{
    fmt::{FmtContext, FormatEvent, FormatFields, MakeWriter, format::Writer},
    registry::LookupSpan,
};
use windows::Win32::System::SystemInformation::GetLocalTime;

/// `archiveAboveSize`.
const SIZE_LIMIT: u64 = 50_000_000;
/// `maxArchiveFiles`. Like NLog with a date in the file name, this counts every
/// older log in the directory, from this run or earlier ones.
const MAX_ARCHIVES: usize = 4;

/// The file name stem for a run starting now, in local time.
pub fn local_stamp() -> String {
    // SAFETY: returns a plain value.
    let t = unsafe { GetLocalTime() };
    format!(
        "{:04}{:02}{:02}_{:02}{:02}{:02}",
        t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond
    )
}

/// NLog's `${longdate}`.
fn long_date() -> String {
    // SAFETY: returns a plain value.
    let t = unsafe { GetLocalTime() };
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02}.{:03}0",
        t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond, t.wMilliseconds
    )
}

/// A handle to this run's log file; clones share it.
#[derive(Clone)]
pub struct RunLog {
    inner: Arc<Mutex<State>>,
    console: bool,
}

struct State {
    directory: PathBuf,
    stamp: String,
    sequence: u32,
    file: Option<File>,
    size: u64,
    limit: u64,
}

impl RunLog {
    /// Create this run's log in `directory` (`logs\` for the core, `UI\` for
    /// the UI) and delete all but the newest four older logs there.
    pub fn open(directory: &Path, stamp: &str) -> io::Result<Self> {
        Self::open_with(directory, stamp, SIZE_LIMIT, true)
    }

    fn open_with(directory: &Path, stamp: &str, limit: u64, console: bool) -> io::Result<Self> {
        if !is_stamp(stamp) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "a log stamp is yyyyMMdd_HHmmss",
            ));
        }
        std::fs::create_dir_all(directory)?;
        prune(directory, MAX_ARCHIVES);
        let mut state = State {
            directory: directory.into(),
            stamp: stamp.into(),
            sequence: 0,
            file: None,
            size: 0,
            limit,
        };
        // Two runs in one second share a file, unless it is already full.
        state.open_current()?;
        while state.size >= state.limit {
            state.sequence += 1;
            state.open_current()?;
        }
        Ok(Self {
            inner: Arc::new(Mutex::new(state)),
            console,
        })
    }

    /// The file being written now.
    pub fn path(&self) -> PathBuf {
        self.inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .path()
    }

    /// Write one line in NLog's layout. Trace is dropped.
    pub fn record(&self, level: Level, logger: &str, message: &str) -> io::Result<()> {
        if level == Level::TRACE {
            return Ok(());
        }
        let line = format!("{}|{level}|{logger}|{message}\r\n", long_date());
        self.write_line(line.as_bytes(), level <= Level::INFO)
    }

    fn write_line(&self, line: &[u8], to_console: bool) -> io::Result<()> {
        if to_console && self.console {
            // A core without a console has no usable stdout; that is not an error.
            let _ = io::stdout().write_all(line);
        }
        self.inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .write(line)
    }

    /// Debug and up to the file. Events from other libraries only from Warn up.
    pub fn dispatch(&self) -> tracing::Dispatch {
        tracing::Dispatch::new(
            tracing_subscriber::fmt()
                .with_ansi(false)
                .with_max_level(Level::DEBUG)
                .event_format(NlogLayout)
                .with_writer(self.clone())
                .finish(),
        )
    }

    /// Call once at process start: route `tracing` here and log panics.
    pub fn install(&self) -> io::Result<()> {
        tracing::dispatcher::set_global_default(self.dispatch()).map_err(io::Error::other)?;
        self.install_panic_hook();
        Ok(())
    }

    /// Log every panic, on any thread or Tokio task. The hook also runs when the
    /// build aborts on panic.
    pub fn install_panic_hook(&self) {
        let log = self.clone();
        let previous = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            let thread = std::thread::current();
            let line = format!(
                "{}|ERROR|panic|Unhandled panic on thread '{}': {info}\r\n{}\r\n",
                long_date(),
                thread.name().unwrap_or("<unnamed>"),
                Backtrace::force_capture(),
            );
            log.write_from_panic(line.as_bytes());
            previous(info);
        }));
    }

    /// Never blocks for good: the panicking thread may hold the lock itself.
    fn write_from_panic(&self, line: &[u8]) {
        for _ in 0..200 {
            match self.inner.try_lock() {
                Ok(mut state) => {
                    let _ = state.write(line);
                    return;
                }
                Err(TryLockError::Poisoned(poisoned)) => {
                    let _ = poisoned.into_inner().write(line);
                    return;
                }
                Err(TryLockError::WouldBlock) => std::thread::sleep(Duration::from_millis(1)),
            }
        }
    }

    pub fn system_record(&self, record: &SystemRecord) -> io::Result<()> {
        self.record(Level::INFO, "Lively.App", &record.to_string())
    }
}

/// The first log entry of a run (`LogUtil.GetHardwareInfo`).
/// `native::system::system_record` collects the values.
#[derive(Clone, Debug, Default)]
pub struct SystemRecord {
    pub version: String,
    pub arch: String,
    pub packaged: bool,
    pub culture: String,
    pub os: String,
    pub cpus: Vec<String>,
    pub gpus: Vec<String>,
}

impl fmt::Display for SystemRecord {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let container = if self.packaged {
            "desktop-bridge"
        } else {
            "desktop-native"
        };
        write!(
            f,
            "\r\nLively v{} {} {container} {}\r\nOS: {}\r\n",
            self.version, self.arch, self.culture, self.os
        )?;
        for cpu in &self.cpus {
            write!(f, "CPU: {cpu}\r\n")?;
        }
        for gpu in &self.gpus {
            write!(f, "GPU: {gpu}\r\n")?;
        }
        Ok(())
    }
}

impl State {
    fn path(&self) -> PathBuf {
        self.directory.join(match self.sequence {
            0 => format!("{}.txt", self.stamp),
            n => format!("{}_{n:02}.txt", self.stamp),
        })
    }

    fn open_current(&mut self) -> io::Result<()> {
        let file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.path())?;
        self.size = file.metadata()?.len();
        self.file = Some(file);
        Ok(())
    }

    fn write(&mut self, bytes: &[u8]) -> io::Result<()> {
        // NLog checks before writing, so a file ends just past the limit.
        if self.size > 0 && self.size + 1 >= self.limit {
            self.file = None;
            prune(&self.directory, MAX_ARCHIVES - 1);
            self.sequence += 1;
        }
        if self.file.is_none() {
            self.open_current()?;
        }
        if let Some(file) = self.file.as_mut() {
            file.write_all(bytes)?;
            self.size += bytes.len() as u64;
        }
        Ok(())
    }
}

fn is_stamp(stamp: &str) -> bool {
    stamp.len() == 15
        && stamp.bytes().enumerate().all(|(i, b)| {
            if i == 8 {
                b == b'_'
            } else {
                b.is_ascii_digit()
            }
        })
}

/// `stamp.txt` or `stamp_NN.txt`.
fn is_log_name(name: &str) -> bool {
    let Some(stem) = name.strip_suffix(".txt") else {
        return false;
    };
    let (Some(stamp), Some(rest)) = (stem.get(..15), stem.get(15..)) else {
        return false;
    };
    is_stamp(stamp)
        && (rest.is_empty()
            || rest
                .strip_prefix('_')
                .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit())))
}

/// Delete the oldest logs until `keep` remain: by creation day, then name.
/// Other files are never touched, and a file in use is skipped.
fn prune(directory: &Path, keep: usize) {
    let Ok(entries) = std::fs::read_dir(directory) else {
        return;
    };
    let mut logs: Vec<_> = entries
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            let metadata = entry.metadata().ok()?;
            if !metadata.is_file() || !is_log_name(&name) {
                return None;
            }
            let created = metadata.created().unwrap_or(UNIX_EPOCH);
            let day = created.duration_since(UNIX_EPOCH).ok()?.as_secs() / 86_400;
            Some((day, name, entry.path()))
        })
        .collect();
    logs.sort();
    for (_, _, path) in logs.iter().take(logs.len().saturating_sub(keep)) {
        let _ = std::fs::remove_file(path);
    }
}

struct NlogLayout;

impl<S, N> FormatEvent<S, N> for NlogLayout
where
    S: Subscriber + for<'a> LookupSpan<'a>,
    N: for<'a> FormatFields<'a> + 'static,
{
    fn format_event(
        &self,
        context: &FmtContext<'_, S, N>,
        mut writer: Writer<'_>,
        event: &Event<'_>,
    ) -> fmt::Result {
        let metadata = event.metadata();
        write!(
            writer,
            "{}|{}|{}|",
            long_date(),
            metadata.level(),
            metadata.target()
        )?;
        context
            .field_format()
            .format_fields(writer.by_ref(), event)?;
        write!(writer, "\r\n")
    }
}

/// One formatted event on its way to the file.
pub struct LineWriter {
    log: Option<RunLog>,
    console: bool,
}

impl Write for LineWriter {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if let Some(log) = &self.log {
            log.write_line(bytes, self.console)?;
        }
        Ok(bytes.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl<'a> MakeWriter<'a> for RunLog {
    type Writer = LineWriter;

    fn make_writer(&'a self) -> Self::Writer {
        LineWriter {
            log: Some(self.clone()),
            console: false,
        }
    }

    fn make_writer_for(&'a self, metadata: &Metadata<'_>) -> Self::Writer {
        let ours = metadata
            .target()
            .get(..6)
            .is_some_and(|start| start.eq_ignore_ascii_case("lively"));
        LineWriter {
            log: (ours || *metadata.level() <= Level::WARN).then(|| self.clone()),
            console: *metadata.level() <= Level::INFO,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const STAMP: &str = "20261216_123456";

    fn names(directory: &Path) -> Vec<String> {
        let mut names: Vec<_> = std::fs::read_dir(directory)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }

    fn quiet(directory: &Path, limit: u64) -> RunLog {
        RunLog::open_with(directory, STAMP, limit, false).unwrap()
    }

    #[test]
    fn file_is_named_after_the_local_start_time() {
        assert!(is_stamp(&local_stamp()));
        let root = tempfile::tempdir().unwrap();
        let log = quiet(root.path(), SIZE_LIMIT);
        assert_eq!(log.path(), root.path().join("20261216_123456.txt"));
        assert!(RunLog::open(root.path(), "../escape").is_err());
    }

    #[test]
    fn lines_use_the_nlog_layout_and_skip_trace() {
        let root = tempfile::tempdir().unwrap();
        let log = quiet(root.path(), SIZE_LIMIT);
        log.record(Level::TRACE, "a", "hidden").unwrap();
        log.record(Level::DEBUG, "Lively.App", "shown").unwrap();
        let text = std::fs::read_to_string(log.path()).unwrap();
        assert!(!text.contains("hidden"));
        let (date, rest) = text.split_once('|').unwrap();
        assert_eq!(date.len(), "2026-12-16 12:34:56.7890".len());
        assert_eq!(rest, "DEBUG|Lively.App|shown\r\n");
    }

    #[test]
    fn rolls_over_by_size_and_keeps_four_files() {
        let root = tempfile::tempdir().unwrap();
        let log = quiet(root.path(), 40);
        for i in 0..8 {
            log.record(Level::INFO, "t", &format!("record {i}"))
                .unwrap();
        }
        assert_eq!(
            names(root.path()),
            [4, 5, 6, 7].map(|n| format!("{STAMP}_{n:02}.txt"))
        );
        assert!(
            std::fs::read_to_string(log.path())
                .unwrap()
                .contains("record 7")
        );
        assert_eq!(log.path(), root.path().join(format!("{STAMP}_07.txt")));
    }

    #[test]
    fn a_new_run_keeps_the_four_newest_older_logs() {
        let root = tempfile::tempdir().unwrap();
        for day in 1..=7 {
            std::fs::write(root.path().join(format!("2026120{day}_000000.txt")), "old").unwrap();
        }
        std::fs::write(root.path().join("notes.txt"), "not a log").unwrap();
        quiet(root.path(), SIZE_LIMIT);
        assert_eq!(
            names(root.path()),
            [
                "20261204_000000.txt",
                "20261205_000000.txt",
                "20261206_000000.txt",
                "20261207_000000.txt",
                "20261216_123456.txt",
                "notes.txt"
            ]
        );
    }

    #[test]
    fn a_full_file_from_the_same_second_is_not_reused() {
        let root = tempfile::tempdir().unwrap();
        quiet(root.path(), 40)
            .record(Level::INFO, "t", "long enough to fill the file")
            .unwrap();
        let second = quiet(root.path(), 40);
        assert_eq!(second.path(), root.path().join(format!("{STAMP}_01.txt")));
    }

    #[test]
    fn tracing_events_reach_the_file_from_debug_up() {
        let root = tempfile::tempdir().unwrap();
        let log = quiet(root.path(), SIZE_LIMIT);
        tracing::dispatcher::with_default(&log.dispatch(), || {
            tracing::debug!(target: "lively_core::host", count = 2, "debug logged");
            tracing::trace!(target: "lively_core::host", "trace absent");
            tracing::debug!(target: "h2::codec", "library noise");
            tracing::warn!(target: "h2::codec", "library warning");
        });
        let text = std::fs::read_to_string(log.path()).unwrap();
        assert!(text.contains("|DEBUG|lively_core::host|debug logged count=2\r\n"));
        assert!(text.contains("|WARN|h2::codec|library warning"));
        assert!(!text.contains("trace absent"));
        assert!(!text.contains("library noise"));
    }

    #[test]
    fn system_record_has_every_field() {
        let record = SystemRecord {
            version: "3.0".into(),
            arch: "x64".into(),
            packaged: false,
            culture: "en-US".into(),
            os: "Windows 11".into(),
            cpus: vec!["Some CPU".into()],
            gpus: vec!["GPU one".into(), "GPU two".into()],
        };
        assert_eq!(
            record.to_string(),
            "\r\nLively v3.0 x64 desktop-native en-US\r\nOS: Windows 11\r\n\
             CPU: Some CPU\r\nGPU: GPU one\r\nGPU: GPU two\r\n"
        );
    }

    #[test]
    fn a_panic_on_another_thread_is_logged() {
        let root = tempfile::tempdir().unwrap();
        let log = quiet(root.path(), SIZE_LIMIT);
        log.install_panic_hook();
        let worker = std::thread::Builder::new()
            .name("worker-under-test".into())
            .spawn(|| panic!("worker-sentinel"))
            .unwrap();
        assert!(worker.join().is_err());
        let text = std::fs::read_to_string(log.path()).unwrap();
        assert!(text.contains("|ERROR|panic|Unhandled panic on thread 'worker-under-test'"));
        assert!(text.contains("worker-sentinel"));
    }
}
