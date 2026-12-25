//! Animated pictures. Each frame is read and decoded when it is due, so a long animation needs no
//! more memory than a short one. Windows' own decoder takes about twice as long.

use crate::picture::Bitmap;
use std::fs::File;
use std::io::{self, BufReader, Read, Seek};
use std::os::windows::fs::FileExt;
use std::path::Path;
use std::time::Duration;
use windows::Win32::Foundation::{ERROR_INVALID_DATA, RECT};
use windows::core::Result;

/// Shorter delays mean "as fast as you like"; players agree on this one instead.
const DEFAULT_DELAY: Duration = Duration::from_millis(100);
const SHORTEST_DELAY: Duration = Duration::from_millis(20);
/// Codes have at most 12 bits.
const CODES: usize = 4096;
/// In a larger picture something is wrong. It would need 400 MB.
const MOST_PIXELS: usize = 100_000_000;

type Palette = [[u8; 4]; 256];

struct Frame {
    /// Where its colours and its data are in the file.
    start: u64,
    length: usize,
    /// Of its own palette, if it has one.
    colours: usize,
    left: usize,
    top: usize,
    width: usize,
    height: usize,
    interlaced: bool,
    transparent: Option<u8>,
    disposal: u8,
    delay: Duration,
}

pub struct Gif {
    file: File,
    palette: Palette,
    frames: Vec<Frame>,
    next: usize,
    canvas: Bitmap,
    /// What has to happen to the canvas before the next frame.
    disposal: Disposal,
    /// The part of the canvas that is not on the screen yet.
    changed: RECT,
    /// Kept to be used again.
    data: Vec<u8>,
    unpacker: Unpacker,
}

enum Disposal {
    Keep,
    Clear(RECT),
    Restore(Vec<u8>, RECT),
}

/// The colours that follow in `data`, as blue, green, red and opaque.
fn palette(data: &[u8]) -> Palette {
    let mut palette = [[0, 0, 0, 255]; 256];
    for (to, from) in palette.iter_mut().zip(data.as_chunks::<3>().0) {
        *to = [from[2], from[1], from[0], 255];
    }
    palette
}

/// How many bytes a palette has, from the flags before it.
fn palette_length(flags: u8) -> usize {
    if flags & 0x80 == 0 {
        0
    } else {
        6 << (flags & 7)
    }
}

fn read<const N: usize>(file: &mut impl Read) -> io::Result<[u8; N]> {
    let mut bytes = [0; N];
    file.read_exact(&mut bytes).map(|()| bytes)
}

/// Pass over blocks that each begin with their length, up to an empty one.
fn skip_blocks(file: &mut BufReader<&File>) -> io::Result<()> {
    loop {
        match read(file)? {
            [0] => return Ok(()),
            [length] => file.seek_relative(length.into())?,
        }
    }
}

fn pair(bytes: &[u8]) -> usize {
    usize::from(u16::from_le_bytes([bytes[0], bytes[1]]))
}

/// Read the next frame's description. The end of the file comes as an error or as nothing.
fn describe(file: &mut BufReader<&File>, length: u64) -> io::Result<Option<Frame>> {
    let (mut delay, mut transparent, mut disposal) = (0, None, 0);
    loop {
        match read(file)? {
            [0x21] => {
                if read(file)? == [0xF9] {
                    let [size, flags, low, high, index] = read(file)?;
                    delay = u64::from(low) + 256 * u64::from(high);
                    transparent = (flags & 1 != 0).then_some(index);
                    disposal = flags >> 2 & 7;
                    file.seek_relative(i64::from(size) - 4)?;
                }
                skip_blocks(file)?;
            }
            [0x2C] => {
                let place: [u8; 9] = read(file)?;
                let start = file.stream_position()?;
                let colours = palette_length(place[8]);
                file.seek_relative(colours as i64 + 1)?;
                // A file that was cut off shows what is there.
                let _ = skip_blocks(file);
                let end = file.stream_position()?.min(length);
                let delay = Duration::from_millis(delay * 10);
                return Ok(Some(Frame {
                    start,
                    length: end.saturating_sub(start) as usize,
                    colours,
                    left: pair(&place),
                    top: pair(&place[2..]),
                    width: pair(&place[4..]),
                    height: pair(&place[6..]),
                    interlaced: place[8] & 0x40 != 0,
                    transparent,
                    disposal,
                    delay: if delay < SHORTEST_DELAY {
                        DEFAULT_DELAY
                    } else {
                        delay
                    },
                }));
            }
            _ => return Ok(None),
        }
    }
}

impl Gif {
    pub fn open(path: &Path) -> Result<Self> {
        let file = File::open(path)?;
        let length = file.metadata()?.len();
        let mut reader = BufReader::with_capacity(0x10000, &file);
        let header: [u8; 13] = read(&mut reader)?;
        let mut colours = vec![0; palette_length(header[10])];
        reader.read_exact(&mut colours)?;
        let mut frames = Vec::new();
        while let Ok(Some(frame)) = describe(&mut reader, length) {
            frames.push(frame);
        }
        let (mut width, mut height) = (pair(&header[6..]), pair(&header[8..]));
        let first = frames.first().ok_or(ERROR_INVALID_DATA)?;
        if width == 0 || height == 0 {
            (width, height) = (first.width, first.height);
        }
        let largest = frames.iter().map(|f| f.width * f.height).max();
        let pixels = (width * height).max(largest.unwrap_or(0));
        if !header.starts_with(b"GIF8") || pixels == 0 || pixels > MOST_PIXELS {
            return Err(ERROR_INVALID_DATA.into());
        }
        Ok(Self {
            file,
            palette: palette(&colours),
            frames,
            next: 0,
            canvas: Bitmap {
                width: width as i32,
                height: height as i32,
                pixels: vec![0; width * height * 4],
            },
            disposal: Disposal::Keep,
            changed: RECT::default(),
            data: Vec::new(),
            unpacker: Unpacker::default(),
        })
    }

    pub fn size(&self) -> (i32, i32) {
        (self.canvas.width, self.canvas.height)
    }

    pub fn canvas(&self) -> &Bitmap {
        &self.canvas
    }

    /// The part of the canvas that changed since the last call.
    pub fn take_changed(&mut self) -> RECT {
        std::mem::take(&mut self.changed)
    }

    pub fn is_animated(&self) -> bool {
        self.frames.len() > 1
    }

    /// Go to a share of the whole length.
    pub fn seek(&mut self, share: f64) -> Result<Duration> {
        let total: Duration = self.frames.iter().map(|frame| frame.delay).sum();
        let target = total.mul_f64(share.clamp(0.0, 1.0));
        self.next = 0;
        let mut passed = Duration::ZERO;
        loop {
            let delay = self.advance()?;
            passed += delay;
            if passed > target || self.next == self.frames.len() {
                return Ok(delay);
            }
        }
    }

    /// Go on by a time, over the end if need be. The picture that is shown stays for `left` more.
    /// Returns how long the new one does.
    pub fn skip(&mut self, by: Duration, left: Duration) -> Result<Duration> {
        let total: Duration = self.frames.iter().map(|frame| frame.delay).sum();
        let (mut by, mut left) = (by.as_nanos() % total.as_nanos().max(1), left);
        while by >= left.as_nanos() {
            by -= left.as_nanos();
            left = self.advance()?;
        }
        Ok(left - Duration::from_nanos(by as u64))
    }

    /// The share of the whole length that has been shown.
    pub fn position(&self) -> f64 {
        let length = |frames: &[Frame]| -> f64 {
            let sum: Duration = frames.iter().map(|frame| frame.delay).sum();
            sum.as_secs_f64()
        };
        let shown = self.next.saturating_sub(1);
        length(&self.frames[..shown]) / length(&self.frames).max(f64::MIN_POSITIVE)
    }

    /// Draw the next frame and return how long it stays.
    pub fn advance(&mut self) -> Result<Duration> {
        let index = self.next % self.frames.len();
        if index == 0 {
            self.canvas.pixels.fill(0);
            self.disposal = Disposal::Keep;
            self.changed = RECT {
                left: 0,
                top: 0,
                right: self.canvas.width,
                bottom: self.canvas.height,
            };
        }
        match std::mem::replace(&mut self.disposal, Disposal::Keep) {
            Disposal::Keep => {}
            Disposal::Clear(area) => {
                rows(&mut self.canvas, area).for_each(|row| row.fill(0));
                self.changed = both(self.changed, area);
            }
            Disposal::Restore(pixels, area) => {
                let mut rest = pixels.as_slice();
                for row in rows(&mut self.canvas, area) {
                    let (first, after) = rest.split_at(row.len());
                    row.copy_from_slice(first);
                    rest = after;
                }
                self.changed = both(self.changed, area);
            }
        }
        let frame = &self.frames[index];
        let (across, down) = (self.canvas.width as usize, self.canvas.height as usize);
        let area = RECT {
            left: frame.left.min(across) as i32,
            top: frame.top.min(down) as i32,
            right: (frame.left + frame.width).min(across) as i32,
            bottom: (frame.top + frame.height).min(down) as i32,
        };
        self.disposal = match frame.disposal {
            2 => Disposal::Clear(area),
            3 => {
                let kept: Vec<_> = rows(&mut self.canvas, area).map(|row| &*row).collect();
                Disposal::Restore(kept.concat(), area)
            }
            _ => Disposal::Keep,
        };
        self.changed = both(self.changed, area);
        self.data.resize(frame.length, 0);
        let mut got = 0;
        while got < self.data.len() {
            match self
                .file
                .seek_read(&mut self.data[got..], frame.start + got as u64)?
            {
                0 => break,
                count => got += count,
            }
        }
        let own = self.data[..got].get(..frame.colours);
        let own = own.filter(|colours| !colours.is_empty()).map(palette);
        let data = self.data[..got].get(frame.colours..).unwrap_or_default();
        let indices = self.unpacker.unpack(data, frame.width * frame.height);
        let palette = own.as_ref().unwrap_or(&self.palette);
        for (number, line) in indices.chunks(frame.width.max(1)).enumerate() {
            let y = frame.top
                + if frame.interlaced {
                    interlaced(number, frame.height)
                } else {
                    number
                };
            if y >= down {
                continue;
            }
            let start = (y * across + area.left as usize) * 4;
            let end = (y * across + area.right as usize) * 4;
            let row = self.canvas.pixels[start..end].as_chunks_mut::<4>().0;
            paint(row, line, palette, frame.transparent);
        }
        self.next = index + 1;
        Ok(frame.delay)
    }
}

/// Give the pixels the colours of these numbers, except where they are transparent.
fn paint(row: &mut [[u8; 4]], numbers: &[u8], palette: &Palette, transparent: Option<u8>) {
    let Some(transparent) = transparent else {
        for (pixel, number) in row.iter_mut().zip(numbers) {
            *pixel = palette[usize::from(*number)];
        }
        return;
    };
    for (pixels, numbers) in row.chunks_mut(8).zip(numbers.chunks(8)) {
        // Most of a frame often stays as it was.
        if numbers == [transparent; 8] {
            continue;
        }
        for (pixel, number) in pixels.iter_mut().zip(numbers) {
            // Both are read, so the processor has nothing to guess.
            let new = u32::from_ne_bytes(palette[usize::from(*number)]);
            let old = u32::from_ne_bytes(*pixel);
            *pixel = u32::to_ne_bytes(if *number == transparent { old } else { new });
        }
    }
}

/// Where the row with this number in the file belongs: every eighth comes first, then those in
/// the middle between them, and so on.
fn interlaced(mut number: usize, height: usize) -> usize {
    for (first, step) in [(0, 8), (4, 8), (2, 4)] {
        let count = height.saturating_sub(first).div_ceil(step);
        if number < count {
            return first + number * step;
        }
        number -= count;
    }
    1 + number * 2
}

/// The smallest area with both in it.
fn both(a: RECT, b: RECT) -> RECT {
    let is_empty = |r: RECT| r.right <= r.left || r.bottom <= r.top;
    if is_empty(a) {
        b
    } else if is_empty(b) {
        a
    } else {
        RECT {
            left: a.left.min(b.left),
            top: a.top.min(b.top),
            right: a.right.max(b.right),
            bottom: a.bottom.max(b.bottom),
        }
    }
}

/// The part of each row of the picture that lies inside `area`.
fn rows(canvas: &mut Bitmap, area: RECT) -> impl Iterator<Item = &mut [u8]> {
    canvas
        .pixels
        .chunks_exact_mut(canvas.width as usize * 4)
        .take(area.bottom as usize)
        .skip(area.top as usize)
        .map(move |row| &mut row[area.left as usize * 4..area.right.max(area.left) as usize * 4])
}

/// Undoes the LZW compression.
#[derive(Default)]
struct Unpacker {
    packed: Vec<u8>,
    out: Vec<u8>,
    /// Where the text of each code was written last, and its length. That of a new code is the
    /// text of the last one and the byte after it, so it is always there in one piece.
    codes: Vec<(u32, u32)>,
}

impl Unpacker {
    /// `data` begins with the size of the first codes. Returns at most `wanted` numbers, and fewer
    /// if the data are broken.
    fn unpack(&mut self, data: &[u8], wanted: usize) -> &[u8] {
        self.packed.clear();
        let Some((&bits, mut blocks)) = data.split_first().filter(|(bits, _)| **bits <= 8) else {
            return &[];
        };
        while let Some((&length, rest)) = blocks.split_first().filter(|(length, _)| **length > 0) {
            let (block, rest) = rest.split_at(rest.len().min(length.into()));
            self.packed.extend_from_slice(block);
            blocks = rest;
        }
        self.codes.resize(CODES, (0, 0));
        self.out.resize(wanted.max(self.out.len()), 0);
        let out = &mut self.out[..wanted];
        let clear = 1usize << bits;
        let first_size = u32::from(bits) + 1;
        let (mut size, mut next) = (first_size, clear + 2);
        let mut last: Option<(u32, u32)> = None;
        let mut filled = 0;
        let (mut buffer, mut held) = (0u64, 0);
        let mut packed = self.packed.iter();
        while filled < wanted {
            while held < size {
                let Some(byte) = packed.next() else {
                    return &self.out[..filled];
                };
                buffer |= u64::from(*byte) << held;
                held += 8;
            }
            let code = buffer as usize & ((1 << size) - 1);
            buffer >>= size;
            held -= size;
            if code == clear {
                (size, next, last) = (first_size, clear + 2, None);
                continue;
            }
            let text = if code < clear {
                out[filled] = code as u8;
                filled += 1;
                (filled as u32 - 1, 1)
            } else {
                // The second is the text of the last code and its own first byte, which is where
                // the new text begins.
                let (from, length) = match last {
                    Some(_) if code > clear + 1 && code < next => self.codes[code],
                    Some((from, length)) if code == next => (from, length + 1),
                    _ => break,
                };
                let start = filled;
                let count = (length as usize).min(wanted - filled);
                let from = from as usize;
                out[start] = out[from];
                if count <= 16 && start + 16 <= wanted {
                    // Most are short. What is copied too much is written again later.
                    let text: [u8; 16] = out[from..from + 16].try_into().unwrap_or_default();
                    out[start..start + 16].copy_from_slice(&text);
                } else {
                    out.copy_within(from..from + count, start);
                }
                filled += count;
                (start as u32, length)
            };
            if let Some((from, length)) = last
                && next < CODES
            {
                self.codes[next] = (from, length + 1);
                next += 1;
                if next == 1 << size && size < 12 {
                    size += 1;
                }
            }
            last = Some(text);
        }
        &self.out[..filled]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::picture;
    use windows::Win32::Foundation::GENERIC_WRITE;
    use windows::Win32::Graphics::Imaging::*;
    use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
    use windows::core::HSTRING;

    const SIZE: (usize, usize) = (321, 203);

    /// Parts that repeat and parts that do not, so codes get long and the list of them full.
    fn numbers() -> Vec<u8> {
        let mut noise = 1u32;
        (0..SIZE.0 * SIZE.1)
            .map(|i| {
                noise = noise.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                match i / 6000 % 3 {
                    0 => 7,
                    1 => (i / 5 % 11) as u8,
                    _ => (noise >> 24) as u8,
                }
            })
            .collect()
    }

    /// Lets Windows write a GIF of these numbers. The colour of each is known.
    fn write(path: &Path, numbers: &[u8]) {
        // SAFETY: plain use of new objects; the pixels have the size that is given.
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let factory = picture::factory().unwrap();
            let stream = factory.CreateStream().unwrap();
            let name = HSTRING::from(path.as_os_str());
            stream
                .InitializeFromFilename(&name, GENERIC_WRITE.0)
                .unwrap();
            let encoder = factory
                .CreateEncoder(&GUID_ContainerFormatGif, std::ptr::null())
                .unwrap();
            encoder
                .Initialize(&stream, WICBitmapEncoderNoCache)
                .unwrap();
            let palette = factory.CreatePalette().unwrap();
            let colours: Vec<u32> = (0..256).map(|i| 0xFF00_0000 | (i * 0x01_0203)).collect();
            palette.InitializeCustom(&colours).unwrap();
            let mut frame = None;
            encoder
                .CreateNewFrame(&mut frame, std::ptr::null_mut())
                .unwrap();
            let frame = frame.unwrap();
            frame.Initialize(None).unwrap();
            frame.SetSize(SIZE.0 as u32, SIZE.1 as u32).unwrap();
            frame.SetPalette(&palette).unwrap();
            let mut format = GUID_WICPixelFormat8bppIndexed;
            frame.SetPixelFormat(&mut format).unwrap();
            frame
                .WritePixels(SIZE.1 as u32, SIZE.0 as u32, numbers)
                .unwrap();
            frame.Commit().unwrap();
            encoder.Commit().unwrap();
        }
    }

    fn colour(number: u8) -> [u8; 4] {
        let [blue, green, red, _] = (u32::from(number) * 0x01_0203).to_le_bytes();
        [blue, green, red, 255]
    }

    #[test]
    fn a_skip_lands_where_the_time_does() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("a.gif");
        write(&path, &numbers());
        let ms = Duration::from_millis;
        // The left time of the first frame, how far to go, the frame there and its left time.
        for (left, by, frame, rest) in [
            (100, 0, 0, 100),
            (40, 39, 0, 1),
            (40, 40, 1, 200),
            (40, 250, 2, 290),
            (40, 600, 0, 40),
            (100, 600 * 1000 + 350, 2, 250),
            (0, 0, 1, 200),
        ] {
            let mut gif = Gif::open(&path).unwrap();
            gif.frames.extend(Gif::open(&path).unwrap().frames);
            gif.frames.extend(Gif::open(&path).unwrap().frames);
            for (frame, delay) in gif.frames.iter_mut().zip([100, 200, 300]) {
                frame.delay = ms(delay);
            }
            gif.advance().unwrap();
            let shown = gif.skip(ms(by), ms(left)).unwrap();
            assert_eq!(((gif.next + 2) % 3, shown), (frame, ms(rest)), "{by}");
        }
    }

    #[test]
    fn a_picture_comes_out_as_it_went_in() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("a.gif");
        let numbers = numbers();
        write(&path, &numbers);
        let mut gif = Gif::open(&path).unwrap();
        assert_eq!(gif.size(), (SIZE.0 as i32, SIZE.1 as i32));
        gif.advance().unwrap();
        let expected: Vec<_> = numbers.iter().flat_map(|n| colour(*n)).collect();
        assert!(gif.canvas().pixels == expected);

        // The same rows, but marked as being in the other order.
        let mut file = std::fs::read(&path).unwrap();
        file[gif.frames[0].start as usize - 1] |= 0x40;
        std::fs::write(&path, &file).unwrap();
        let mut gif = Gif::open(&path).unwrap();
        gif.advance().unwrap();
        let row = |bytes: &[u8], y: usize| bytes[y * SIZE.0 * 4..][..SIZE.0 * 4].to_vec();
        for (y, from) in [(8, 1), (4, 26), (2, 51), (1, 102), (201, 202)] {
            assert!(row(&gif.canvas().pixels, y) == row(&expected, from), "{y}");
        }

        // Cut off or full of nonsense, it still ends.
        let half = file.len() / 2;
        std::fs::write(&path, &file[..half]).unwrap();
        let mut gif = Gif::open(&path).unwrap();
        gif.advance().unwrap();
        assert!(row(&gif.canvas().pixels, 0) == row(&expected, 0));
        for seed in 0..200usize {
            let mut broken = file.clone();
            for i in 0..40 {
                let at = (seed * 7919 + i * 104_729) % broken.len();
                broken[at] = (seed * 31 + i * 17) as u8;
            }
            std::fs::write(&path, &broken).unwrap();
            if let Ok(mut gif) = Gif::open(&path) {
                let _ = gif.advance();
                let _ = gif.seek(0.9);
            }
        }
        std::fs::write(&path, "GIF8").unwrap();
        assert!(Gif::open(&path).is_err());
    }
}
