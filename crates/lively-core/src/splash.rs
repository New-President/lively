//! `Views/SplashWindow`, shown while bundled content is installed. It has its own thread, so
//! the installation neither waits for it nor stops its progress bar.
use crate::layered;
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};
use windows::{
    Win32::{
        Foundation::{HWND, POINT},
        Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MonitorFromPoint},
        UI::{
            HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI},
            WindowsAndMessaging::*,
        },
    },
    core::w,
};

/// Device-independent pixels, as all lengths here.
const SIZE: f32 = 300.0;
const RADIUS: f32 = 10.0;
const BAR_MARGIN: f32 = 25.0;
const BAR_HEIGHT: f32 = 2.5;
/// WPF's own progress bar: a quarter of the bar crosses it in two seconds.
const BAR: [u8; 3] = [0xE6, 0xE6, 0xE6];
const BLOCK: [u8; 3] = [0x06, 0xB0, 0x25];
const BLOCK_PERIOD: Duration = Duration::from_secs(2);
const FADE_OUT: Duration = Duration::from_millis(500);

/// Fades out and closes when dropped, without waiting for that.
pub struct Splash(Arc<AtomicBool>);

impl Splash {
    pub fn show() -> Self {
        let closing = Arc::new(AtomicBool::new(false));
        let asked = closing.clone();
        if let Err(error) = std::thread::Builder::new()
            .name("lively-splash".into())
            .spawn(move || {
                if let Err(error) = run(&asked) {
                    tracing::warn!(%error, "splash window");
                }
            })
        {
            tracing::warn!(%error, "cannot start splash");
        }
        Self(closing)
    }
}

impl Drop for Splash {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

struct Window(HWND);
impl Drop for Window {
    fn drop(&mut self) {
        // SAFETY: the splash window belongs to this thread.
        let _ = unsafe { DestroyWindow(self.0) };
    }
}
fn run(closing: &AtomicBool) -> anyhow::Result<()> {
    // SAFETY: plain queries with writable outputs; the point (0, 0) is on the primary display.
    let (area, dpi) = unsafe {
        let monitor = MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY);
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        GetMonitorInfoW(monitor, &mut info).ok()?;
        let (mut dpi, mut unused) = (0, 0);
        GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut unused)?;
        (info.rcWork, dpi)
    };
    let scale = dpi as f32 / 96.0;
    let size = (SIZE * scale).round() as i32;
    let picture = picture(size as usize, scale)?;
    // SAFETY: a system control class with static strings, on this thread.
    let window = unsafe {
        Window(CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            w!("STATIC"),
            w!("SplashWindow"),
            WS_POPUP,
            (area.left + area.right - size) / 2,
            (area.top + area.bottom - size) / 2,
            size,
            size,
            None,
            None,
            None,
            None,
        )?)
    };
    // SAFETY: this thread owns the queue. A thread timer still wakes it if the window closes.
    let timer = unsafe { SetTimer(None, 0, 16, None) };
    anyhow::ensure!(timer != 0, "cannot start splash animation");
    let result = animate(&window, &picture, size, scale, closing, timer);
    // SAFETY: this is the timer created above in this thread's queue.
    unsafe {
        let _ = KillTimer(None, timer);
    }
    result
}

fn animate(
    window: &Window,
    picture: &[u32],
    size: i32,
    scale: f32,
    closing: &AtomicBool,
    timer: usize,
) -> anyhow::Result<()> {
    let started = Instant::now();
    let mut fade = None;
    let mut message = MSG::default();
    loop {
        if fade.is_none() && closing.load(Ordering::Relaxed) {
            fade = Some(Instant::now());
        }
        let gone = fade.map_or(0.0, |since| {
            since.elapsed().as_secs_f32() / FADE_OUT.as_secs_f32()
        });
        if gone >= 1.0 {
            break;
        }
        let opacity = ((1.0 - gone) * 255.0).round() as u8;
        // SAFETY: checks the window owned by this same thread.
        if !unsafe { IsWindow(Some(window.0)) }.as_bool() {
            break;
        }
        layered::draw(window.0, (size, size), opacity, |pixels| {
            pixels.copy_from_slice(picture);
            progress_bar(pixels, size as usize, scale, started.elapsed());
        })?;
        // SAFETY: this thread's own window and message queue.
        unsafe {
            let _ = ShowWindow(window.0, SW_SHOWNOACTIVATE);
            loop {
                match GetMessageW(&mut message, None, 0, 0).0 {
                    -1 => return Err(windows::core::Error::from_thread().into()),
                    0 => return Ok(()),
                    _ if message.message == WM_TIMER && message.wParam.0 == timer => break,
                    _ => {
                        DispatchMessageW(&message);
                    }
                }
            }
        }
    }
    Ok(())
}

/// Upstream's `splash.png` stretched over the window, with round corners.
fn picture(size: usize, scale: f32) -> anyhow::Result<Vec<u32>> {
    let picture = image::load_from_memory(include_bytes!("../resources/splash.jpg"))?.into_rgb8();
    let picture = image::imageops::resize(
        &picture,
        size as u32,
        size as u32,
        image::imageops::FilterType::Triangle,
    );
    let radius = RADIUS * scale;
    let edge = size as f32 / 2.0;
    Ok(picture
        .enumerate_pixels()
        .map(|(x, y, color)| {
            let outside = |at: u32| ((at as f32 + 0.5 - edge).abs() - (edge - radius)).max(0.0);
            let cover = (radius + 0.5 - outside(x).hypot(outside(y))).clamp(0.0, 1.0);
            layered::pixel((cover * 255.0).round() as u8, color.0)
        })
        .collect())
}

fn progress_bar(pixels: &mut [u32], size: usize, scale: f32, elapsed: Duration) {
    let margin = (BAR_MARGIN * scale).round() as usize;
    let height = (BAR_HEIGHT * scale).round() as usize;
    let width = size - 2 * margin;
    let turn = elapsed.as_secs_f32() / BLOCK_PERIOD.as_secs_f32();
    // The block comes in from the left and leaves on the right.
    let left = (-0.375 + 1.5 * turn.fract()) * width as f32;
    let block = left..left + width as f32 / 4.0;
    for row in pixels
        .chunks_exact_mut(size)
        .skip(size - margin - height)
        .take(height)
    {
        for (x, pixel) in row[margin..margin + width].iter_mut().enumerate() {
            let color = if block.contains(&(x as f32 + 0.5)) {
                BLOCK
            } else {
                BAR
            };
            *pixel = layered::pixel(255, color);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    // UI-62: the picture has round corners, and the bar at its lower edge moves.
    fn splash_looks_like_upstreams() {
        for scale in [1.0, 1.5] {
            let size = (SIZE * scale) as usize;
            let mut pixels = picture(size, scale).unwrap();
            assert_eq!(pixels[0] >> 24, 0);
            assert_eq!(pixels[size / 2] >> 24, 255);
            assert_eq!(pixels[size * size - 1] >> 24, 0);

            let margin = (BAR_MARGIN * scale).round() as usize;
            let bar = size * (size - margin - 1);
            let green = |pixels: &[u32]| {
                let row = &pixels[bar + margin..bar + size - margin];
                let block = layered::pixel(255, BLOCK);
                (
                    row.iter().position(|&pixel| pixel == block),
                    row.iter().filter(|&&pixel| pixel == block).count(),
                )
            };
            progress_bar(&mut pixels, size, scale, Duration::ZERO);
            assert_eq!(green(&pixels), (None, 0));
            progress_bar(&mut pixels, size, scale, BLOCK_PERIOD / 2);
            let width = size - 2 * margin;
            let (left, count) = green(&pixels);
            assert!(left.unwrap().abs_diff(width * 3 / 8) <= 1, "{left:?}");
            assert!(count.abs_diff(width / 4) <= 1, "{count}");
        }
    }
}
