//! One actor per native wallpaper on the IPC runtime. Media engines stay in their own processes,
//! each with its own job object, load deadline and bounded crash recovery.
//!
//! Every actor ends with exactly one `{"id","closed":true}` once its process tree is gone. A
//! `fault` field says that closing did not go cleanly; `gave_up` says nobody asked for the end.
use crate::{
    child::{Pipe, Windowless, pipe},
    mpv_download,
    player_host::{Job, core_for_players},
    session_end,
};
use lively_common::platform::orphan;
use lively_models::{IpcMessage, LivelyCloseCmd};
use lively_player_media::launch::SUBTITLES_BY_MPV;
use lively_player_media::mpv::{MpvEvent, MpvOptions, MpvPlayer, PlaybackPosType};
use lively_sysinfo::mixer::ProgramVolume;
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    process::ExitStatus,
    sync::Arc,
    time::Duration,
};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    sync::mpsc,
    time::Instant,
};

pub type Emit = Arc<dyn Fn(Value) + Send + Sync>;

/// How long a player may take to exit after it was asked to.
const CLOSE_TIMEOUT: Duration = Duration::from_secs(5);
const SCREENSHOT_TIMEOUT: Duration = Duration::from_secs(5);
/// Restarts after crashes before a wallpaper is given up. The count starts again after a
/// player has run this long.
const RESTART_LIMIT: u32 = 3;
const STABLE_RUN: Duration = Duration::from_secs(60);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Screenshot {
    /// The player writes the file itself and replies.
    Player,
    /// The core copies the player's window, as upstream does for Media Foundation.
    Window {
        full_content: bool,
    },
    Unsupported,
}

#[derive(Clone, Debug)]
pub struct ProcessLaunch {
    pub executable: PathBuf,
    pub args: Vec<String>,
    /// Speaks the JSON line protocol. Otherwise it is an ordinary program.
    pub protocol: bool,
    /// The player accepts percent seeks through the JSON line protocol.
    pub seek: bool,
    pub native: Option<NativePolicy>,
    /// Applies volume changes through the Windows audio session mixer (program wallpapers only).
    pub mixer_volume: bool,
    /// Wallpaper category used for non-protocol window discovery (Godot `Engine`, Unity `Play!`).
    pub window_kind: lively_models::WallpaperType,
    pub timeout: Duration,
    pub screenshot: Screenshot,
    /// Start without a console window. Program wallpapers are left as they were.
    pub windowless: bool,
}

#[derive(Clone, Debug)]
pub struct NativePolicy {
    /// mpv for this wallpaper, which may have to be fetched first.
    pub(crate) fallback: Option<Box<MpvOptions>>,
    pub(crate) scaler: lively_models::WallpaperScaler,
    /// What only mpv can do for this wallpaper.
    pub(crate) skipped: Vec<String>,
    /// Number of duplicate output windows served by this native process (> 1 means mpv fallback
    /// must hand back to the wallpaper engine so each display gets its own mpv player).
    pub(crate) shared_outputs: usize,
}

#[derive(Clone, Debug)]
pub enum Launch {
    Process(ProcessLaunch),
    Mpv(MpvOptions, lively_models::WallpaperScaler),
}

#[derive(Debug)]
pub enum Command {
    Launch {
        id: String,
        launch: Launch,
    },
    Message {
        id: String,
        message: IpcMessage,
    },
    /// Percent of the duration.
    Seek {
        id: String,
        position: f32,
        relative: bool,
    },
}

enum Input {
    Message(Box<IpcMessage>),
    Seek { position: f32, relative: bool },
}

/// How one player process ended.
enum End {
    /// It was asked to close and is gone.
    Closed,
    /// It was asked to close and is gone, but crashed or had to be killed.
    Faulted(String),
    /// It ended or failed without being asked. A restart may help.
    Crashed(String),
    /// It reported that it cannot show this wallpaper.
    LoadFailed(String),
    /// mpv has been fetched and takes over.
    MpvArrived,
}

fn message(emit: &Emit, id: &str, value: Value) {
    (emit)(json!({"id":id,"msg":value}));
}

fn error(emit: &Emit, id: &str, error: impl std::fmt::Display) {
    message(
        emit,
        id,
        json!({"Type":1,"Category":1,"Message":error.to_string()}),
    );
}

fn screenshot_result(emit: &Emit, id: &str, file_name: &str, failure: Option<&str>) {
    message(
        emit,
        id,
        json!({"Type":3,"FileName":file_name,"Success":failure.is_none(),"Message":failure}),
    );
}

fn file_name(path: &str) -> String {
    Path::new(path)
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

/// Upstream writes these captures as JPEG and adds the extension when it is missing.
fn jpeg_path(path: &str) -> PathBuf {
    let jpeg = Path::new(path)
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("jpg"));
    if jpeg {
        path.into()
    } else {
        format!("{path}.jpg").into()
    }
}

/// A screenshot that cannot be taken still needs its reply.
fn refuse(emit: &Emit, id: &str, input: &Input, reason: &str) {
    if let Input::Message(message) = input
        && let IpcMessage::LivelyScreenshotCmd(command) = message.as_ref()
        && let Some(path) = command.file_path.as_deref()
    {
        screenshot_result(emit, id, &file_name(path), Some(reason));
    }
}

fn is_close(input: &Input) -> bool {
    matches!(input, Input::Message(message) if matches!(**message, IpcMessage::LivelyCloseCmd(_)))
}

/// Whether a close is already waiting. The player then ended while being closed.
fn close_requested(inbox: &mut mpsc::UnboundedReceiver<Input>, emit: &Emit, id: &str) -> bool {
    let mut requested = false;
    while let Ok(input) = inbox.try_recv() {
        requested |= is_close(&input);
        refuse(emit, id, &input, "player exited");
    }
    requested
}

fn startup_failure(native: bool, status: Option<i32>) -> Option<&'static str> {
    match (native, status) {
        (_, Some(lively_player_media::launch::EXIT_INVALID_ARGUMENTS)) => {
            Some("WallpaperPluginFail: Error initializing. Unknown options are passed.")
        }
        (true, Some(lively_player_media::launch::EXIT_FAILURE)) => {
            Some("WallpaperPluginFail: Error initializing the native media player.")
        }
        (true, Some(2 | 3) | None) => {
            Some("WallpaperFile: The native media player could not play this file.")
        }
        _ => None,
    }
}

fn exit_text(status: ExitStatus) -> String {
    match status.code() {
        Some(code) if code < 0 => format!("exit code 0x{:08X}", code as u32),
        Some(code) => format!("exit code {code}"),
        None => "no exit code".into(),
    }
}

pub struct Manager {
    commands: mpsc::UnboundedReceiver<Command>,
    emit: Emit,
    session: session_end::Watch,
}

impl Manager {
    pub fn new(commands: mpsc::UnboundedReceiver<Command>, emit: Emit) -> Self {
        Self {
            commands,
            emit,
            session: session_end::Watch::default(),
        }
    }

    /// Close the players when this session ends.
    #[must_use]
    pub fn with_session(mut self, session: session_end::Watch) -> Self {
        self.session = session;
        self
    }

    /// Run inside a `LocalSet`.
    pub async fn run(mut self) -> anyhow::Result<()> {
        let mut actors = tokio::task::JoinSet::new();
        let mut senders = BTreeMap::<String, (u64, mpsc::UnboundedSender<Input>)>::new();
        let mut generation: u64 = 0;
        loop {
            tokio::select! {
                command = self.commands.recv() => match command {
                    Some(Command::Launch { id, launch }) => {
                        generation = generation.wrapping_add(1);
                        let gen_id = generation;
                        let (sender, receiver) = mpsc::unbounded_channel();
                        senders.insert(id.clone(), (gen_id, sender));
                        let emit = self.emit.clone();
                        let session = self.session.clone();
                        actors.spawn_local(async move {
                            match run(&id, launch, receiver, &emit, &session).await {
                                ActorExit::Closed(Some(fault)) => {
                                    (emit)(json!({"id":id,"closed":true,"fault":fault}));
                                }
                                ActorExit::Closed(None) => {
                                    (emit)(json!({"id":id,"closed":true}));
                                }
                                ActorExit::HandedOff => {}
                            }
                            (id, gen_id)
                        });
                    }
                    Some(Command::Message { id, message }) => {
                        self.deliver(&senders, id, Input::Message(Box::new(message)));
                    }
                    Some(Command::Seek { id, position, relative }) => {
                        self.deliver(&senders, id, Input::Seek { position, relative });
                    }
                    None => break,
                },
                done = actors.join_next(), if !actors.is_empty() => {
                    if let Some(Ok((id, gen_id))) = done
                        && senders.get(&id).is_some_and(|(current, _)| *current == gen_id)
                    {
                        senders.remove(&id);
                    }
                }
                () = self.session.ended() => break,
            }
        }
        // The core is stopping: every actor closes its player and waits for it.
        for (_, sender) in senders.values() {
            let _ = sender.send(Input::Message(Box::new(IpcMessage::LivelyCloseCmd(
                LivelyCloseCmd::default(),
            ))));
        }
        senders.clear();
        while actors.join_next().await.is_some() {}
        Ok(())
    }

    fn deliver(
        &self,
        senders: &BTreeMap<String, (u64, mpsc::UnboundedSender<Input>)>,
        id: String,
        input: Input,
    ) {
        let closing = is_close(&input);
        let undelivered = match senders.get(&id) {
            Some((_, sender)) => sender.send(input).err().map(|error| error.0),
            None => Some(input),
        };
        if let Some(input) = undelivered {
            refuse(&self.emit, &id, &input, "wallpaper is not running");
            if closing {
                (self.emit)(json!({"id":id,"closed":true,"unknown":true}));
            }
        }
    }
}

enum ActorExit {
    Closed(Option<String>),
    HandedOff,
}

/// Returns why a requested close did not go cleanly, or `HandedOff` when a shared multi-output
/// native actor handed fallback back to the engine to spawn independent mpv players.
async fn run(
    id: &str,
    mut launch: Launch,
    mut inbox: mpsc::UnboundedReceiver<Input>,
    emit: &Emit,
    session: &session_end::Watch,
) -> ActorExit {
    let mut arrival = None;
    if let Launch::Process(options) = &launch
        && let Some(native) = &options.native
        && !native.skipped.is_empty()
    {
        tracing::info!(
            wallpaper = id,
            "Only mpv can apply {}.",
            native.skipped.join(", ")
        );
        arrival = native
            .fallback
            .as_ref()
            .map(|mpv| mpv_download::fetch(mpv.executable.clone(), mpv_download::PATIENT));
    }
    let mut restarts = 0;
    loop {
        // Nothing else can show this one.
        if let Launch::Mpv(options, _) = &launch
            && !options.executable.is_file()
        {
            let fetched = mpv_download::fetch(options.executable.clone(), &[]);
            tokio::pin!(fetched);
            loop {
                tokio::select! {
                    result = &mut fetched => match result {
                        Ok(()) => break,
                        Err(failure) => {
                            error(emit, id, format!("PluginNotFound: mpv: {failure:#}"));
                            (emit)(json!({"id":id,"gave_up":true}));
                            return ActorExit::Closed(None);
                        }
                    },
                    input = inbox.recv() => match input {
                        None => return ActorExit::Closed(None),
                        Some(input) if is_close(&input) => return ActorExit::Closed(None),
                        Some(input) => refuse(emit, id, &input, "player is starting"),
                    },
                }
            }
        }
        let started = Instant::now();
        let end = match &launch {
            Launch::Process(options) => {
                process(id, options, &mut inbox, emit, session, &mut arrival).await
            }
            Launch::Mpv(options, scaler) => mpv(id, options, *scaler, &mut inbox, emit).await,
        };
        // Errors from the helpers come after their process and job guards have been dropped.
        let end = end.unwrap_or_else(|error| {
            if close_requested(&mut inbox, emit, id) {
                End::Faulted(error.to_string())
            } else {
                End::Crashed(error.to_string())
            }
        });
        if let End::LoadFailed(reason) = &end
            && let Launch::Process(options) = &mut launch
            && let Some(native) = &options.native
            && let Some(fallback) = &native.fallback
        {
            // Until mpv is here, a video with subtitles is shown without them.
            if !fallback.executable.is_file()
                && let Some(at) = options.args.iter().position(|arg| arg == SUBTITLES_BY_MPV)
            {
                options.args.remove(at);
                arrival = Some(mpv_download::fetch(
                    fallback.executable.clone(),
                    mpv_download::PATIENT,
                ));
                continue;
            }
            tracing::info!(
                wallpaper = id,
                "Starting mpv after the native player could not load the wallpaper. {reason}"
            );
            if native.shared_outputs > 1 {
                (emit)(json!({"id":id,"fallback_mpv":true,"reason":reason}));
                return ActorExit::HandedOff;
            }
            launch = Launch::Mpv(*fallback.clone(), native.scaler);
            arrival = None;
            continue;
        }
        if matches!(end, End::MpvArrived)
            && let Launch::Process(options) = &launch
            && let Some(native) = &options.native
            && let Some(mpv) = &native.fallback
        {
            if close_requested(&mut inbox, emit, id) {
                return ActorExit::Closed(None);
            }
            if native.shared_outputs > 1 {
                (emit)(json!({"id":id,"fallback_mpv":true,"reason":"mpv arrived"}));
                return ActorExit::HandedOff;
            }
            // Volume and pause are applied again when mpv has loaded.
            (emit)(json!({"id":id,"instance_exit":true}));
            launch = Launch::Mpv(*mpv.clone(), native.scaler);
            continue;
        }
        let reason = match end {
            End::Closed | End::MpvArrived => return ActorExit::Closed(None),
            End::Faulted(fault) => {
                error(emit, id, &fault);
                return ActorExit::Closed(Some(fault));
            }
            End::LoadFailed(reason) => {
                error(emit, id, reason);
                (emit)(json!({"id":id,"gave_up":true}));
                return ActorExit::Closed(None);
            }
            End::Crashed(reason) => reason,
        };
        (emit)(json!({"id":id,"instance_exit":true}));
        let mut wait = Duration::ZERO;
        // Windows also ends the players when the session ends: that is not a crash.
        if !session.ending() {
            error(emit, id, reason);
            if started.elapsed() >= STABLE_RUN {
                restarts = 0;
            }
            if restarts == RESTART_LIMIT {
                error(
                    emit,
                    id,
                    "PlayerRestartLimit: native player repeatedly exited",
                );
                (emit)(json!({"id":id,"gave_up":true}));
                return ActorExit::Closed(None);
            }
            wait = Duration::from_secs(1 << restarts);
            restarts += 1;
        }
        let restart = async {
            tokio::time::sleep(wait).await;
            session.running().await;
        };
        tokio::pin!(restart);
        loop {
            tokio::select! {
                () = &mut restart => break,
                input = inbox.recv() => match input {
                    None => return ActorExit::Closed(None),
                    Some(input) if is_close(&input) => return ActorExit::Closed(None),
                    // Volume and pause are applied again when the new player has loaded.
                    Some(input) => refuse(emit, id, &input, "player is restarting"),
                },
            }
        }
    }
}

/// Ends the watchdog registration however the player ends.
struct Registration {
    id: String,
    pid: u32,
    emit: Emit,
}

impl Registration {
    /// `cleans_up`: the player follows the core itself, so nothing else has to.
    fn new(id: &str, pid: u32, cleans_up: bool, emit: &Emit) -> Self {
        (emit)(json!({"id":id,"player_started":pid,"cleans_up":cleans_up}));
        Self {
            id: id.into(),
            pid,
            emit: emit.clone(),
        }
    }
}

impl Drop for Registration {
    fn drop(&mut self) {
        (self.emit)(json!({"id":self.id,"player_exited":self.pid}));
    }
}

fn dispatch_non_protocol(
    id: &str,
    options: &ProcessLaunch,
    command: &IpcMessage,
    emit: &Emit,
    apply_volume: impl FnOnce(f32),
) -> bool {
    if let IpcMessage::LivelyScreenshotCmd(screenshot) = command
        && options.screenshot == Screenshot::Unsupported
    {
        if let Some(path) = screenshot.file_path.as_deref() {
            screenshot_result(
                emit,
                id,
                &file_name(path),
                Some("this player cannot take screenshots"),
            );
        }
        return true;
    }
    if !options.protocol {
        if options.mixer_volume
            && let IpcMessage::LivelyVolumeCmd(volume) = command
        {
            apply_volume(volume.volume as f32);
        }
        return true;
    }
    false
}

async fn write_line(input: &mut Pipe, command: &IpcMessage) -> anyhow::Result<()> {
    let mut bytes = serde_json::to_vec(command)?;
    bytes.push(b'\n');
    input.write_all(&bytes).await?;
    input.flush().await?;
    Ok(())
}

fn process_command(options: &ProcessLaunch) -> tokio::process::Command {
    let mut command = tokio::process::Command::new(&options.executable);
    command
        .current_dir(options.executable.parent().unwrap_or(Path::new(".")))
        .args(&options.args)
        .stdin(std::process::Stdio::piped())
        .stdout(if options.protocol {
            std::process::Stdio::piped()
        } else {
            std::process::Stdio::null()
        })
        .kill_on_drop(true);
    if options.windowless {
        command.windowless();
    }
    if options.protocol {
        command.env(orphan::VARIABLE, core_for_players());
    }
    command
}

async fn process(
    id: &str,
    options: &ProcessLaunch,
    inbox: &mut mpsc::UnboundedReceiver<Input>,
    emit: &Emit,
    session: &session_end::Watch,
    arrival: &mut Option<mpv_download::Arrival>,
) -> anyhow::Result<End> {
    anyhow::ensure!(
        options.executable.is_file(),
        "PluginNotFound: {}",
        options.executable.display()
    );
    let job = Job::new()?;
    let mut child = process_command(options).spawn()?;
    job.assign(&child)?;
    if options.protocol {
        job.share(&child)?;
    }
    let pid = child
        .id()
        .ok_or_else(|| anyhow::anyhow!("player PID missing"))?;
    let _registration = Registration::new(id, pid, options.protocol, emit);
    let mut input = Some(pipe(child.stdin.take().map(|end| end.into_owned_handle()))?);
    let mut output = match child.stdout.take() {
        Some(end) => Some(BufReader::new(pipe(Some(end.into_owned_handle()))?).lines()),
        None => None,
    };
    let deadline = Instant::now() + options.timeout;
    let mut ready = false;
    let mut probe = Instant::now();
    let mut window = None;
    let mut dismissed_dialog = None;
    let mut captures = BTreeMap::<String, Instant>::new();
    let mut lines_open = output.is_some();
    let (opened, mut sessions) = mpsc::unbounded_channel();
    let mut mixer = ProgramVolume::new(pid, move || {
        let _ = opened.send(());
    });
    let end = loop {
        let wake = if ready {
            captures.values().copied().min()
        } else if options.protocol {
            Some(deadline)
        } else {
            Some(probe.min(deadline))
        };
        tokio::select! {
            command = inbox.recv() => {
                let command = match command {
                    Some(Input::Message(command)) => Some(*command),
                    Some(Input::Seek { position, relative }) if options.seek => {
                        let mut reload = lively_models::LivelyReloadCmd::default();
                        reload.extra.insert("Position".into(), json!(position));
                        reload.extra.insert("Relative".into(), json!(relative));
                        Some(IpcMessage::LivelyReloadCmd(reload))
                    }
                    Some(Input::Seek { .. }) => continue,
                    None => None,
                };
                let command = match command {
                    None | Some(IpcMessage::LivelyCloseCmd(_)) => {
                        let close = close_process(&mut child, input.take(), &mut output, options);
                        break tokio::select! {
                            result = close => result?,
                            () = async {
                                session.ended().await;
                                tokio::time::sleep(session_end::CLOSE_GRACE).await;
                            } => End::Closed,
                        };
                    }
                    Some(command) => command,
                };
                if dispatch_non_protocol(id, options, &command, emit, |volume| {
                    // Without an output there is nothing to set yet.
                    let _ = mixer.set(volume);
                }) {
                    continue;
                }
                if let IpcMessage::LivelyScreenshotCmd(screenshot) = &command {
                    let Some(path) = screenshot.file_path.clone() else {
                        continue;
                    };
                    let name = file_name(&path);
                    match options.screenshot {
                        Screenshot::Player => {
                            captures.insert(name, Instant::now() + SCREENSHOT_TIMEOUT);
                        }
                        Screenshot::Window { full_content } => {
                            let target = jpeg_path(&path);
                            let failure = match window {
                                Some(window) => blocking(move || {
                                    crate::capture::save_window(window, &target, full_content)
                                })
                                .await
                                .err()
                                .map(|error| error.to_string()),
                                None => Some("player window is not ready".into()),
                            };
                            screenshot_result(emit, id, &name, failure.as_deref());
                            continue;
                        }
                        Screenshot::Unsupported => unreachable!("handled by dispatch_non_protocol"),
                    }
                }
                if let Some(input) = input.as_mut() {
                    // A write fails when the player is gone; the exit branch reports that.
                    if let Err(failure) = write_line(input, &command).await {
                        error(emit, id, format!("player input: {failure}"));
                    }
                }
            }
            Some(()) = sessions.recv() => {
                let _ = mixer.apply();
            }
            result = async {
                match arrival.as_mut() {
                    Some(arrival) => arrival.await,
                    None => std::future::pending().await,
                }
            } => {
                *arrival = None;
                match result {
                    Ok(()) => break End::MpvArrived,
                    // The next start of the wallpaper tries again.
                    Err(failure) => tracing::warn!(wallpaper = id, "mpv: {failure:#}"),
                }
            }
            line = async {
                match output.as_mut() {
                    Some(lines) => lines.next_line().await,
                    None => std::future::pending().await,
                }
            }, if lines_open => {
                let Some(line) = line? else {
                    lines_open = false;
                    continue;
                };
                let event: Value = match serde_json::from_str(&line) {
                    Ok(event) => event,
                    Err(failure) => {
                        error(emit, id, format!("invalid player JSON: {failure}"));
                        continue;
                    }
                };
                match event["Type"].as_i64() {
                    Some(0) => window = event["Hwnd"].as_i64(),
                    Some(1) if !ready && options.native.is_some() && event["Category"] == 1 => {
                        tracing::warn!(wallpaper = id, "Native media startup: {}", event["Message"]);
                        continue;
                    }
                    Some(2) if event["Success"].as_bool() == Some(false) => {
                        let reason = startup_failure(options.native.is_some(), None)
                            .unwrap_or("PlayerLoadFailed: native player could not load wallpaper");
                        break End::LoadFailed(reason.into());
                    }
                    Some(2) => ready = true,
                    Some(3) => {
                        if let Some(name) = event["FileName"].as_str() {
                            captures.remove(name);
                        }
                    }
                    _ => {}
                }
                message(emit, id, event);
            }
            status = child.wait() => {
                let status = status?;
                // Drain any final JSON console/error lines (such as a panic hook message)
                // buffered on stdout before the process exited.
                if lines_open && let Some(lines) = output.as_mut() {
                    let _ = tokio::time::timeout(Duration::from_millis(200), async {
                        while let Ok(Some(line)) = lines.next_line().await {
                            match serde_json::from_str::<Value>(&line) {
                                Ok(event) => message(emit, id, event),
                                Err(failure) => {
                                    error(emit, id, format!("invalid player JSON: {failure}"));
                                }
                            }
                        }
                    })
                    .await;
                }
                break if !close_requested(inbox, emit, id) {
                    if !ready
                        && let Some(reason) = startup_failure(options.native.is_some(), status.code())
                    {
                        End::LoadFailed(reason.into())
                    } else {
                        End::Crashed(format!("native player exited: {}", exit_text(status)))
                    }
                } else if status.success() || !options.protocol {
                    End::Closed
                } else {
                    End::Faulted(format!(
                        "player crashed while closing: {}",
                        exit_text(status)
                    ))
                };
            }
            () = async {
                match wake {
                    Some(wake) => tokio::time::sleep_until(wake).await,
                    None => std::future::pending().await,
                }
            } => {
                if !ready {
                    if Instant::now() >= deadline {
                        break End::LoadFailed(
                            "PlayerLoadTimeout: native player did not create/load a window".into(),
                        );
                    }
                    if !options.protocol {
                        if let Some(found) =
                            lively_common::platform::system::probe_process_or_game_window(
                                pid,
                                options.window_kind,
                                &mut dismissed_dialog,
                            )?
                        {
                            message(emit, id, json!({"Type":0,"Hwnd":found.0 as i64}));
                            message(emit, id, json!({"Type":2,"Success":true}));
                            ready = true;
                        }
                        probe = Instant::now() + Duration::from_millis(25);
                    }
                }
                let now = Instant::now();
                let expired: Vec<_> = captures
                    .iter()
                    .filter(|(_, due)| **due <= now)
                    .map(|(name, _)| name.clone())
                    .collect();
                for name in expired {
                    captures.remove(&name);
                    screenshot_result(emit, id, &name, Some("native screenshot timed out"));
                }
            }
        }
    };
    drop(input);
    // Closing the job ends the whole tree, so the wait below cannot block on a live process.
    drop(job);
    let _ = child.wait().await;
    for name in captures.keys() {
        screenshot_result(emit, id, name, Some("player exited"));
    }
    Ok(end)
}

/// Ask a protocol player to quit and watch how it does. Other programs are ended, as
/// upstream does: they may answer a close request with a dialog.
async fn close_process(
    child: &mut tokio::process::Child,
    input: Option<Pipe>,
    output: &mut Option<tokio::io::Lines<BufReader<Pipe>>>,
    options: &ProcessLaunch,
) -> anyhow::Result<End> {
    if !options.protocol {
        child.start_kill()?;
        child.wait().await?;
        return Ok(End::Closed);
    }
    if let Some(mut input) = input {
        // Failure means it has already gone; its exit status tells how.
        let _ = write_line(
            &mut input,
            &IpcMessage::LivelyCloseCmd(LivelyCloseCmd::default()),
        )
        .await;
    }
    let drained = async {
        if let Some(lines) = output.as_mut() {
            while let Ok(Some(_)) = lines.next_line().await {}
        }
        std::future::pending::<()>().await
    };
    let status = tokio::select! {
        status = child.wait() => Some(status?),
        () = drained => None,
        () = tokio::time::sleep(CLOSE_TIMEOUT) => None,
    };
    Ok(match status {
        Some(status) if status.success() => End::Closed,
        Some(status) => End::Faulted(format!(
            "player crashed while closing: {}",
            exit_text(status)
        )),
        None => End::Faulted(
            "player did not exit within five seconds of the close command and was terminated"
                .into(),
        ),
    })
}

async fn blocking<T: Send + 'static>(
    operation: impl FnOnce() -> anyhow::Result<T> + Send + 'static,
) -> anyhow::Result<T> {
    let (sender, receiver) = tokio::sync::oneshot::channel();
    std::thread::Builder::new()
        .name("lively-media-operation".into())
        .spawn(move || {
            let _ = sender.send(operation());
        })?;
    receiver
        .await
        .map_err(|_| anyhow::anyhow!("media operation stopped"))?
}

async fn close_mpv(player: &Arc<MpvPlayer>) -> anyhow::Result<End> {
    let closing = player.clone();
    let code = blocking(move || Ok(closing.close(CLOSE_TIMEOUT))).await?;
    Ok(match code {
        Some(0) => End::Closed,
        Some(code) => End::Faulted(format!("mpv crashed while closing: exit code {code}")),
        None => End::Faulted("mpv did not exit after it was terminated".into()),
    })
}

/// Cancel a start: there is no pipe yet to ask politely.
async fn cancel_mpv(player: &Arc<MpvPlayer>) -> anyhow::Result<End> {
    player.terminate();
    let stopping = player.clone();
    let code = blocking(move || Ok(stopping.wait_exit(CLOSE_TIMEOUT))).await?;
    Ok(match code {
        Some(_) => End::Closed,
        None => End::Faulted("mpv did not exit after it was terminated".into()),
    })
}

async fn mpv_command(player: &Arc<MpvPlayer>, input: Input, emit: &Emit, id: &str) {
    let result = match input {
        Input::Message(command) => match *command {
            IpcMessage::LivelyScreenshotCmd(command) => {
                let Some(path) = command.file_path else {
                    return;
                };
                let capture = player.clone();
                let target = PathBuf::from(&path);
                let result = blocking(move || Ok(capture.screenshot(&target)?)).await;
                screenshot_result(
                    emit,
                    id,
                    &file_name(&path),
                    result.err().map(|e| e.to_string()).as_deref(),
                );
                return;
            }
            IpcMessage::LivelySuspendCmd(_) => player.pause(),
            IpcMessage::LivelyResumeCmd(command) => {
                let (player, behind) = (player.clone(), lively_player_media::ipc::behind(&command));
                return match blocking(move || Ok(player.resume(behind)?)).await {
                    Ok(()) => {}
                    Err(failure) => error(emit, id, format!("mpv command failed: {failure}")),
                };
            }
            IpcMessage::LivelyVolumeCmd(volume) => player.set_volume(volume.volume),
            IpcMessage::LivelyReloadCmd(_) => player.seek(0.0, PlaybackPosType::AbsolutePercent),
            other => player.send_message(&other),
        },
        Input::Seek { position, relative } => player.seek(
            position,
            if relative {
                PlaybackPosType::RelativePercent
            } else {
                PlaybackPosType::AbsolutePercent
            },
        ),
    };
    // One rejected command does not end the wallpaper; the exit watcher reports a dead player.
    if let Err(failure) = result {
        error(emit, id, format!("mpv command failed: {failure}"));
    }
}

async fn mpv(
    id: &str,
    options: &MpvOptions,
    scaler: lively_models::WallpaperScaler,
    inbox: &mut mpsc::UnboundedReceiver<Input>,
    emit: &Emit,
) -> anyhow::Result<End> {
    let (events, mut exited) = mpsc::unbounded_channel();
    let output = emit.clone();
    let instance = id.to_owned();
    let player = Arc::new(MpvPlayer::spawn(
        options.clone(),
        move |event| match event {
            MpvEvent::Exited(code) => {
                let _ = events.send(code);
            }
            MpvEvent::Output(line) => message(
                &output,
                &instance,
                json!({"Type":1,"Category":0,"Message":line}),
            ),
        },
    )?);
    let job = Job::new()?;
    job.assign_pinned_pid(player.pid())?;
    let _registration = Registration::new(id, player.pid(), false, emit);
    let waiting = player.clone();
    let ready = blocking(move || Ok(waiting.wait_ready()?));
    tokio::pin!(ready);
    let mut queued = Vec::new();
    loop {
        tokio::select! {
            result = &mut ready => {
                if let Err(failure) = result {
                    return Ok(if close_requested(inbox, emit, id) {
                        End::Closed
                    } else {
                        End::Crashed(failure.to_string())
                    });
                }
                break;
            }
            input = inbox.recv() => match input {
                None => return cancel_mpv(&player).await,
                Some(input) if is_close(&input) => {
                    for queued in &queued {
                        refuse(emit, id, queued, "wallpaper was closed");
                    }
                    return cancel_mpv(&player).await;
                }
                Some(input) => queued.push(input),
            },
        }
    }
    player.set_scaler(scaler)?;
    message(emit, id, json!({"Type":0,"Hwnd":player.hwnd()}));
    message(emit, id, json!({"Type":2,"Success":true}));
    for input in queued {
        mpv_command(&player, input, emit, id).await;
    }
    let end = loop {
        tokio::select! {
            input = inbox.recv() => match input {
                None => break close_mpv(&player).await?,
                Some(input) if is_close(&input) => break close_mpv(&player).await?,
                Some(input) => mpv_command(&player, input, emit, id).await,
            },
            code = exited.recv() => {
                let code = code.flatten();
                break if !close_requested(inbox, emit, id) {
                    End::Crashed(format!("mpv exited: {code:?}"))
                } else if code == Some(0) {
                    End::Closed
                } else {
                    End::Faulted(format!("mpv crashed while closing: {code:?}"))
                };
            }
        }
    };
    drop(job);
    Ok(end)
}

#[cfg(test)]
mod tests {
    use super::*;
    use lively_models::*;
    use std::sync::Mutex;

    fn launch(mixer_volume: bool) -> ProcessLaunch {
        ProcessLaunch {
            executable: PathBuf::from("vlc.exe"),
            args: vec![],
            protocol: false,
            seek: false,
            native: None,
            mixer_volume,
            window_kind: WallpaperType::video,
            timeout: Duration::from_secs(20),
            screenshot: Screenshot::Unsupported,
            windowless: true,
        }
    }

    #[test]
    fn native_startup_distinguishes_plugin_and_file_errors() {
        for (status, category) in [
            (Some(1), 2),
            (Some(87), 2),
            (Some(2), 9),
            (Some(3), 9),
            (None, 9),
        ] {
            let message = startup_failure(true, status).unwrap();
            assert_eq!(crate::plugins::error_category(message), category);
        }
        assert_eq!(startup_failure(false, Some(1)), None);
    }

    #[test]
    // A player that owns no console is started without one; a program wallpaper is not changed.
    fn players_start_without_a_console_window_but_programs_do_not() {
        for (windowless, applied) in [(true, 1), (false, 0)] {
            let options = ProcessLaunch {
                windowless,
                ..launch(false)
            };
            let before = crate::child::tests::applied();
            let _ = process_command(&options);
            assert_eq!(crate::child::tests::applied() - before, applied);
        }
    }

    #[test]
    // VLC-03: pause, resume, volume, mute, properties and screenshot do nothing or report
    // unsupported without emitting a user-facing error.
    fn external_vlc_controls_are_no_ops_or_unsupported_without_error() {
        let events = Arc::new(Mutex::new(Vec::new()));
        let sink = events.clone();
        let emit: Emit = Arc::new(move |value| sink.lock().unwrap().push(value));
        let vlc = launch(false);
        let mut mixer_calls = Vec::new();
        let commands = [
            IpcMessage::LivelySuspendCmd(LivelySuspendCmd::default()),
            IpcMessage::LivelyResumeCmd(LivelyResumeCmd::default()),
            IpcMessage::LivelyVolumeCmd(LivelyVolumeCmd {
                volume: 42,
                ..Default::default()
            }),
            IpcMessage::LivelyCheckbox(LivelyCheckbox {
                name: Some("mute".into()),
                value: true,
                ..Default::default()
            }),
            IpcMessage::LivelySlider(LivelySlider {
                name: Some("speed".into()),
                value: 1.5,
                step: 0.1,
                ..Default::default()
            }),
            IpcMessage::LivelyDropdownScaler(LivelyDropdownScaler {
                name: Some("scaler".into()),
                value: 2,
                ..Default::default()
            }),
        ];
        for command in &commands {
            assert!(dispatch_non_protocol("vlc-1", &vlc, command, &emit, |v| {
                mixer_calls.push(v);
            }));
        }
        assert!(mixer_calls.is_empty());
        assert!(events.lock().unwrap().is_empty());

        let screenshot = IpcMessage::LivelyScreenshotCmd(LivelyScreenshotCmd {
            file_path: Some(r"C:\tmp\frame.jpg".into()),
            ..Default::default()
        });
        assert!(dispatch_non_protocol(
            "vlc-1",
            &vlc,
            &screenshot,
            &emit,
            |v| mixer_calls.push(v)
        ));
        let emitted = events.lock().unwrap();
        assert_eq!(emitted.len(), 1);
        assert_eq!(emitted[0]["id"], "vlc-1");
        assert_eq!(emitted[0]["msg"]["Type"], 3);
        assert_eq!(emitted[0]["msg"]["FileName"], "frame.jpg");
        assert_eq!(emitted[0]["msg"]["Success"], false);
        assert!(
            emitted[0]["msg"]["Message"]
                .as_str()
                .unwrap()
                .contains("cannot take screenshots")
        );

        // Contrast with an application wallpaper, which uses the system mixer.
        let app = launch(true);
        assert!(dispatch_non_protocol(
            "app-1",
            &app,
            &commands[2],
            &emit,
            |v| mixer_calls.push(v)
        ));
        assert_eq!(mixer_calls, [42.0]);
    }
}
