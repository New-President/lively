#![cfg(windows)]
//! Compares the app's own player with mpv on the same generated files. Not a test of its own:
//! `LIVELY_TEST_MPV_EXE=<mpv.exe> cargo test --release --test native_compare -- --ignored --nocapture`.
//! `LIVELY_TEST_ONLY=h264-1080p60,vp9-1080p60` picks some of them, and `LIVELY_TEST_MEDIA` can name
//! more files, separated by `;`. `LIVELY_TEST_KEEP=<folder>` keeps the files that were made and
//! uses them again; `LIVELY_TEST_ROUNDS=0` only makes them. `LIVELY_TEST_OWN_ONLY=1` leaves mpv out.
//! `LIVELY_TEST_BEFORE` names an older player to measure as well.
mod common;
use common::*;
use lively_models::*;
use lively_player_media::mpv;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::HWND;
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Performance::*;
use windows::Win32::UI::WindowsAndMessaging::{SW_SHOWNOACTIVATE, ShowWindow};
use windows::core::{PCWSTR, w};

const SIZE: (i32, i32) = (1920, 1080);
const WARM_UP: Duration = Duration::from_secs(2);
const MEASURE: Duration = Duration::from_secs(5);
const ROUNDS: usize = 3;

#[test]
fn unavailable_encoder_removes_the_partial_fixture() {
    let directory = tempfile::tempdir().unwrap();
    let output = directory.path().join("unsupported.mp4");
    // Seed the partial output so this test also covers hosts that reject the
    // unsupported subtype before the sink writer creates the file itself.
    std::fs::write(&output, b"partial").unwrap();
    assert!(!write_video_as(
        &output,
        windows::core::GUID::from_u128(0),
        (320, 240),
        30,
    ));
    assert!(!output.exists());
}

/// What a player costs in one state.
#[derive(Default, Clone)]
struct Sample {
    cpu_percent: f64,
    /// How often a second one of its threads gets the processor.
    wakes: f64,
    read_kb: f64,
    private_mb: f64,
    /// The part of it that is in memory now.
    resident_mb: f64,
    video_memory_mb: f64,
    /// Busy share of each sort of graphics engine.
    gpu: BTreeMap<String, f64>,
    threads: f64,
    handles: f64,
}

/// One run of a player.
#[derive(Default)]
struct Run {
    start_ms: f64,
    dropped: f64,
    states: Vec<Sample>,
}

const STATES: [&str; 4] = ["playing", "with sound", "paused", "later"];
/// A long pause.
const LATER: Duration = Duration::from_secs(9);

/// Raw values of the counters of one process, summed by the sort of engine in their names.
fn counters(path: PCWSTR, pid: u32) -> BTreeMap<String, i64> {
    let mut found = BTreeMap::new();
    // SAFETY: the query is closed again; the item buffer has the size and alignment asked for.
    unsafe {
        let (mut query, mut counter) = Default::default();
        assert_eq!(PdhOpenQueryW(None, 0, &mut query), 0);
        if PdhAddEnglishCounterW(query, path, 0, &mut counter) == 0
            && PdhCollectQueryData(query) == 0
        {
            let (mut size, mut count) = (0, 0);
            PdhGetRawCounterArrayW(counter, &mut size, &mut count, None);
            let mut buffer = vec![0u64; size as usize / 8 + 1];
            let items = buffer.as_mut_ptr().cast::<PDH_RAW_COUNTER_ITEM_W>();
            if PdhGetRawCounterArrayW(counter, &mut size, &mut count, Some(items)) == 0 {
                for item in std::slice::from_raw_parts(items, count as usize) {
                    let name = item.szName.to_string().unwrap();
                    if name.starts_with(&format!("pid_{pid}_")) {
                        let kind = name.rsplit("engtype_").next().unwrap().to_owned();
                        *found.entry(kind).or_default() += item.RawValue.FirstValue;
                    }
                }
            }
        }
        PdhCloseQuery(query);
    }
    found
}

/// What Windows counts for a process.
struct Usage {
    switches: u64,
    read: u64,
    private: u64,
    resident: u64,
    threads: u32,
    handles: u32,
}

fn usage(pid: u32) -> Usage {
    #[link(name = "ntdll")]
    unsafe extern "system" {
        fn NtQuerySystemInformation(class: i32, out: *mut u8, size: u32, used: *mut u32) -> i32;
    }
    const PROCESSES: i32 = 5;
    let mut data = vec![0u8; 8 << 20];
    // SAFETY: the buffer has the size given.
    let status = unsafe {
        let mut used = 0;
        NtQuerySystemInformation(PROCESSES, data.as_mut_ptr(), data.len() as u32, &mut used)
    };
    assert_eq!(status, 0);
    // The places of SYSTEM_PROCESS_INFORMATION and SYSTEM_THREAD_INFORMATION for 64 bits.
    let short = |at: usize| u32::from_le_bytes(data[at..at + 4].try_into().unwrap());
    let long = |at: usize| u64::from_le_bytes(data[at..at + 8].try_into().unwrap());
    let mut at = 0;
    while long(at + 0x50) != u64::from(pid) {
        assert_ne!(short(at), 0, "process {pid} is gone");
        at += short(at) as usize;
    }
    let threads = short(at + 4);
    Usage {
        switches: (0..threads as usize)
            .map(|i| u64::from(short(at + 0x100 + i * 0x50 + 0x40)))
            .sum(),
        read: long(at + 0xE8),
        private: long(at + 0xC8),
        resident: long(at + 8),
        threads,
        handles: short(at + 0x60),
    }
}

fn measure(pid: u32) -> Sample {
    std::thread::sleep(WARM_UP);
    let engines = w!("\\GPU Engine(*)\\Running Time");
    let gpu = counters(engines, pid);
    let (cpu, before, started) = (cpu_time(pid), usage(pid), Instant::now());
    std::thread::sleep(MEASURE);
    let (cpu_after, after, time) = (cpu_time(pid), usage(pid), started.elapsed().as_secs_f64());
    let gpu_after = counters(engines, pid);
    let memory = counters(w!("\\GPU Process Memory(*)\\Total Committed"), pid);
    let mb = |bytes: u64| bytes as f64 / 1048576.0;
    Sample {
        cpu_percent: (cpu_after - cpu).as_secs_f64() / time * 100.0,
        // A thread that ended meanwhile takes its count with it.
        wakes: after.switches.saturating_sub(before.switches) as f64 / time,
        read_kb: (after.read - before.read) as f64 / 1024.0 / time,
        private_mb: mb(after.private),
        resident_mb: mb(after.resident),
        video_memory_mb: memory.values().sum::<i64>() as f64 / 1048576.0,
        gpu: gpu_after
            .into_iter()
            .map(|(kind, value)| {
                let used = value - gpu.get(&kind).copied().unwrap_or(0);
                (kind, used as f64 / 1e7 / time * 100.0)
            })
            .filter(|(_, share)| *share > 0.05)
            .collect(),
        threads: f64::from(after.threads),
        handles: f64::from(after.handles),
    }
}

/// The states of [`STATES`] one after the other.
fn states(pid: u32, send: impl Fn(IpcMessage)) -> Vec<Sample> {
    let volume = |volume| {
        IpcMessage::LivelyVolumeCmd(LivelyVolumeCmd {
            volume,
            ..Default::default()
        })
    };
    let playing = measure(pid);
    // The files have silent sound or none.
    send(volume(50));
    let sound = measure(pid);
    send(volume(0));
    send(IpcMessage::LivelySuspendCmd(LivelySuspendCmd::default()));
    let paused = measure(pid);
    std::thread::sleep(LATER);
    vec![playing, sound, paused, measure(pid)]
}

fn own(binary: &Path, media: &Path) -> Run {
    let args = [
        "--player",
        "native",
        "--path",
        media.to_str().unwrap(),
        "--volume",
        "0",
        "--stretch",
        "3",
        "--verbose-log",
    ];
    let started = Instant::now();
    let mut process = PlayerProcess::start(binary, &args.map(String::from), None);
    let window = process.window();
    place(window, -9999, 0, SIZE.0, SIZE.1);
    assert!(process.loaded(), "{:?}", process.seen);
    let start_ms = started.elapsed().as_secs_f64() * 1000.0;
    let mut run = Run {
        start_ms,
        ..Default::default()
    };
    let pid = process.pid();
    {
        let process = std::cell::RefCell::new(&mut process);
        run.states = states(pid, |message| process.borrow_mut().send(&message));
    }
    process.send(&IpcMessage::LivelyCloseCmd(LivelyCloseCmd::default()));
    process.exit_code(Duration::from_secs(10));
    process.drain(Duration::from_millis(50));
    for message in &process.seen {
        if let IpcMessage::LivelyMessageConsole(m) = message
            && let Some((_, count)) = m.message.as_deref().unwrap_or("").split_once("dropped: ")
        {
            run.dropped = count.parse().unwrap();
        }
    }
    run
}

fn theirs(binary: &Path, media: &Path) -> Run {
    let started = Instant::now();
    let options = mpv::MpvOptions::new(
        binary,
        media.to_string_lossy(),
        lively_common::file_util::file_type(media),
    );
    let player = mpv::MpvPlayer::start(options, |_| {}).unwrap();
    player.set_scaler(WallpaperScaler::uniformFill).unwrap();
    let window = HWND(player.hwnd() as *mut _);
    place(window, -9999, 0, SIZE.0, SIZE.1);
    // SAFETY: a window of the process started here, far outside every screen.
    unsafe {
        let _ = ShowWindow(window, SW_SHOWNOACTIVATE);
    }
    // The window comes before the first picture, so wait for that.
    while player.property("video-out-params").is_err()
        && started.elapsed() < Duration::from_secs(10)
    {
        std::thread::sleep(Duration::from_millis(5));
    }
    let start_ms = started.elapsed().as_secs_f64() * 1000.0;
    let count = || {
        ["frame-drop-count", "decoder-frame-drop-count"]
            .map(|name| {
                player
                    .property(name)
                    .ok()
                    .and_then(|v| v.as_f64())
                    .unwrap_or(0.0)
            })
            .iter()
            .sum::<f64>()
    };
    // As the core does it.
    let states = states(player.pid(), |message| match message {
        IpcMessage::LivelyVolumeCmd(m) => player.set_volume(m.volume).unwrap(),
        _ => player.pause().unwrap(),
    });
    let dropped = count();
    println!(
        "    mpv decodes with {:?}",
        player.property("hwdec-current").ok()
    );
    player.close(Duration::from_secs(5));
    Run {
        start_ms,
        dropped,
        states,
    }
}

/// The value in the middle, and how far the others lie apart.
fn middle<T>(runs: &[T], digits: usize, value: impl Fn(&T) -> f64) -> String {
    let mut values: Vec<_> = runs.iter().map(value).collect();
    values.sort_by(f64::total_cmp);
    let (least, most) = (values[0], values[values.len() - 1]);
    let middle = values[values.len() / 2];
    if format!("{least:.digits$}") == format!("{most:.digits$}") {
        return format!("{middle:.digits$}");
    }
    format!("{middle:.digits$} ({least:.digits$}-{most:.digits$})")
}

#[test]
#[ignore = "a measurement, which needs an mpv.exe"]
fn compare() {
    let binary =
        PathBuf::from(std::env::var_os("LIVELY_TEST_MPV_EXE").expect("LIVELY_TEST_MPV_EXE"));
    dpi_aware();
    let temporary = tempfile::tempdir().unwrap();
    let folder = std::env::var_os("LIVELY_TEST_KEEP")
        .map_or_else(|| temporary.path().to_owned(), PathBuf::from);
    let rounds = std::env::var("LIVELY_TEST_ROUNDS").map_or(ROUNDS, |n| n.parse().unwrap());
    let mut files = Vec::new();
    for (name, format, size) in [
        ("h264-1080p60", MFVideoFormat_H264, (1920, 1080)),
        ("hevc-1080p60", MFVideoFormat_HEVC, (1920, 1080)),
        ("vp9-1080p60", MFVideoFormat_VP90, (1920, 1080)),
        ("h264-1440p60", MFVideoFormat_H264, (2560, 1440)),
        ("h264-4k60", MFVideoFormat_H264, (3840, 2160)),
        ("hevc-4k60", MFVideoFormat_HEVC, (3840, 2160)),
    ] {
        let only = std::env::var("LIVELY_TEST_ONLY").unwrap_or_default();
        if !only.is_empty() && !only.split(',').any(|part| part == name) {
            continue;
        }
        let path = folder.join(format!("{name}.mp4"));
        if path.is_file() || write_video_as(&path, format, size, 60) {
            files.push(path);
        } else {
            println!("{name}: no encoder on this PC");
        }
    }
    files.extend(
        std::env::var_os("LIVELY_TEST_MEDIA")
            .iter()
            .flat_map(std::env::split_paths),
    );
    if rounds == 0 {
        return;
    }
    println!(
        "| file | player | state | CPU % of one core | wakes/s | read KB/s | private MB | resident MB | video memory MB | threads | handles | GPU % |"
    );
    println!("|---|---|---|---|---|---|---|---|---|---|---|---|");
    let mut starts = String::from("| file | player | start ms | dropped |\n|---|---|---|---|\n");
    for file in files {
        let (mut before, mut ours, mut others) = (Vec::new(), Vec::new(), Vec::new());
        // Turn about, so that whatever else the PC does hits all of them.
        for _ in 0..rounds {
            if let Some(old) = std::env::var_os("LIVELY_TEST_BEFORE") {
                before.push(own(Path::new(&old), &file));
            }
            let player = Path::new(env!("CARGO_BIN_EXE_Lively_Player_Media"));
            ours.push(own(player, &file));
            if std::env::var_os("LIVELY_TEST_OWN_ONLY").is_none() {
                others.push(theirs(&binary, &file));
            }
        }
        let stem = file.file_stem().unwrap().to_string_lossy();
        for (name, runs) in [("before", before), ("own", ours), ("mpv", others)] {
            if runs.is_empty() {
                continue;
            }
            starts += &format!(
                "| {stem} | {name} | {} | {} |\n",
                middle(&runs, 0, |r| r.start_ms),
                middle(&runs, 0, |r| r.dropped)
            );
            for (state, title) in STATES.iter().enumerate() {
                let samples: Vec<_> = runs.iter().map(|run| &run.states[state]).collect();
                let kinds: std::collections::BTreeSet<_> =
                    samples.iter().flat_map(|s| s.gpu.keys()).collect();
                let gpu: Vec<_> = kinds
                    .iter()
                    .map(|kind| {
                        let share = |s: &&Sample| s.gpu.get(*kind).copied().unwrap_or(0.0);
                        format!("{kind} {}", middle(&samples, 1, share))
                    })
                    .collect();
                println!(
                    "| {stem} | {name} | {title} | {} | {} | {} | {} | {} | {} | {} | {} | {} |",
                    middle(&samples, 1, |s| s.cpu_percent),
                    middle(&samples, 0, |s| s.wakes),
                    middle(&samples, 0, |s| s.read_kb),
                    middle(&samples, 0, |s| s.private_mb),
                    middle(&samples, 0, |s| s.resident_mb),
                    middle(&samples, 0, |s| s.video_memory_mb),
                    middle(&samples, 0, |s| s.threads),
                    middle(&samples, 0, |s| s.handles),
                    gpu.join(", ")
                );
            }
        }
    }
    println!("{starts}");
}

/// Brightness of a drawing that is known at every point, from 0 to 1. It has fine curves, but
/// none finer than a picture of the size that is played can hold.
fn drawing(x: f64, y: f64) -> f64 {
    let distance = ((x - 0.5).powi(2) * (16.0f64 / 9.0).powi(2) + (y - 0.5).powi(2)).sqrt();
    let rings = (distance * distance * 420.0).cos();
    let lines = (x * 230.0 + y * 90.0).sin();
    0.5 + 0.22 * rings * (1.0 - distance).max(0.0) + 0.12 * lines
}

/// One without fine parts: mpv cuts a file at whole pixels, so its place can be one of them apart.
fn waves(x: f64, y: f64) -> f64 {
    0.5 + 0.25 * (x * 21.0 + y * 6.0).sin() + 0.15 * (y * 17.0 - x * 4.0).cos()
}

fn write_drawing(path: &Path, size: (u32, u32), drawing: fn(f64, f64) -> f64) {
    let (width, height) = size;
    let mut frame = vec![128u8; (width * height * 3 / 2) as usize];
    for y in 0..height {
        for x in 0..width {
            let value = drawing(
                (f64::from(x) + 0.5) / f64::from(width),
                (f64::from(y) + 0.5) / f64::from(height),
            );
            frame[(y * width + x) as usize] = (16.0 + 219.0 * value).round() as u8;
        }
    }
    // Without compression, whose losses would be larger than what is measured.
    write_avi(path, b"NV12", size, 12, 10, |_| frame.clone());
}

/// The same drawing in the colours only, over a grey of one brightness. Colour lies at the left
/// of the two pixels it belongs to, and between their rows.
fn write_colours(path: &Path, size: (u32, u32)) {
    let (width, height) = size;
    let mut frame = vec![126u8; (width * height) as usize];
    for y in 0..height / 2 {
        for x in 0..width / 2 {
            let value = colour_drawing(
                (f64::from(x) * 2.0 + 0.5) / f64::from(width),
                (f64::from(y) * 2.0 + 1.0) / f64::from(height),
            );
            frame.extend([128, (128.0 + 224.0 * value).round() as u8]);
        }
    }
    write_avi(path, b"NV12", size, 12, 10, |_| frame.clone());
}

/// The red difference, half as fine as the drawing.
fn colour_drawing(x: f64, y: f64) -> f64 {
    (drawing(x / 2.0 + 0.25, y / 2.0 + 0.25) - 0.5) * 0.8
}

/// Distance of a picture to the drawing in decibels; more is better.
fn likeness(picture: &Capture, colours: Option<f64>) -> f64 {
    let (width, height) = (picture.width, picture.height);
    let mut sum = 0.0;
    let mut count = 0.0;
    // The outermost pixels depend on how a player treats the edge.
    for y in 8..height - 8 {
        for x in 8..width - 8 {
            let at = (
                (f64::from(x) + 0.5) / f64::from(width),
                (f64::from(y) + 0.5) / f64::from(height),
            );
            // Red is the brightness and a multiple of its difference.
            let (channel, value) = match colours {
                Some(red) => (0, 110.0 / 219.0 + red * colour_drawing(at.0, at.1)),
                None => (1, drawing(at.0, at.1)),
            };
            sum += (f64::from(picture.pixel(x, y)[channel]) - 255.0 * value).powi(2);
            count += 1.0;
        }
    }
    10.0 * (255.0f64.powi(2) / (sum / count)).log10()
}

/// How well each player keeps a drawing in its own size, enlarged and reduced.
#[test]
#[ignore = "a measurement, which needs an mpv.exe"]
fn quality() {
    let folder = tempfile::tempdir().unwrap();
    println!("| video | window | own dB | mpv dB | own colour dB | mpv colour dB |");
    println!("|---|---|---|---|---|---|");
    for (video, window) in [
        ((1280, 720), (1280, 720)),
        ((1280, 720), (1920, 1080)),
        ((640, 360), (1280, 720)),
        ((1920, 1080), (1280, 720)),
        ((3840, 2160), (1280, 720)),
    ] {
        print!("| {}x{} | {}x{} |", video.0, video.1, window.0, window.1);
        // By the size, players take BT.601 or BT.709.
        let red = if video.0 >= 1280 { 1.5748 } else { 1.402 };
        for colours in [None, Some(red)] {
            let path = folder
                .path()
                .join(format!("{}{}.avi", video.0, colours.is_some()));
            match colours {
                None => write_drawing(&path, video, drawing),
                Some(_) => write_colours(&path, video),
            }
            let players = Pair::start(&path, WallpaperType::video, window);
            let shots = players.windows.map(capture);
            players.close();
            let [own, theirs] = shots.map(|shot| likeness(&shot, colours));
            print!(" {own:.1} | {theirs:.1} |");
        }
        println!();
    }
}

/// Both players with the same file, side by side but far outside every screen.
struct Pair {
    own: PlayerProcess,
    mpv: mpv::MpvPlayer,
    windows: [HWND; 2],
}

impl Pair {
    fn start(path: &Path, kind: WallpaperType, size: (i32, i32)) -> Self {
        dpi_aware();
        let binary =
            PathBuf::from(std::env::var_os("LIVELY_TEST_MPV_EXE").expect("LIVELY_TEST_MPV_EXE"));
        let args = ["--player", "native", "--path", path.to_str().unwrap()];
        let args = args.iter().chain(&["--volume", "0", "--stretch", "3"]);
        let args: Vec<_> = args.map(|arg| (*arg).to_owned()).collect();
        let player = Path::new(env!("CARGO_BIN_EXE_Lively_Player_Media"));
        let mut own = PlayerProcess::start(player, &args, None);
        let first = own.window();
        place(first, -9999, 0, size.0, size.1);
        assert!(own.loaded(), "{:?}", own.seen);
        let options = mpv::MpvOptions::new(binary, path.to_string_lossy(), kind);
        let mpv = mpv::MpvPlayer::start(options, |_| {}).unwrap();
        mpv.set_scaler(WallpaperScaler::uniformFill).unwrap();
        let second = HWND(mpv.hwnd() as *mut _);
        place(second, -9999, 0, size.0, size.1);
        // SAFETY: a window of the process started here, far outside every screen.
        unsafe {
            let _ = ShowWindow(second, SW_SHOWNOACTIVATE);
        }
        // mpv takes the size of the file once it is open.
        std::thread::sleep(Duration::from_millis(1500));
        // SAFETY: as above.
        unsafe {
            let _ = ShowWindow(second, SW_SHOWNOACTIVATE);
        }
        place(second, -9999, 0, size.0, size.1);
        std::thread::sleep(Duration::from_millis(300));
        for window in [first, second] {
            let shot = capture(window);
            assert_eq!((shot.width, shot.height), size);
        }
        Self {
            own,
            mpv,
            windows: [first, second],
        }
    }

    fn slider(&mut self, name: &str, value: f64) {
        let message = if ["keepaspect", "video-unscaled", "deband"].contains(&name) {
            IpcMessage::LivelyCheckbox(LivelyCheckbox {
                name: Some(name.into()),
                value: value != 0.0,
                ..Default::default()
            })
        } else {
            IpcMessage::LivelySlider(LivelySlider {
                name: Some(name.into()),
                value,
                // mpv gets a whole number if the step is one.
                step: if value.fract() == 0.0 { 1.0 } else { 0.01 },
                ..Default::default()
            })
        };
        self.own.send(&message);
        self.mpv.send_message(&message).unwrap();
    }

    fn close(mut self) {
        self.own
            .send(&IpcMessage::LivelyCloseCmd(LivelyCloseCmd::default()));
        self.mpv.close(Duration::from_secs(5));
    }
}

/// How long the picture stands still at most while a short video starts over.
#[test]
#[ignore = "a measurement, which needs an mpv.exe"]
fn loops() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("loop.mp4");
    write_video(&path, 320, 240, 30, 60, Pattern::Ring);
    let players = Pair::start(&path, WallpaperType::video, (640, 360));
    println!("| player | pictures in 9 s of 30 fps | longest still ms, three times |");
    println!("|---|---|---|");
    for (name, window) in ["own", "mpv"].iter().zip(players.windows) {
        let (mut longest, mut pictures) = (Vec::new(), 0);
        for _ in 0..3 {
            let started = Instant::now();
            let (mut last, mut since, mut most) = (None, started, 0);
            while started.elapsed() < Duration::from_secs(3) {
                let level = capture(window).pixel(320, 180)[0];
                if last != Some(level) {
                    if last.is_some() {
                        most = most.max(since.elapsed().as_millis());
                    }
                    pictures += 1;
                    (last, since) = (Some(level), Instant::now());
                }
                std::thread::sleep(Duration::from_millis(2));
            }
            longest.push(most.to_string());
        }
        println!("| {name} | {pictures} | {} |", longest.join(", "));
    }
    players.close();
}

/// The areas of a test picture as luma and the two chroma values.
const AREAS: [[u8; 3]; 8] = [
    [60, 128, 128],
    [180, 128, 128],
    [90, 100, 190],
    [120, 80, 100],
    [70, 190, 110],
    [170, 60, 140],
    [130, 150, 170],
    [100, 170, 90],
];

fn compare_colours(name: &str, path: &Path, kind: WallpaperType) {
    let mut players = Pair::start(path, kind, (640, 360));
    let settings: [&[(&str, f64)]; 11] = [
        &[],
        &[("brightness", 20.0)],
        &[("brightness", -30.0)],
        &[("contrast", 40.0)],
        &[("contrast", -40.0)],
        &[("saturation", 60.0)],
        &[("saturation", -100.0)],
        &[("hue", 30.0)],
        &[("gamma", 40.0)],
        &[("gamma", -40.0)],
        &[
            ("brightness", 10.0),
            ("contrast", 20.0),
            ("saturation", 30.0),
            ("hue", -20.0),
            ("gamma", 15.0),
        ],
    ];
    for setting in settings {
        for (property, value) in setting {
            players.slider(property, *value);
        }
        std::thread::sleep(Duration::from_millis(600));
        let shots = players.windows.map(capture);
        let mut worst = (0, String::new());
        for area in 0..AREAS.len() as i32 {
            let (x, y) = (area % 4 * 160 + 80, area / 4 * 180 + 90);
            let [own, mpv] = [shots[0].pixel(x, y), shots[1].pixel(x, y)];
            let apart = (0..3).map(|i| own[i].abs_diff(mpv[i])).max().unwrap();
            if apart >= worst.0 {
                worst = (apart, format!("area {area}: own {own:?}, mpv {mpv:?}"));
            }
        }
        println!("| {name} | {setting:?} | {} | {} |", worst.0, worst.1);
        for (property, _) in setting {
            players.slider(property, 0.0);
        }
    }
    players.close();
}

/// How near the pictures of both players are with the options of mpv that this player knows.
#[test]
#[ignore = "a measurement, which needs an mpv.exe"]
fn options() {
    let folder = tempfile::tempdir().unwrap();
    println!("| option | alike, dB | largest difference | place | own changed | mpv changed |");
    println!("|---|---|---|---|---|---|");
    let place_options: &[(&str, f64, f64)] = &[
        ("panscan", 1.0, 1.0),
        ("panscan", 1.0, 0.0),
        ("panscan", 1.0, 0.5),
        ("video-zoom", 0.0, 0.5),
        ("video-zoom", 0.0, -0.5),
        ("video-pan-x", 0.0, 0.1),
        ("video-pan-y", 0.0, -0.2),
        ("video-align-x", 0.0, 1.0),
        ("video-scale-x", 1.0, 0.7),
        ("keepaspect", 1.0, 0.0),
        ("video-unscaled", 0.0, 1.0),
        ("video-rotate", 0.0, 90.0),
        ("video-rotate", 0.0, 180.0),
        ("video-rotate", 0.0, 270.0),
    ];
    let detail_options: &[(&str, f64, f64)] = &[
        ("sharpen", 0.0, 0.0),
        ("sharpen", 0.0, 1.0),
        ("sharpen", 0.0, 0.5),
        ("sharpen", 0.0, -0.5),
        ("deband", 0.0, 1.0),
    ];
    compare_options(folder.path(), waves, (800, 600), place_options);
    compare_options(folder.path(), drawing, (640, 360), detail_options);
}

/// Each option with the value that takes it back and the one to compare.
fn compare_options(
    folder: &Path,
    drawing: fn(f64, f64) -> f64,
    window: (i32, i32),
    options: &[(&str, f64, f64)],
) {
    let path = folder.join(format!("{}.avi", window.0));
    write_drawing(&path, (640, 360), drawing);
    let mut players = Pair::start(&path, WallpaperType::video, window);
    // Mean change of a pixel by an option, where the place stays the same.
    let before = players.windows.map(capture);
    let changed = |new: &Capture, old: &Capture| {
        let points = (0..new.height).flat_map(|y| (0..new.width).map(move |x| (x, y)));
        let sum: f64 = points
            .map(|(x, y)| f64::from(new.pixel(x, y)[1].abs_diff(old.pixel(x, y)[1])))
            .sum();
        sum / f64::from(new.width * new.height)
    };
    for &(name, back, value) in options {
        players.slider(name, value);
        std::thread::sleep(Duration::from_millis(300));
        // mpv follows the shape of the file with its window.
        place(players.windows[1], -9999, 0, window.0, window.1);
        std::thread::sleep(Duration::from_millis(300));
        let [own, theirs] = players.windows.map(capture);
        let (mut sum, mut worst) = (0.0, (0, (0, 0)));
        for y in 0..own.height {
            for x in 0..own.width {
                let apart = own.pixel(x, y)[1].abs_diff(theirs.pixel(x, y)[1]);
                sum += f64::from(apart).powi(2);
                worst = worst.max((apart, (x, y)));
            }
        }
        let alike = 255.0f64.powi(2) * f64::from(own.width * own.height) / sum.max(1.0);
        let (apart, place) = worst;
        println!(
            "| {name} {value} | {:.1} | {apart} | {place:?} | {:.2} | {:.2} |",
            10.0 * alike.log10(),
            changed(&own, &before[0]),
            changed(&theirs, &before[1])
        );
        players.slider(name, back);
    }
    players.close();
}

/// Whether the colours are mpv's, with every colour property.
#[test]
#[ignore = "a measurement, which needs an mpv.exe"]
fn colours() {
    let folder = tempfile::tempdir().unwrap();
    println!("| file | properties | largest difference of 255 | where |");
    println!("|---|---|---|---|");
    let area = |x: usize, y: usize, width: usize, height: usize| {
        AREAS[(y * 2 / height).min(1) * 4 + x * 4 / width]
    };
    for (name, (width, height)) in [("video 720p", (1280, 720)), ("video 360p", (640, 360))] {
        let mut frame = vec![0u8; width * height * 3 / 2];
        for y in 0..height {
            for x in 0..width {
                let [luma, blue, red] = area(x, y, width, height);
                frame[y * width + x] = luma;
                let chroma = width * height + y / 2 * width + x / 2 * 2;
                (frame[chroma], frame[chroma + 1]) = (blue, red);
            }
        }
        let path = folder.path().join(format!("{height}.mp4"));
        write_frame_as_video(&path, (width as u32, height as u32), &frame);
        compare_colours(name, &path, WallpaperType::video);
    }
    // A picture in RGB, with the same numbers as colours.
    let (width, height) = (640usize, 360usize);
    let mut bytes = b"BM".to_vec();
    let size = (width * height * 3) as u32;
    for value in [54 + size, 0, 54, 40, width as u32, height as u32] {
        bytes.extend(value.to_le_bytes());
    }
    bytes.extend([1, 0, 24, 0]);
    for value in [0, size, 0, 0, 0, 0] {
        bytes.extend(value.to_le_bytes());
    }
    for y in (0..height).rev() {
        for x in 0..width {
            bytes.extend(area(x, y, width, height));
        }
    }
    let path = folder.path().join("picture.bmp");
    std::fs::write(&path, bytes).unwrap();
    compare_colours("picture", &path, WallpaperType::picture);
}

/// What both players show of the files in `LIVELY_TEST_MEDIA`, in the middle of eight areas.
#[test]
#[ignore = "a measurement, which needs an mpv.exe"]
fn appearance() {
    println!("| file | area | own | mpv |");
    println!("|---|---|---|---|");
    for path in std::env::split_paths(&std::env::var_os("LIVELY_TEST_MEDIA").unwrap()) {
        let players = Pair::start(&path, WallpaperType::video, (640, 360));
        let shots = players.windows.map(capture);
        for area in 0..8 {
            let (x, y) = (area % 4 * 160 + 80, area / 4 * 180 + 90);
            let [own, mpv] = [&shots[0], &shots[1]].map(|shot| shot.pixel(x, y));
            let name = path.file_stem().unwrap().to_string_lossy().into_owned();
            println!("| {name} | {area} | {own:?} | {mpv:?} |");
        }
        players.close();
    }
}

/// The brightness both players give to a grey ramp, in 33 places from the left to the right.
#[test]
#[ignore = "a measurement, which needs an mpv.exe"]
fn ramps() {
    for path in std::env::split_paths(&std::env::var_os("LIVELY_TEST_MEDIA").unwrap()) {
        let players = Pair::start(&path, WallpaperType::video, (1280, 720));
        for (name, window) in ["own", "mpv"].iter().zip(players.windows) {
            let shot = capture(window);
            let levels: Vec<_> = (0..=32)
                .map(|i| shot.pixel((i * 40).min(1278), 300)[1])
                .collect();
            let mut all: Vec<_> = (0..1280).map(|x| shot.pixel(x, 300)[1]).collect();
            all.dedup();
            let file = path.file_stem().unwrap().to_string_lossy();
            println!("{file} {name} ({} steps) {levels:?}", all.len());
        }
        players.close();
    }
}
