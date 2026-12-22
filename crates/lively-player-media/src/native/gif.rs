//! Animated pictures. Each frame is decoded when it is due, so a long animation needs no more
//! memory than a short one.

use crate::picture::{self, Bitmap};
use crate::window::{Event, Queue};
use std::path::Path;
use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::GENERIC_READ;
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::StructuredStorage::{PROPVARIANT, PropVariantToUInt32};
use windows::core::{HSTRING, PCWSTR, Result, w};

/// Shorter delays mean "as fast as you like"; players agree on this one instead.
const DEFAULT_DELAY: Duration = Duration::from_millis(100);
const SHORTEST_DELAY: Duration = Duration::from_millis(20);
/// A sleeping thread keeps time much better than a wait with a time limit.
const PRECISE: Duration = Duration::from_millis(20);

/// Sends `Event::Tick` at a given time.
pub struct Ticker {
    sender: Sender<(Instant, u64)>,
    number: u64,
}

impl Ticker {
    pub fn new(queue: Queue) -> Self {
        let (sender, receiver) = channel::<(Instant, u64)>();
        std::thread::spawn(move || {
            let mut next = receiver.recv().ok();
            while let Some((due, number)) = next {
                let left = due.saturating_duration_since(Instant::now());
                match receiver.recv_timeout(left.saturating_sub(PRECISE)) {
                    Ok(newer) => {
                        next = Some(newer);
                        continue;
                    }
                    Err(RecvTimeoutError::Disconnected) => return,
                    Err(RecvTimeoutError::Timeout) => {}
                }
                std::thread::sleep(due.saturating_duration_since(Instant::now()));
                queue.push(Event::Tick(number));
                next = receiver.recv().ok();
            }
        });
        Self { sender, number: 0 }
    }

    /// Ask for a tick; an earlier request no longer counts.
    pub fn at(&mut self, due: Instant) {
        self.number += 1;
        let _ = self.sender.send((due, self.number));
    }

    pub fn cancel(&mut self) {
        self.number += 1;
    }

    pub fn is_current(&self, number: u64) -> bool {
        self.number == number
    }
}

fn number(reader: &IWICMetadataQueryReader, name: PCWSTR) -> u32 {
    let mut value = PROPVARIANT::default();
    // SAFETY: a static name and a writable output. A missing entry counts as 0.
    unsafe {
        match reader.GetMetadataByName(name, &mut value) {
            Ok(()) => PropVariantToUInt32(&value).unwrap_or(0),
            Err(_) => 0,
        }
    }
}

pub struct Gif {
    factory: IWICImagingFactory,
    decoder: IWICBitmapDecoder,
    count: u32,
    next: u32,
    canvas: Bitmap,
    /// What has to happen to the canvas before the next frame.
    disposal: Disposal,
    delays: Vec<Duration>,
}

enum Disposal {
    Keep,
    Clear(WICRect),
    Restore(Vec<u8>),
}

impl Gif {
    pub fn open(path: &Path) -> Result<Self> {
        let factory = picture::factory()?;
        // SAFETY: the path lives through the call; the queries use a live decoder.
        unsafe {
            let decoder = factory.CreateDecoderFromFilename(
                &HSTRING::from(path.as_os_str()),
                None,
                GENERIC_READ,
                WICDecodeMetadataCacheOnDemand,
            )?;
            let count = decoder.GetFrameCount()?;
            let (mut width, mut height) = (0, 0);
            if let Ok(reader) = decoder.GetMetadataQueryReader() {
                width = number(&reader, w!("/logscrdesc/Width"));
                height = number(&reader, w!("/logscrdesc/Height"));
            }
            if width == 0 || height == 0 {
                decoder.GetFrame(0)?.GetSize(&mut width, &mut height)?;
            }
            let mut delays = Vec::with_capacity(count as usize);
            for index in 0..count {
                let delay = decoder
                    .GetFrame(index)?
                    .GetMetadataQueryReader()
                    .map(|reader| number(&reader, w!("/grctlext/Delay")))
                    .unwrap_or(0);
                let delay = Duration::from_millis(u64::from(delay) * 10);
                delays.push(if delay < SHORTEST_DELAY {
                    DEFAULT_DELAY
                } else {
                    delay
                });
            }
            Ok(Self {
                factory,
                decoder,
                count,
                next: 0,
                canvas: Bitmap {
                    width: width as i32,
                    height: height as i32,
                    pixels: vec![0; width as usize * height as usize * 4],
                },
                disposal: Disposal::Keep,
                delays,
            })
        }
    }

    pub fn size(&self) -> (i32, i32) {
        (self.canvas.width, self.canvas.height)
    }

    pub fn canvas(&self) -> &Bitmap {
        &self.canvas
    }

    pub fn is_animated(&self) -> bool {
        self.count > 1
    }

    /// Go to a share of the whole length.
    pub fn seek(&mut self, share: f64) -> Result<Duration> {
        let total: Duration = self.delays.iter().sum();
        let target = total.mul_f64(share.clamp(0.0, 1.0));
        self.next = 0;
        let mut passed = Duration::ZERO;
        loop {
            let delay = self.advance()?;
            passed += delay;
            if passed > target || self.next == self.count {
                return Ok(delay);
            }
        }
    }

    /// The share of the whole length that has been shown.
    pub fn position(&self) -> f64 {
        let total: Duration = self.delays.iter().sum();
        let shown = self.next.saturating_sub(1) as usize;
        let passed: Duration = self.delays[..shown].iter().sum();
        passed.as_secs_f64() / total.as_secs_f64().max(f64::MIN_POSITIVE)
    }

    /// Draw the next frame and return how long it stays.
    pub fn advance(&mut self) -> Result<Duration> {
        let index = if self.next >= self.count {
            0
        } else {
            self.next
        };
        if index == 0 {
            self.canvas.pixels.fill(0);
            self.disposal = Disposal::Keep;
        }
        match std::mem::replace(&mut self.disposal, Disposal::Keep) {
            Disposal::Keep => {}
            Disposal::Clear(area) => {
                for row in rows(&mut self.canvas, area) {
                    row.fill(0);
                }
            }
            Disposal::Restore(pixels) => self.canvas.pixels = pixels,
        }
        // SAFETY: outputs are writable and the pixel buffer has the frame's size.
        unsafe {
            let frame = self.decoder.GetFrame(index)?;
            let (mut width, mut height) = (0, 0);
            frame.GetSize(&mut width, &mut height)?;
            let mut area = WICRect {
                X: 0,
                Y: 0,
                Width: width as i32,
                Height: height as i32,
            };
            if let Ok(reader) = frame.GetMetadataQueryReader() {
                area.X = number(&reader, w!("/imgdesc/Left")) as i32;
                area.Y = number(&reader, w!("/imgdesc/Top")) as i32;
                self.disposal = match number(&reader, w!("/grctlext/Disposal")) {
                    2 => Disposal::Clear(area),
                    3 => Disposal::Restore(self.canvas.pixels.clone()),
                    _ => Disposal::Keep,
                };
            }
            let converter = self.factory.CreateFormatConverter()?;
            converter.Initialize(
                &frame,
                &GUID_WICPixelFormat32bppPBGRA,
                WICBitmapDitherTypeNone,
                None,
                0.0,
                WICBitmapPaletteTypeCustom,
            )?;
            let stride = width as usize * 4;
            let mut pixels = vec![0; stride * height as usize];
            converter.CopyPixels(std::ptr::null(), stride as u32, &mut pixels)?;
            for (target, source) in rows(&mut self.canvas, area).zip(pixels.chunks_exact(stride)) {
                let pairs = target.as_chunks_mut::<4>().0.iter_mut();
                for (target, source) in pairs.zip(source.as_chunks::<4>().0) {
                    if source[3] != 0 {
                        *target = *source;
                    }
                }
            }
        }
        self.next = index + 1;
        Ok(self.delays[index as usize])
    }
}

/// The part of each row of the picture that lies inside `area`.
fn rows(canvas: &mut Bitmap, area: WICRect) -> impl Iterator<Item = &mut [u8]> {
    let left = (area.X.clamp(0, canvas.width) * 4) as usize;
    let right = ((area.X + area.Width).clamp(0, canvas.width) * 4) as usize;
    canvas
        .pixels
        .chunks_exact_mut(canvas.width as usize * 4)
        .skip(area.Y.max(0) as usize)
        .take(area.Height.max(0) as usize)
        .map(move |row| &mut row[left..right])
}
