//! One asynchronous stdin/stdout actor for the shared web player. Run on the IPC runtime.
use crate::{
    child::{Pipe, Windowless, pipe},
    session_end,
};
use lively_common::platform::orphan;
use serde_json::{Value, json};
use std::sync::atomic::{AtomicBool, Ordering};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::PathBuf,
    time::Duration,
};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader, Lines},
    process::Child,
    sync::mpsc,
    time::Instant,
};
use windows::Win32::{Foundation::*, System::JobObjects::*};

/// Whether the wallpapers of this core are on the desktop, which its players repaint if the core
/// dies.
pub static ON_DESKTOP: AtomicBool = AtomicBool::new(false);
pub(crate) fn core_for_players() -> String {
    orphan::value(ON_DESKTOP.load(Ordering::Relaxed))
}

pub(crate) struct Job(HANDLE);
impl Job {
    pub(crate) fn new() -> anyhow::Result<Self> {
        // SAFETY: the returned job is owned by this guard and the information buffer has the required layout.
        unsafe {
            let job = Self(CreateJobObjectW(None, None)?);
            let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            SetInformationJobObject(
                job.0,
                JobObjectExtendedLimitInformation,
                &info as *const _ as *const _,
                std::mem::size_of_val(&info) as u32,
            )?;
            Ok(job)
        }
    }
    pub(crate) fn assign(&self, child: &Child) -> anyhow::Result<()> {
        // SAFETY: both handles remain owned and live for the synchronous assignment.
        unsafe {
            AssignProcessToJobObject(
                self.0,
                HANDLE(
                    child
                        .raw_handle()
                        .ok_or_else(|| anyhow::anyhow!("player process handle missing"))?
                        as *mut _,
                ),
            )?;
        }
        Ok(())
    }
    /// Let one of our own players live on for a moment if the core dies, so that it can repaint
    /// the desktop; see `lively_common::platform::orphan`. Without this the job ends it at once.
    /// What the player leaves behind still ends with it.
    pub(crate) fn share(&self, child: &Child) -> anyhow::Result<()> {
        use windows::Win32::System::Threading::GetCurrentProcess;
        let player = child
            .raw_handle()
            .ok_or_else(|| anyhow::anyhow!("player process handle missing"))?;
        let mut shared = HANDLE::default();
        // SAFETY: both handles are live. The copy belongs to the player and closes when it ends.
        unsafe {
            DuplicateHandle(
                GetCurrentProcess(),
                self.0,
                HANDLE(player as *mut _),
                &mut shared,
                4, // JOB_OBJECT_QUERY: any access keeps the job
                false,
                DUPLICATE_HANDLE_OPTIONS(0),
            )?;
        }
        Ok(())
    }
    pub(crate) fn assign_std(&self, child: &std::process::Child) -> anyhow::Result<()> {
        use std::os::windows::io::AsRawHandle;
        // SAFETY: the child and owned job both remain live for this synchronous call.
        unsafe {
            AssignProcessToJobObject(self.0, HANDLE(child.as_raw_handle()))?;
        }
        Ok(())
    }
    pub(crate) fn assign_pinned_pid(&self, pid: u32) -> anyhow::Result<()> {
        use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
        use windows::Win32::System::Threading::*;
        // SAFETY: caller holds the media controller's process handle, pinning this newly spawned PID.
        unsafe {
            let process = OwnedHandle::from_raw_handle(
                OpenProcess(PROCESS_SET_QUOTA | PROCESS_TERMINATE, false, pid)?.0,
            );
            AssignProcessToJobObject(self.0, HANDLE(process.as_raw_handle()))?;
        }
        Ok(())
    }
    /// Terminate every process still in this job and wait until the OS finishes tearing them
    /// down (up to `timeout`). Prevents a restarted WebView2 host from racing with dying
    /// `msedgewebview2.exe` children that still hold the exclusive user-data profile lock.
    pub(crate) async fn terminate_and_wait(&self, timeout: Duration) {
        use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
        use windows::Win32::System::Threading::*;

        let mut pids = Vec::new();
        // SAFETY: self.0 is a live owned job handle; buffer is properly aligned for
        // JOBOBJECT_BASIC_PROCESS_ID_LIST and sized in bytes.
        unsafe {
            let mut words = vec![0usize; 64];
            loop {
                let bytes = (words.len() * std::mem::size_of::<usize>()) as u32;
                let ok = QueryInformationJobObject(
                    Some(self.0),
                    JobObjectBasicProcessIdList,
                    words.as_mut_ptr().cast(),
                    bytes,
                    None,
                );
                let header = &*(words.as_ptr().cast::<JOBOBJECT_BASIC_PROCESS_ID_LIST>());
                let count = header.NumberOfProcessIdsInList as usize;
                let assigned = header.NumberOfAssignedProcesses as usize;
                if ok.is_err() && assigned > count && words.len() < 4096 {
                    words.resize(assigned + 8, 0);
                    continue;
                }
                if count > 0 {
                    let list = std::slice::from_raw_parts(header.ProcessIdList.as_ptr(), count);
                    pids.extend(list.iter().filter_map(|&pid| u32::try_from(pid).ok()));
                }
                break;
            }
        }
        let handles: Vec<OwnedHandle> = pids
            .into_iter()
            .filter_map(|pid| {
                // SAFETY: pin the listed process before terminating the job. Confirm
                // membership in case it exited and its PID was reused after the query.
                unsafe {
                    let handle = OwnedHandle::from_raw_handle(
                        OpenProcess(
                            PROCESS_SYNCHRONIZE | PROCESS_QUERY_LIMITED_INFORMATION,
                            false,
                            pid,
                        )
                        .ok()?
                        .0,
                    );
                    let mut member = windows::core::BOOL::default();
                    IsProcessInJob(HANDLE(handle.as_raw_handle()), Some(self.0), &mut member)
                        .ok()?;
                    member.as_bool().then_some(handle)
                }
            })
            .collect();
        // SAFETY: the job is still live and all pinned handles remain valid through exit.
        unsafe {
            let _ = TerminateJobObject(self.0, 1);
        }
        if handles.is_empty() {
            return;
        }
        let deadline = Instant::now() + timeout;
        let _ = tokio::task::spawn_blocking(move || {
            // Win32 WaitForMultipleObjects accepts at most MAXIMUM_WAIT_OBJECTS (64) handles.
            for chunk in handles.chunks(64) {
                let remaining = deadline.saturating_duration_since(Instant::now());
                if remaining.is_zero() {
                    break;
                }
                let raw: Vec<HANDLE> = chunk.iter().map(|h| HANDLE(h.as_raw_handle())).collect();
                let ms = u32::try_from(remaining.as_millis()).unwrap_or(u32::MAX);
                // SAFETY: all handles in `raw` are owned by `handles` for the full wait duration.
                unsafe {
                    let _ = WaitForMultipleObjects(&raw, true, ms);
                }
            }
        })
        .await;
    }
}
impl Drop for Job {
    fn drop(&mut self) {
        // SAFETY: this guard owns the job. A player may hold it too, so closing is not enough.
        unsafe {
            let _ = TerminateJobObject(self.0, 1);
            let _ = CloseHandle(self.0);
        }
    }
}

/// How long the player may take to confirm that an instance is gone.
const CLOSE_TIMEOUT: Duration = Duration::from_secs(5);
/// How long an idle host may take to exit after its input closed.
const EXIT_TIMEOUT: Duration = Duration::from_secs(3);
/// How long a screenshot may take (PLAY-08: upstream waits five seconds for the answer).
const SCREENSHOT_TIMEOUT: Duration = Duration::from_secs(5);
/// Restarts after crashes before the wallpapers are given up.
const RESTART_LIMIT: u32 = 3;
const STABLE_RUN: Duration = Duration::from_secs(60);
/// The web player's exit code when WebView2 is not installed.
const RUNTIME_MISSING: i32 = 2;

type Output = Lines<BufReader<Pipe>>;

struct Process {
    child: Child,
    job: Job,
    input: Option<Pipe>,
    output: Output,
    started: Instant,
}

pub struct WebHost {
    executable: PathBuf,
    /// The file the player writes its browser log to (`--browser-log`), if any.
    browser_log: Option<PathBuf>,
    commands: mpsc::UnboundedReceiver<Value>,
    emit: Box<dyn Fn(Value)>,
    desired: BTreeMap<String, Value>,
    deadlines: BTreeMap<String, Instant>,
    screenshots: BTreeMap<(String, String), Instant>,
    /// Closes the player has not confirmed yet, each with its deadline.
    closing: BTreeMap<String, Instant>,
    /// Closes that failed or timed out. These instances may still exist in the host.
    unconfirmed: BTreeSet<String>,
    process: Option<Process>,
    retry: Option<Instant>,
    restarts: u32,
    timeout: Duration,
    session: session_end::Watch,
}

impl WebHost {
    pub fn new(
        executable: PathBuf,
        commands: mpsc::UnboundedReceiver<Value>,
        timeout: Duration,
        emit: impl Fn(Value) + 'static,
    ) -> Self {
        Self {
            executable,
            browser_log: None,
            commands,
            emit: Box::new(emit),
            desired: BTreeMap::new(),
            deadlines: BTreeMap::new(),
            screenshots: BTreeMap::new(),
            closing: BTreeMap::new(),
            unconfirmed: BTreeSet::new(),
            process: None,
            retry: None,
            restarts: 0,
            timeout,
            session: session_end::Watch::default(),
        }
    }

    /// Close the player when this session ends.
    #[must_use]
    pub fn with_session(mut self, session: session_end::Watch) -> Self {
        self.session = session;
        self
    }

    /// Have the player keep its browser log in `path`, emptied at each start (WEB-32).
    #[must_use]
    pub fn with_browser_log(mut self, path: PathBuf) -> Self {
        self.browser_log = Some(path);
        self
    }

    fn error(&self, id: &str, error: impl std::fmt::Display) {
        // `failed` is the host's own verdict; the same message from a page or browser is not.
        (self.emit)(
            json!({"id":id,"failed":true,"msg":{"Type":1,"Category":1,"Message":error.to_string()}}),
        );
    }

    fn screenshot_failed(&self, id: &str, name: &str, reason: &str) {
        (self.emit)(
            json!({"id":id,"msg":{"Type":3,"FileName":name,"Success":false,"Message":reason}}),
        );
    }

    fn closed(&self, id: &str, fault: Option<&str>) {
        match fault {
            Some(fault) => (self.emit)(json!({"id":id,"closed":true,"fault":fault})),
            None => (self.emit)(json!({"id":id,"closed":true})),
        }
    }

    /// The player is a console-subsystem program with a window of its own, never a console.
    fn player_command(&self) -> tokio::process::Command {
        let mut command = tokio::process::Command::new(&self.executable);
        command.arg("--multi");
        if let Some(path) = &self.browser_log {
            command.arg("--browser-log").arg(path);
        }
        command
            .windowless()
            .env(orphan::VARIABLE, core_for_players());
        command
    }

    fn start(&self) -> anyhow::Result<Process> {
        anyhow::ensure!(
            self.executable.is_file(),
            "PluginNotFound: {}",
            self.executable.display()
        );
        let job = Job::new()?;
        let mut child = self
            .player_command()
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .kill_on_drop(true)
            .spawn()?;
        if let Err(error) = job.assign(&child).and_then(|()| job.share(&child)) {
            let _ = child.start_kill();
            return Err(error);
        }
        let input = pipe(child.stdin.take().map(|end| end.into_owned_handle()))?;
        let output = pipe(child.stdout.take().map(|end| end.into_owned_handle()))?;
        if let Some(pid) = child.id() {
            (self.emit)(json!({"player_started":pid,"cleans_up":true}));
        }
        Ok(Process {
            child,
            job,
            input: Some(input),
            output: BufReader::new(output).lines(),
            started: Instant::now(),
        })
    }

    /// Write one envelope. A broken pipe means the player is gone; its output ending reports it.
    async fn write(&mut self, envelope: &Value) -> anyhow::Result<()> {
        let mut bytes = serde_json::to_vec(envelope)?;
        bytes.push(b'\n');
        if let Some(process) = self.process.as_mut()
            && let Some(input) = process.input.as_mut()
            && input.write_all(&bytes).await.is_err()
        {
            let _ = process.child.start_kill();
        }
        Ok(())
    }

    /// End a host that holds nothing wanted: close its input, then the job.
    async fn stop(&mut self) {
        let timeout = if self.session.ending() {
            session_end::CLOSE_GRACE
        } else {
            EXIT_TIMEOUT
        };
        let Some(mut process) = self.process.take() else {
            return;
        };
        let pid = process.child.id();
        drop(process.input.take());
        let drained = async {
            while let Ok(Some(_)) = process.output.next_line().await {}
            let _ = process.child.wait().await;
        };
        let _ = tokio::time::timeout(timeout, drained).await;
        process.job.terminate_and_wait(timeout).await;
        drop(process.job);
        let _ = process.child.wait().await;
        if let Some(pid) = pid {
            (self.emit)(json!({"player_exited":pid}));
        }
    }

    /// The host runs only while a wallpaper is set or a close is awaiting its answer.
    async fn stop_if_idle(&mut self) -> anyhow::Result<()> {
        // Drain queued commands before checking idleness so a switch (`close` + `create`)
        // never tears down and cold-restarts the shared WebView2 host.
        while let Ok(command) = self.commands.try_recv() {
            self.command(command).await?;
        }
        if !self.desired.is_empty() || !self.closing.is_empty() {
            return Ok(());
        }
        self.retry = None;
        self.restarts = 0;
        self.stop().await;
        // With the process gone, so is everything it failed to close.
        for id in std::mem::take(&mut self.unconfirmed) {
            self.closed(&id, None);
        }
        Ok(())
    }

    async fn command(&mut self, command: Value) -> anyhow::Result<()> {
        let Some(id) = command.get("id").and_then(Value::as_str).map(str::to_owned) else {
            return Ok(());
        };
        let kind = command.pointer("/msg/Type").and_then(Value::as_i64);
        let screenshot = command
            .pointer("/msg/FilePath")
            .and_then(Value::as_str)
            .filter(|_| kind == Some(6))
            .and_then(|path| std::path::Path::new(path).file_name())
            .map(|name| name.to_string_lossy().into_owned());
        if command.get("create").is_some() {
            self.desired.insert(id.clone(), command.clone());
            self.deadlines
                .insert(id.clone(), Instant::now() + self.timeout);
            if self.process.is_none() && self.retry.is_none() {
                match self.start() {
                    Ok(process) => self.process = Some(process),
                    Err(error) => {
                        self.error(&id, error);
                        self.desired.remove(&id);
                        self.deadlines.remove(&id);
                        (self.emit)(json!({"id":id,"gave_up":true}));
                        return Ok(());
                    }
                }
            }
        }
        if kind == Some(5) {
            self.desired.remove(&id);
            let loading = self.deadlines.remove(&id);
            if self.process.is_none() {
                // Waiting for a restart: there is no instance to destroy.
                self.unconfirmed.remove(&id);
                self.closed(&id, None);
                return Ok(());
            }
            self.closing
                .insert(id.clone(), close_deadline(loading, Instant::now()));
        }
        // A wallpaper that was given up has no instance to tell.
        let running = self.process.is_some() && self.desired.contains_key(&id);
        if let Some(name) = screenshot {
            if !running {
                self.screenshot_failed(&id, &name, "player is not running");
                return Ok(());
            }
            self.screenshots
                .insert((id, name), Instant::now() + SCREENSHOT_TIMEOUT);
        }
        if running || kind == Some(5) {
            self.write(&command).await?;
        }
        Ok(())
    }

    fn reply(&mut self, event: Value) {
        let id = event["id"].as_str().map(str::to_owned);
        if let Some(id) = id {
            if event["closed"].as_bool() == Some(true) {
                self.closing.remove(&id);
                self.unconfirmed.remove(&id);
            }
            match event.pointer("/msg/Type").and_then(Value::as_i64) {
                // An error about an instance being closed is its failed teardown.
                Some(1)
                    if event.pointer("/msg/Category").and_then(Value::as_i64) == Some(1)
                        && self.closing.remove(&id).is_some() =>
                {
                    self.unconfirmed.insert(id);
                }
                Some(2) => {
                    self.deadlines.remove(&id);
                }
                Some(3) => {
                    if let Some(name) = event.pointer("/msg/FileName").and_then(Value::as_str) {
                        self.screenshots.remove(&(id, name.to_owned()));
                    }
                }
                _ => {}
            }
        }
        (self.emit)(event);
    }

    async fn exited(&mut self, reason: String) {
        let Some(mut process) = self.process.take() else {
            return;
        };
        let pid = process.child.id();
        let status = tokio::time::timeout(EXIT_TIMEOUT, process.child.wait()).await;
        process.job.terminate_and_wait(EXIT_TIMEOUT).await;
        drop(process.job);
        let _ = process.child.wait().await;
        if let Some(pid) = pid {
            (self.emit)(json!({"player_exited":pid}));
        }
        // `WebWebView2.Proc_Exited`: exit code 2 (file not found) is the player saying that the
        // WebView2 runtime is missing, which no restart can fix.
        let runtime_missing =
            matches!(&status, Ok(Ok(status)) if status.code() == Some(RUNTIME_MISSING));
        let reason = match status {
            Ok(Ok(status)) => format!("web player exited: {status}"),
            _ => format!("web player exited: {reason}"),
        };
        // Everything in the host is gone. A close that was waiting did not go cleanly.
        for id in std::mem::take(&mut self.closing).into_keys() {
            self.closed(&id, Some("web player exited while closing"));
        }
        for id in std::mem::take(&mut self.unconfirmed) {
            self.closed(&id, None);
        }
        (self.emit)(json!({"host_exit":true}));
        for ((id, name), _) in std::mem::take(&mut self.screenshots) {
            self.screenshot_failed(&id, &name, "player exited");
        }
        if self.session.ending() {
            // Windows ends the player with the session: not a crash. `run` starts it again if
            // the session goes on.
            self.retry = (!self.desired.is_empty()).then(Instant::now);
            return;
        }
        self.error("", &reason);
        if runtime_missing {
            self.restarts = 0;
            self.give_up("WebView2NotFound: WebView2 not found");
            return;
        }
        if self.desired.is_empty() {
            self.restarts = 0;
            return;
        }
        if process.started.elapsed() >= STABLE_RUN {
            self.restarts = 0;
        }
        if self.restarts < RESTART_LIMIT {
            self.retry = Some(Instant::now() + Duration::from_secs(1 << self.restarts));
            self.restarts += 1;
        } else {
            self.give_up("web player restart limit reached");
        }
    }

    fn give_up(&mut self, reason: &str) {
        for id in std::mem::take(&mut self.desired).into_keys() {
            self.error(&id, reason);
            (self.emit)(json!({"id":id,"gave_up":true}));
        }
        self.deadlines.clear();
    }

    async fn restart(&mut self) -> anyhow::Result<()> {
        self.retry = None;
        match self.start() {
            Ok(process) => {
                self.process = Some(process);
                let creates: Vec<_> = self.desired.values().cloned().collect();
                for create in creates {
                    if let Some(id) = create["id"].as_str() {
                        self.deadlines
                            .insert(id.to_owned(), Instant::now() + self.timeout);
                    }
                    self.write(&create).await?;
                }
            }
            Err(error) => self.give_up(&error.to_string()),
        }
        Ok(())
    }

    async fn expire(&mut self) -> anyhow::Result<()> {
        let now = Instant::now();
        let late: Vec<_> = self
            .closing
            .iter()
            .filter(|(_, due)| **due <= now)
            .map(|(id, _)| id.clone())
            .collect();
        for id in late {
            self.closing.remove(&id);
            (self.emit)(
                json!({"id":id,"close_failed":"player did not acknowledge teardown in time"}),
            );
            self.unconfirmed.insert(id);
        }
        let captures: Vec<_> = self
            .screenshots
            .iter()
            .filter(|(_, due)| **due <= now)
            .map(|(key, _)| key.clone())
            .collect();
        for key in captures {
            self.screenshots.remove(&key);
            self.screenshot_failed(&key.0, &key.1, "screenshot timed out");
        }
        let expired: Vec<_> = self
            .deadlines
            .iter()
            .filter(|(_, due)| **due <= now)
            .map(|(id, _)| id.clone())
            .collect();
        for id in expired {
            self.deadlines.remove(&id);
            self.desired.remove(&id);
            self.error(&id, "wallpaper load timed out");
            self.write(&json!({"id":id,"msg":{"Type":5}})).await?;
            (self.emit)(json!({"id":id,"gave_up":true}));
        }
        Ok(())
    }

    pub async fn run(mut self) -> anyhow::Result<()> {
        loop {
            let deadline = self
                .deadlines
                .values()
                .chain(self.screenshots.values())
                .chain(self.closing.values())
                .copied()
                .min();
            let retry = self.retry;
            let process = self.process.as_mut();
            tokio::select! {
                biased;
                () = self.session.ended() => break,
                command = self.commands.recv() => {
                    let Some(command) = command else {
                        break;
                    };
                    self.command(command).await?;
                    while let Ok(command) = self.commands.try_recv() {
                        self.command(command).await?;
                    }
                }
                line = async {
                    match process {
                        Some(process) => process.output.next_line().await,
                        None => std::future::pending().await,
                    }
                } => match line {
                    Ok(Some(line)) => match serde_json::from_str::<Value>(&line) {
                        Ok(event) => self.reply(event),
                        Err(error) => self.error("", format!("malformed player reply: {error}")),
                    },
                    Ok(None) => self.exited("output closed".into()).await,
                    Err(error) => self.exited(error.to_string()).await,
                },
                () = async {
                    match retry {
                        Some(due) => {
                            tokio::time::sleep_until(due).await;
                            self.session.running().await;
                        }
                        None => std::future::pending().await,
                    }
                } => self.restart().await?,
                () = async {
                    match deadline {
                        Some(due) => tokio::time::sleep_until(due).await,
                        None => std::future::pending().await,
                    }
                } => self.expire().await?,
            }
            self.stop_if_idle().await?;
        }
        // The core is stopping. Give pending closes their answer, then end the host.
        let latest = Instant::now() + CLOSE_TIMEOUT;
        while !self.session.ending() && !self.closing.is_empty() {
            let due = self.closing.values().copied().fold(latest, Instant::min);
            let Some(process) = self.process.as_mut() else {
                break;
            };
            match tokio::time::timeout_at(due, process.output.next_line()).await {
                Ok(Ok(Some(line))) => {
                    if let Ok(event) = serde_json::from_str::<Value>(&line) {
                        self.reply(event);
                    }
                }
                _ => break,
            }
        }
        self.stop().await;
        Ok(())
    }
}

/// When a close that is asked for `now` counts as failed. A wallpaper that still loads
/// (until `loading`) can only answer once WebView2 has finished starting it.
fn close_deadline(loading: Option<Instant>, now: Instant) -> Instant {
    let due = now + CLOSE_TIMEOUT;
    loading.map_or(due, |loading| due.max(loading))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    // Setting another wallpaper right after a slow start showed an error message.
    fn a_wallpaper_that_still_loads_has_its_loading_time_to_close() {
        let now = Instant::now();
        let after = |seconds| now + Duration::from_secs(seconds);
        assert_eq!(close_deadline(None, now), after(5));
        assert_eq!(close_deadline(Some(after(17)), now), after(17));
        assert_eq!(close_deadline(Some(after(1)), now), after(5));
    }

    #[test]
    // The shared web player is started without a console window.
    fn the_web_player_starts_without_a_console_window() {
        let (_sender, commands) = mpsc::unbounded_channel();
        let host = WebHost::new(
            PathBuf::from("player.exe"),
            commands,
            Duration::from_secs(1),
            |_| {},
        );
        let before = crate::child::tests::applied();
        let command = host.player_command();
        assert_eq!(crate::child::tests::applied() - before, 1);
        assert_eq!(command.as_std().get_args().next().unwrap(), "--multi");
    }

    #[test]
    // Queued create commands are drained before stop_if_idle checks emptiness, so switching
    // wallpapers does not tear down the shared host between close and create.
    fn stop_if_idle_drains_queued_create_before_stopping() {
        let (sender, commands) = mpsc::unbounded_channel();
        let events = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let seen = events.clone();
        let mut host = WebHost::new(
            PathBuf::from("nonexistent-player-for-unit-test.exe"),
            commands,
            Duration::from_secs(5),
            move |event| seen.lock().unwrap().push(event),
        );
        // Simulate a host whose previous wallpaper just closed while the replacement create is
        // already sitting in the command channel (with retry set so start() is deferred).
        host.retry = Some(Instant::now() + Duration::from_secs(60));
        sender
            .send(json!({"id": "2", "create": {"wallpaper_url": "index.html"}}))
            .unwrap();
        lively_ipc::runtime()
            .unwrap()
            .block_on(host.stop_if_idle())
            .unwrap();
        assert!(
            host.desired.contains_key("2"),
            "queued create was not drained before idle check"
        );
        assert!(
            host.retry.is_some(),
            "stop_if_idle cleared host state despite queued create"
        );
    }
}
