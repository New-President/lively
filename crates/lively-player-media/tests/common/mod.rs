//! Test support: media generated with Media Foundation and WIC, a driver for
//! the player process and window inspection. Used by the tests.
#![allow(dead_code)]

use lively_models::{IpcMessage, LivelyResumeCmd, LivelySuspendCmd};
use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::Storage::Xps::{PRINT_WINDOW_FLAGS, PrintWindow};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::HSTRING;

/// Luma of the ring around the picture in [`write_video`].
pub const RING: u8 = 235;

/// Luma of the centre of frame `index`.
pub fn level(index: u32) -> u8 {
    40 + (index % 30) as u8 * 6
}

/// Play again where a copy is that went on meanwhile.
pub fn follow(behind: Duration) -> IpcMessage {
    let mut command = LivelyResumeCmd::default();
    let behind = behind.as_millis() as u64;
    command.extra.insert("Behind".into(), behind.into());
    IpcMessage::LivelyResumeCmd(command)
}

/// Pause the second of two copies for these times in milliseconds, and tell how many frames of a
/// [`Pattern::Ring`] they are apart at most: when they started, and after each pause.
pub fn one_follows(second: &mut PlayerProcess, windows: [HWND; 2], pauses: &[u64]) -> Vec<f64> {
    let apart = || {
        // The levels start over every 30 frames.
        let step = f64::from(level(1) - level(0)) * 255.0 / 219.0;
        let mut worst: f64 = 0.0;
        for _ in 0..40 {
            let levels = windows.map(|window| f64::from(capture(window).pixel(320, 180)[0]));
            let frames = (levels[0] - levels[1]).abs() / step;
            worst = worst.max(frames.min(30.0 - frames));
            std::thread::sleep(Duration::from_millis(37));
        }
        worst
    };
    std::thread::sleep(Duration::from_millis(500));
    let mut seen = vec![apart()];
    for pause in pauses {
        let since = Instant::now();
        second.send(&IpcMessage::LivelySuspendCmd(LivelySuspendCmd::default()));
        std::thread::sleep(Duration::from_millis(*pause));
        second.send(&follow(since.elapsed()));
        std::thread::sleep(Duration::from_millis(700));
        seen.push(apart());
    }
    println!("frames apart: {seen:.1?}");
    seen
}

/// What the generated frames look like.
#[derive(Clone, Copy)]
pub enum Pattern<'a> {
    /// A white ring a tenth of the picture wide around a flat grey that is
    /// different in each of 30 frames.
    Ring,
    /// Moving texture, so the decoder has real work.
    Busy,
    /// One flat reddish colour, for colour filters.
    Colour,
    /// This NV12 picture in every frame.
    Fixed(&'a [u8]),
}

fn pair(high: u32, low: u32) -> u64 {
    (u64::from(high) << 32) | u64::from(low)
}

/// Write an H.264 MP4 with the Windows encoder.
pub fn write_video(
    path: &Path,
    width: u32,
    height: u32,
    fps: u32,
    frames: u32,
    pattern: Pattern<'_>,
) {
    let format = MFVideoFormat_H264;
    write_mp4(path, format, width, height, fps, frames, pattern, false);
}

/// Two seconds of one given NV12 picture, with little loss.
pub fn write_frame_as_video(path: &Path, size: (u32, u32), frame: &[u8]) {
    let pattern = Pattern::Fixed(frame);
    write_mp4(
        path,
        MFVideoFormat_H264,
        size.0,
        size.1,
        30,
        60,
        pattern,
        false,
    );
}

/// The same with another of Windows' encoders. Returns false if this PC has none.
pub fn write_video_as(
    path: &Path,
    format: windows::core::GUID,
    size: (u32, u32),
    fps: u32,
) -> bool {
    let write = || {
        write_mp4(
            path,
            format,
            size.0,
            size.1,
            fps,
            fps * 4,
            Pattern::Busy,
            false,
        )
    };
    let written = std::panic::catch_unwind(write).is_ok();
    // The writer can create the file before it finds out the encoder is missing.
    if !written
        && let Err(error) = std::fs::remove_file(path)
        && error.kind() != std::io::ErrorKind::NotFound
    {
        panic!("could not remove incomplete video fixture: {error}");
    }
    written
}

/// Mark an H.264 MP4 of the Windows encoder as BT.2020 with the PQ curve.
pub fn mark_as_hdr(path: &Path) {
    let mut file = std::fs::read(path).unwrap();
    let size =
        |file: &[u8], at: usize| u32::from_be_bytes(file[at..at + 4].try_into().unwrap()) as usize;
    // Each box, and where in it the next one is searched.
    let (mut from, mut to) = (0, file.len());
    let mut parents = Vec::new();
    for (name, header) in [
        (b"moov", 8),
        (b"trak", 8),
        (b"mdia", 8),
        (b"minf", 8),
        (b"stbl", 8),
        (b"stsd", 16),
        (b"avc1", 86),
    ] {
        while &file[from + 4..from + 8] != name {
            from += size(&file, from);
            assert!(from < to, "no {name:?}");
        }
        parents.push(from);
        to = from + size(&file, from);
        from += header;
    }
    let media = file.windows(4).position(|name| name == b"mdat").unwrap();
    assert!(media < parents[0], "the box would move the frames");
    let colours = b"\0\0\0\x13colrnclx\0\x09\0\x10\0\x09\0";
    for parent in parents {
        let grown = (size(&file, parent) + colours.len()) as u32;
        file[parent..parent + 4].copy_from_slice(&grown.to_be_bytes());
    }
    file.splice(to..to, *colours);
    std::fs::write(path, file).unwrap();
}

/// Write video with a stereo track generated from zero-valued PCM samples.
pub fn write_video_with_silent_audio(path: &Path) {
    let format = MFVideoFormat_H264;
    write_mp4(path, format, 320, 240, 30, 150, Pattern::Ring, true);
}

#[allow(clippy::too_many_arguments)]
fn write_mp4(
    path: &Path,
    format: windows::core::GUID,
    width: u32,
    height: u32,
    fps: u32,
    frames: u32,
    pattern: Pattern<'_>,
    silent_audio: bool,
) {
    struct Initialized;
    impl Drop for Initialized {
        fn drop(&mut self) {
            // SAFETY: Balances the successful initializations on this thread.
            unsafe {
                let _ = MFShutdown();
                windows::Win32::System::Com::CoUninitialize();
            }
        }
    }
    // SAFETY: Plain Media Foundation sink writer use; every buffer is filled
    // within its locked length and unlocked before it is handed over.
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).ok().unwrap();
        MFStartup((MF_SDK_VERSION << 16) | MF_API_VERSION, MFSTARTUP_FULL).unwrap();
        let _initialized = Initialized;
        let mut attributes = None;
        MFCreateAttributes(&mut attributes, 1).unwrap();
        let attributes = attributes.unwrap();
        // Windows has its own encoder for H.264 only.
        let hardware = u32::from(format != MFVideoFormat_H264);
        attributes
            .SetUINT32(&MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS, hardware)
            .unwrap();
        let name = HSTRING::from(path.as_os_str());
        let writer = MFCreateSinkWriterFromURL(&name, None, &attributes).unwrap();
        let video_type = |subtype| {
            let kind = MFCreateMediaType().unwrap();
            kind.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video).unwrap();
            kind.SetGUID(&MF_MT_SUBTYPE, &subtype).unwrap();
            kind.SetUINT64(&MF_MT_FRAME_SIZE, pair(width, height))
                .unwrap();
            kind.SetUINT64(&MF_MT_FRAME_RATE, pair(fps, 1)).unwrap();
            kind.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pair(1, 1))
                .unwrap();
            kind.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)
                .unwrap();
            kind
        };
        let output = video_type(format);
        let bitrate = match pattern {
            Pattern::Fixed(_) => 60_000_000,
            _ => (width * height * fps / 8).max(1_000_000),
        };
        output.SetUINT32(&MF_MT_AVG_BITRATE, bitrate).unwrap();
        let stream = writer.AddStream(&output).unwrap();
        writer
            .SetInputMediaType(stream, &video_type(MFVideoFormat_NV12), None)
            .unwrap();
        let audio_stream = silent_audio.then(|| {
            let audio_type = |subtype| {
                let kind = MFCreateMediaType().unwrap();
                kind.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio).unwrap();
                kind.SetGUID(&MF_MT_SUBTYPE, &subtype).unwrap();
                kind.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, 2).unwrap();
                kind.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, 48_000)
                    .unwrap();
                kind.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16).unwrap();
                kind
            };
            let encoded = audio_type(MFAudioFormat_AAC);
            encoded
                .SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, 16_000)
                .unwrap();
            let pcm = audio_type(MFAudioFormat_PCM);
            pcm.SetUINT32(&MF_MT_AUDIO_BLOCK_ALIGNMENT, 4).unwrap();
            pcm.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, 48_000 * 4)
                .unwrap();
            let stream = writer.AddStream(&encoded).unwrap();
            writer.SetInputMediaType(stream, &pcm, None).unwrap();
            stream
        });
        writer.BeginWriting().unwrap();

        let (w, h) = (width as usize, height as usize);
        let size = w * h * 3 / 2;
        let mut frame = vec![128u8; size];
        if matches!(pattern, Pattern::Colour) {
            for chroma in frame[w * h..].as_chunks_mut::<2>().0 {
                chroma.copy_from_slice(&[90, 200]);
            }
        }
        if let Pattern::Fixed(picture) = pattern {
            frame.copy_from_slice(picture);
        }
        let duration = 10_000_000 / i64::from(fps);
        assert_eq!(48_000 % fps, 0);
        let sound = audio_stream.map(|_| vec![0u8; (48_000 / fps * 4) as usize]);
        let write_sample = |stream, index, bytes: &[u8]| {
            let size = bytes.len() as u32;
            let buffer = MFCreateMemoryBuffer(size).unwrap();
            let mut data = std::ptr::null_mut();
            buffer.Lock(&mut data, None, None).unwrap();
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), data, bytes.len());
            buffer.Unlock().unwrap();
            buffer.SetCurrentLength(size).unwrap();
            let sample = MFCreateSample().unwrap();
            sample.AddBuffer(&buffer).unwrap();
            sample.SetSampleTime(i64::from(index) * duration).unwrap();
            sample.SetSampleDuration(duration).unwrap();
            writer.WriteSample(stream, &sample).unwrap();
        };
        for index in 0..frames {
            for y in 0..h {
                let row = &mut frame[y * w..(y + 1) * w];
                match pattern {
                    Pattern::Ring => {
                        let edge_y = y < h / 10 || y >= h - h / 10;
                        for (x, pixel) in row.iter_mut().enumerate() {
                            let edge = edge_y || x < w / 10 || x >= w - w / 10;
                            *pixel = if edge { RING } else { level(index) };
                        }
                    }
                    Pattern::Colour => row.fill(120),
                    Pattern::Fixed(_) => {}
                    Pattern::Busy => {
                        let shift = index as usize * 8;
                        for (x, pixel) in row.iter_mut().enumerate() {
                            let checker = ((x + shift) / 64 + y / 64) % 2 * 60;
                            *pixel = (40 + ((x + y + shift) % 128) + checker) as u8;
                        }
                    }
                }
            }
            write_sample(stream, index, &frame);
            if let Some((stream, sound)) = audio_stream.zip(sound.as_deref()) {
                write_sample(stream, index, sound);
            }
        }
        writer.Finalize().unwrap();
        drop(writer);
    }
}

/// A copy of `video` whose sample description names a codec nobody has.
pub fn break_codec(video: &Path, copy: &Path) {
    let mut bytes = std::fs::read(video).unwrap();
    let mut changed = 0;
    for at in 0..bytes.len() - 4 {
        if &bytes[at..at + 4] == b"avc1" {
            bytes[at..at + 4].copy_from_slice(b"zzz9");
            changed += 1;
        }
    }
    assert!(changed > 0, "no avc1 tag in the generated file");
    std::fs::write(copy, bytes).unwrap();
}

/// A 24 bit BMP filled with one colour (`[red, green, blue]`).
pub fn write_bmp(path: &Path, width: u32, height: u32, colour: [u8; 3]) {
    let stride = (width * 3).div_ceil(4) * 4;
    let size = 54 + stride * height;
    let mut out = Vec::with_capacity(size as usize);
    out.extend_from_slice(b"BM");
    out.extend_from_slice(&size.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&54u32.to_le_bytes());
    out.extend_from_slice(&40u32.to_le_bytes());
    out.extend_from_slice(&width.to_le_bytes());
    out.extend_from_slice(&height.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&24u16.to_le_bytes());
    out.resize(54, 0);
    for _ in 0..height {
        let start = out.len();
        for _ in 0..width {
            out.extend_from_slice(&[colour[2], colour[1], colour[0]]);
        }
        out.resize(start + stride as usize, 0);
    }
    std::fs::write(path, out).unwrap();
}

/// A running player process.
pub struct PlayerProcess {
    child: Child,
    input: Option<ChildStdin>,
    lines: mpsc::Receiver<String>,
    /// Everything it has said.
    pub seen: Vec<IpcMessage>,
}

impl PlayerProcess {
    /// Start the player binary with these arguments.
    pub fn start(binary: &Path, arguments: &[String], directory: Option<&Path>) -> Self {
        Self::start_with(binary, arguments, directory, &[])
    }

    /// The same with environment variables.
    pub fn start_with(
        binary: &Path,
        arguments: &[String],
        directory: Option<&Path>,
        variables: &[(&str, &str)],
    ) -> Self {
        let mut command = Command::new(binary);
        command
            .envs(variables.iter().copied())
            .args(arguments)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit());
        if let Some(directory) = directory {
            command.current_dir(directory);
        }
        let mut child = command.spawn().unwrap();
        let output = child.stdout.take().unwrap();
        let (sender, lines) = mpsc::channel();
        std::thread::spawn(move || {
            for line in BufReader::new(output).lines().map_while(Result::ok) {
                if sender.send(line).is_err() {
                    break;
                }
            }
        });
        Self {
            input: child.stdin.take(),
            child,
            lines,
            seen: Vec::new(),
        }
    }

    /// Process id.
    pub fn pid(&self) -> u32 {
        self.child.id()
    }

    /// The next message, if one arrives in time.
    pub fn next(&mut self, timeout: Duration) -> Option<IpcMessage> {
        let line = self.lines.recv_timeout(timeout).ok()?;
        let message: IpcMessage =
            serde_json::from_str(&line).unwrap_or_else(|e| panic!("not IPC: {line}: {e}"));
        self.seen.push(message.clone());
        Some(message)
    }

    /// Read until a message matches, or panic with what arrived.
    pub fn wait_for<T>(&mut self, mut pick: impl FnMut(&IpcMessage) -> Option<T>) -> T {
        let started = Instant::now();
        let deadline = started + Duration::from_secs(30);
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            match self.next(left) {
                Some(message) => {
                    if let Some(found) = pick(&message) {
                        return found;
                    }
                }
                None => {
                    // Its output closes a moment before a player that ends has its exit code.
                    std::thread::sleep(Duration::from_secs(1));
                    panic!(
                        "expected message did not arrive from PID {} in {:?} (status {:?}), received {:#?}",
                        self.child.id(),
                        started.elapsed(),
                        self.child.try_wait(),
                        self.seen
                    )
                }
            }
        }
    }

    /// The window handle it reports.
    pub fn window(&mut self) -> HWND {
        self.wait_for(|m| match m {
            IpcMessage::LivelyMessageHwnd(m) => Some(HWND(m.hwnd as isize as _)),
            _ => None,
        })
    }

    /// The result of the load.
    pub fn loaded(&mut self) -> bool {
        self.wait_for(|m| match m {
            IpcMessage::LivelyMessageWallpaperLoaded(m) => Some(m.success),
            _ => None,
        })
    }

    /// Write one line to stdin.
    pub fn send_line(&mut self, line: &str) {
        let input = self.input.as_mut().expect("stdin open");
        writeln!(input, "{line}").unwrap();
        input.flush().unwrap();
    }

    /// Send a message.
    pub fn send(&mut self, message: &IpcMessage) {
        self.send_line(&serde_json::to_string(message).unwrap());
    }

    /// Close stdin, as a core that has exited does.
    pub fn close_input(&mut self) {
        self.input = None;
    }

    /// Wait for the process to end.
    pub fn exit_code(&mut self, timeout: Duration) -> Option<i32> {
        let deadline = Instant::now() + timeout;
        loop {
            if let Some(status) = self.child.try_wait().unwrap() {
                return status.code();
            }
            if Instant::now() > deadline {
                return None;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}

impl Drop for PlayerProcess {
    fn drop(&mut self) {
        if self.child.try_wait().ok().flatten().is_none() {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}

/// Make window coordinates physical pixels in the calling process.
pub fn dpi_aware() {
    // SAFETY: Affects this process only.
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
}

/// Whether the process that owns `window` is per-monitor (v2) DPI aware, which is
/// what makes every coordinate a physical pixel at mixed scaling (DISP-05). The
/// awareness belongs to the owning process, not to the calling test process.
pub fn is_per_monitor_v2(window: HWND) -> bool {
    use windows::Win32::UI::HiDpi::{AreDpiAwarenessContextsEqual, GetWindowDpiAwarenessContext};
    // SAFETY: Read-only queries about a window of a child process.
    unsafe {
        AreDpiAwarenessContextsEqual(
            GetWindowDpiAwarenessContext(window),
            DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
        )
        .as_bool()
    }
}

/// Size and move a window as the core does, without activating it.
pub fn place(window: HWND, x: i32, y: i32, width: i32, height: i32) {
    // SAFETY: A window of a child process; failure shows up in later checks.
    unsafe {
        SetWindowPos(
            window,
            Some(HWND_BOTTOM),
            x,
            y,
            width,
            height,
            SWP_NOACTIVATE,
        )
        .unwrap();
    }
}

/// Client pixels of a window, as `[red, green, blue]`.
pub struct Capture {
    pub width: i32,
    pub height: i32,
    pixels: Vec<u8>,
}

impl Capture {
    pub fn pixel(&self, x: i32, y: i32) -> [u8; 3] {
        let at = ((y * self.width + x) * 4) as usize;
        [self.pixels[at + 2], self.pixels[at + 1], self.pixels[at]]
    }
}

/// What the window currently shows, including swap chain content.
pub fn capture(window: HWND) -> Capture {
    capture_with_flags(window, PRINT_WINDOW_FLAGS(2))
}

/// Standard GDI WM_PRINT capture. The undocumented DWM full-content flag is
/// useful for swap chains but can return a black surface for off-screen GDI.
pub fn capture_gdi(window: HWND) -> Capture {
    capture_with_flags(window, PRINT_WINDOW_FLAGS(0))
}

fn capture_with_flags(window: HWND, flags: PRINT_WINDOW_FLAGS) -> Capture {
    // SAFETY: GDI objects are created, used and released here; the pixel buffer
    // matches the bitmap description.
    unsafe {
        let mut rect = RECT::default();
        GetClientRect(window, &mut rect).unwrap();
        let (width, height) = (rect.right, rect.bottom);
        let screen = GetDC(None);
        let memory = CreateCompatibleDC(Some(screen));
        let bitmap = CreateCompatibleBitmap(screen, width, height);
        let old = SelectObject(memory, bitmap.into());
        // 2 = PW_RENDERFULLCONTENT.
        let printed = PrintWindow(window, memory, flags);
        SelectObject(memory, old);
        let mut info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut pixels = vec![0u8; (width * height * 4) as usize];
        let lines = GetDIBits(
            screen,
            bitmap,
            0,
            height as u32,
            Some(pixels.as_mut_ptr().cast()),
            &mut info,
            DIB_RGB_COLORS,
        );
        let _ = DeleteObject(bitmap.into());
        let _ = DeleteDC(memory);
        ReleaseDC(None, screen);
        assert!(
            printed.as_bool() && lines == height,
            "window capture failed"
        );
        Capture {
            width,
            height,
            pixels,
        }
    }
}

/// The process that owns the foreground window.
pub fn foreground_pid() -> u32 {
    let mut pid = 0;
    // SAFETY: Read-only queries with a writable output.
    unsafe {
        GetWindowThreadProcessId(GetForegroundWindow(), Some(&mut pid));
    }
    pid
}

/// True while the window exists.
pub fn exists(window: HWND) -> bool {
    // SAFETY: IsWindow accepts any value.
    unsafe { IsWindow(Some(window)).as_bool() }
}

/// Kernel plus user time the process has used.
pub fn cpu_time(pid: u32) -> Duration {
    use windows::Win32::Foundation::{CloseHandle, FILETIME};
    use windows::Win32::System::Threading::{
        GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    // SAFETY: A query handle, closed before returning; outputs are writable.
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).unwrap();
        let (mut created, mut exited, mut kernel, mut user) = Default::default();
        let times = GetProcessTimes(process, &mut created, &mut exited, &mut kernel, &mut user);
        let _ = CloseHandle(process);
        times.unwrap();
        let ticks = |t: FILETIME| pair(t.dwHighDateTime, t.dwLowDateTime);
        Duration::from_nanos((ticks(kernel) + ticks(user)) * 100)
    }
}

impl PlayerProcess {
    /// Read everything the player still says, until it has been quiet for
    /// `quiet`.
    pub fn drain(&mut self, quiet: Duration) {
        while self.next(quiet).is_some() {}
    }

    /// Error messages received so far.
    pub fn errors(&self) -> Vec<String> {
        self.seen
            .iter()
            .filter_map(|message| match message {
                IpcMessage::LivelyMessageConsole(m)
                    if m.category == lively_models::ConsoleMessageType::error =>
                {
                    m.message.clone()
                }
                _ => None,
            })
            .collect()
    }
}

/// A PNG whose left half is `colour` and right half fully transparent.
pub fn write_png(path: &Path, width: u32, height: u32, colour: [u8; 3]) {
    use windows::Win32::Foundation::GENERIC_WRITE;
    use windows::Win32::Graphics::Imaging::*;
    use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, CoUninitialize};
    let [red, green, blue] = colour;
    let mut pixels = Vec::new();
    for _ in 0..height {
        for x in 0..width {
            let pixel = if x < width / 2 {
                [blue, green, red, 255]
            } else {
                [0; 4]
            };
            pixels.extend_from_slice(&pixel);
        }
    }
    // SAFETY: COM is initialized for this thread while the WIC objects live; the
    // pixel buffer matches the size and stride given.
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).ok().unwrap();
        {
            let factory: IWICImagingFactory =
                CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).unwrap();
            let stream = factory.CreateStream().unwrap();
            stream
                .InitializeFromFilename(&HSTRING::from(path.as_os_str()), GENERIC_WRITE.0)
                .unwrap();
            let encoder = factory
                .CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null())
                .unwrap();
            encoder
                .Initialize(&stream, WICBitmapEncoderNoCache)
                .unwrap();
            let mut frame = None;
            encoder
                .CreateNewFrame(&mut frame, std::ptr::null_mut())
                .unwrap();
            let frame = frame.unwrap();
            frame.Initialize(None).unwrap();
            frame.SetSize(width, height).unwrap();
            let mut format = GUID_WICPixelFormat32bppBGRA;
            frame.SetPixelFormat(&mut format).unwrap();
            assert_eq!(format, GUID_WICPixelFormat32bppBGRA);
            frame.WritePixels(height, width * 4, &pixels).unwrap();
            frame.Commit().unwrap();
            encoder.Commit().unwrap();
        }
        CoUninitialize();
    }
}

/// An uncompressed AVI with 30 pictures a second.
pub fn write_avi(
    path: &Path,
    format: &[u8; 4],
    (width, height): (u32, u32),
    bits: u32,
    frames: u32,
    picture: impl Fn(u32) -> Vec<u8>,
) {
    let size = width * height * bits / 8;
    let chunk = |name: &[u8], data: &[u8]| {
        let mut out = name.to_vec();
        out.extend((data.len() as u32).to_le_bytes());
        out.extend(data);
        out
    };
    let numbers =
        |values: &[u32]| -> Vec<u8> { values.iter().flat_map(|v| v.to_le_bytes()).collect() };
    let list = |name: &[u8], parts: &[Vec<u8>]| {
        let mut data = name.to_vec();
        data.extend(parts.concat());
        chunk(b"LIST", &data)
    };
    let main = numbers(&[
        33_333, 0, 0, 0x10, frames, 0, 1, size, width, height, 0, 0, 0, 0,
    ]);
    let mut stream = [b"vids", format.as_slice()].concat();
    let area = width | (height << 16);
    stream.extend(numbers(&[
        0,
        0,
        0,
        1,
        30,
        0,
        frames,
        size,
        u32::MAX,
        0,
        0,
        area,
    ]));
    let mut kind = numbers(&[40, width, height, 1 | (bits << 16)]);
    // Plain colours have no code there.
    kind.extend(if format == b"DIB " { &[0; 4] } else { format });
    kind.extend(numbers(&[size, 0, 0, 0, 0]));
    let header = list(
        b"hdrl",
        &[
            chunk(b"avih", &main),
            list(b"strl", &[chunk(b"strh", &stream), chunk(b"strf", &kind)]),
        ],
    );
    let pictures: Vec<_> = (0..frames)
        .map(|index| {
            let data = picture(index);
            assert_eq!(data.len(), size as usize);
            chunk(b"00dc", &data)
        })
        .collect();
    let mut index = Vec::new();
    for at in 0..frames {
        index.extend(b"00dc");
        index.extend(numbers(&[0x10, 4 + at * (size + 8), size]));
    }
    let body = [header, list(b"movi", &pictures), chunk(b"idx1", &index)].concat();
    let mut file = b"RIFF".to_vec();
    file.extend((body.len() as u32 + 4).to_le_bytes());
    file.extend(b"AVI ");
    file.extend(body);
    std::fs::write(path, file).unwrap();
}
