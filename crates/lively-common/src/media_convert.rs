//! Animated WebP detection, Media Foundation MP4 conversion (LIB-22), and bulk-import filtering (LIB-32).
//!
//! Upstream converts animated `.webp` to `.webm` via ffmpeg; this crate converts animated `.webp`
//! to H.264 `.mp4` using Windows Media Foundation's built-in `IMFSinkWriter` so no external encoder
//! is shipped. Frames are streamed one at a time onto a single reusable canvas buffer.
use crate::{Error, Result, factories, file_util};
use lively_models::WallpaperType;
use std::{
    fs::File,
    io::{BufReader, Read, Seek, SeekFrom},
    path::{Path, PathBuf},
};

/// Output extension produced when converting animated `.webp` files (approved difference from upstream `.webm`).
pub const CONVERTED_EXTENSION: &str = ".mp4";

/// Maximum canvas dimension accepted for WebP conversion, matching `platform::thumbnail`.
const MAX_DIMENSION: u32 = 16_384;
/// Fallback frame duration when a WebP `ANMF` chunk encodes `0` ms (matches browser/GIF convention).
const ZERO_DURATION_FALLBACK_MS: u32 = 100;

/// How bulk import (LIB-32) classifies each kept file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BulkImportKind {
    /// A `.zip` wallpaper package.
    Package,
    /// A local media file (`video`, `gif`, or `picture`), with an optional target extension if
    /// format conversion is required before packaging (animated `.webp` -> `Some(".mp4")`).
    Media {
        wallpaper_type: WallpaperType,
        convert_to_extension: Option<&'static str>,
    },
}

/// One file retained by the LIB-32 bulk-import filter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BulkImportEntry {
    pub path: PathBuf,
    pub kind: BulkImportKind,
}

/// Filter a mixed list of paths as upstream's `LibraryViewModel.AddWallpapers` does (LIB-32):
/// keeps only `.zip` wallpaper packages and local media files (`video`, `gif`, `picture`),
/// and marks media files that need conversion (animated `.webp` -> `".mp4"`).
pub fn filter_bulk_import(paths: impl IntoIterator<Item = PathBuf>) -> Vec<BulkImportEntry> {
    let mut kept = Vec::new();
    for path in paths {
        if file_util::is_package_extension(&path) {
            kept.push(BulkImportEntry {
                path,
                kind: BulkImportKind::Package,
            });
            continue;
        }
        let wallpaper_type = file_util::file_type(&path);
        if factories::is_media(wallpaper_type) && !factories::is_online(wallpaper_type) {
            let convert_to_extension = requires_conversion(&path);
            kept.push(BulkImportEntry {
                path,
                kind: BulkImportKind::Media {
                    wallpaper_type,
                    convert_to_extension,
                },
            });
        }
    }
    kept
}

/// Whether `path` needs format conversion before import (`MediaFormatConverter.RequiresConversion`).
/// Returns `Some(".mp4")` for animated `.webp` files, and `None` for still `.webp`, non-WebP
/// files, or unreadable files (still `.webp` imports directly as `WallpaperType::picture`).
pub fn requires_conversion(path: &Path) -> Option<&'static str> {
    let is_webp = path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("webp"));
    if is_webp && is_animated_webp(path).unwrap_or(false) {
        Some(CONVERTED_EXTENSION)
    } else {
        None
    }
}

/// Inspect a WebP file's RIFF container without loading frame payloads into memory.
/// Returns `Ok(true)` when the file is an animated WebP with more than one frame (`ANMF`),
/// `Ok(false)` for a still (or single-frame) WebP, and `Err` if the file is unreadable or not WebP.
pub fn is_animated_webp(path: &Path) -> Result<bool> {
    let file = File::open(path)?;
    let mut reader = BufReader::new(file);
    let riff_end = read_webp_riff_end(&mut reader)?;
    let mut anmf_count = 0u32;
    while let Some(chunk) = next_chunk_header(&mut reader, riff_end)? {
        if &chunk.fourcc == b"ANMF" {
            anmf_count += 1;
            if anmf_count > 1 {
                return Ok(true);
            }
        }
        skip_chunk_payload(&mut reader, chunk.size)?;
    }
    Ok(false)
}

#[derive(Debug, Clone, Copy)]
struct ChunkHeader {
    fourcc: [u8; 4],
    size: u32,
}

fn read_u24_le(bytes: &[u8]) -> u32 {
    u32::from(bytes[0]) | (u32::from(bytes[1]) << 8) | (u32::from(bytes[2]) << 16)
}

fn read_webp_riff_end<R: Read + Seek>(reader: &mut R) -> Result<u64> {
    let mut header = [0u8; 12];
    reader.read_exact(&mut header)?;
    if &header[0..4] != b"RIFF" || &header[8..12] != b"WEBP" {
        return Err(Error::InvalidInput("not a WebP RIFF file".into()));
    }
    let riff_size = u64::from(u32::from_le_bytes([
        header[4], header[5], header[6], header[7],
    ]));
    riff_size
        .checked_add(8)
        .ok_or_else(|| Error::InvalidInput("invalid WebP RIFF size".into()))
}

fn next_chunk_header<R: Read + Seek>(reader: &mut R, riff_end: u64) -> Result<Option<ChunkHeader>> {
    let pos = reader.stream_position()?;
    if pos + 8 > riff_end {
        return Ok(None);
    }
    let mut header = [0u8; 8];
    match reader.read_exact(&mut header) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => return Ok(None),
        Err(e) => return Err(e.into()),
    }
    let size = u32::from_le_bytes([header[4], header[5], header[6], header[7]]);
    let payload_end = pos
        .checked_add(8)
        .and_then(|p| p.checked_add(u64::from(size)))
        .ok_or_else(|| Error::InvalidInput("WebP chunk size overflow".into()))?;
    if payload_end > riff_end {
        return Err(Error::InvalidInput("truncated WebP chunk".into()));
    }
    Ok(Some(ChunkHeader {
        fourcc: [header[0], header[1], header[2], header[3]],
        size,
    }))
}

fn skip_chunk_payload<R: Seek>(reader: &mut R, size: u32) -> Result<()> {
    let padded = i64::from(size) + i64::from(size & 1);
    reader.seek(SeekFrom::Current(padded))?;
    Ok(())
}

#[cfg(windows)]
mod windows_mp4 {
    use super::*;
    use std::sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    };
    use windows::{
        Win32::{
            Foundation::HMODULE,
            Graphics::{
                Direct3D::{
                    D3D_DRIVER_TYPE_HARDWARE, D3D_FEATURE_LEVEL_11_0, D3D_FEATURE_LEVEL_11_1,
                },
                Direct3D10::ID3D10Multithread,
                Direct3D11::*,
                Dxgi::Common::{
                    DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_NV12, DXGI_RATIONAL, DXGI_SAMPLE_DESC,
                },
                Imaging::*,
            },
            Media::MediaFoundation::*,
            System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance},
        },
        core::{HSTRING, Interface},
    };

    /// Summary returned after an animated WebP is converted to MP4.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct ConversionReport {
        pub width: u32,
        pub height: u32,
        pub frame_count: u32,
        pub duration_ms: u64,
    }

    /// Running off-thread conversion task. Call [`Self::cancel`] to abort cleanly and
    /// [`Self::join`] to wait for completion and collect the [`ConversionReport`].
    pub struct ConversionHandle {
        cancel: Arc<AtomicBool>,
        thread: Option<std::thread::JoinHandle<Result<ConversionReport>>>,
    }

    impl ConversionHandle {
        pub fn cancel(&self) {
            self.cancel.store(true, Ordering::Relaxed);
        }

        pub fn join(mut self) -> Result<ConversionReport> {
            let Some(thread) = self.thread.take() else {
                return Err(Error::InvalidInput(
                    "conversion handle already joined".into(),
                ));
            };
            thread
                .join()
                .map_err(|_| Error::WallpaperPlugin("WebP conversion thread panicked".into()))?
        }
    }

    impl Drop for ConversionHandle {
        fn drop(&mut self) {
            if let Some(thread) = self.thread.take() {
                self.cancel.store(true, Ordering::Relaxed);
                let _ = thread.join();
            }
        }
    }

    /// Start converting an animated `.webp` to an H.264 `.mp4` on a dedicated worker thread.
    /// Temp output is removed automatically if conversion fails or is cancelled.
    pub fn start_webp_to_mp4(
        input: PathBuf,
        output: PathBuf,
        cancel: Arc<AtomicBool>,
    ) -> Result<ConversionHandle> {
        let worker_cancel = cancel.clone();
        let thread = std::thread::Builder::new()
            .name("lively-webp-convert".into())
            .spawn(move || convert_streaming(&input, &output, &worker_cancel))?;
        Ok(ConversionHandle {
            cancel,
            thread: Some(thread),
        })
    }

    /// Convert an animated `.webp` to an H.264 `.mp4` off the caller's thread, waiting for completion.
    pub fn convert_animated_webp_to_mp4(
        input: &Path,
        output: &Path,
        cancel: &Arc<AtomicBool>,
    ) -> Result<ConversionReport> {
        start_webp_to_mp4(input.to_path_buf(), output.to_path_buf(), cancel.clone())?.join()
    }

    /// Convert an animated `.webp` to an H.264 `.mp4` on a scoped worker thread, observing a
    /// borrowed `cancel` flag. Temp output is removed automatically on error or cancellation.
    pub fn convert_animated_webp_to_mp4_scoped(
        input: &Path,
        output: &Path,
        cancel: &AtomicBool,
    ) -> Result<ConversionReport> {
        std::thread::scope(|scope| {
            let handle = std::thread::Builder::new()
                .name("lively-webp-convert".into())
                .spawn_scoped(scope, || convert_streaming(input, output, cancel))?;
            handle
                .join()
                .map_err(|_| Error::WallpaperPlugin("WebP conversion thread panicked".into()))?
        })
    }

    struct MediaFoundationGuard;
    impl MediaFoundationGuard {
        fn start() -> Result<Self> {
            // SAFETY: Balanced by MFShutdown in Drop on the same worker thread.
            unsafe { MFStartup(MF_VERSION, MFSTARTUP_FULL)? };
            Ok(Self)
        }
    }
    impl Drop for MediaFoundationGuard {
        fn drop(&mut self) {
            // SAFETY: Matches the successful MFStartup above.
            unsafe {
                let _ = MFShutdown();
            }
        }
    }

    /// Deletes a temporary output file on Drop unless disarmed after final rename.
    struct TempFileGuard {
        path: PathBuf,
        armed: bool,
    }
    impl TempFileGuard {
        fn new(path: PathBuf) -> Self {
            Self { path, armed: true }
        }
        fn disarm(&mut self) {
            self.armed = false;
        }
    }
    impl Drop for TempFileGuard {
        fn drop(&mut self) {
            if self.armed {
                let _ = std::fs::remove_file(&self.path);
            }
        }
    }

    struct AnmfFrame {
        x: u32,
        y: u32,
        width: u32,
        height: u32,
        duration_ms: u32,
        blend: bool,
        dispose_to_bg: bool,
        single_frame_webp: Vec<u8>,
    }

    /// Wrap an `ANMF` chunk's bitstream sub-chunks (`VP8 `, `VP8L`, or `ALPH` + `VP8 `) as a
    /// standalone single-frame WebP image suitable for WIC decoding.
    fn wrap_anmf_subframe(width: u32, height: u32, sub_chunks: &[u8]) -> Result<Vec<u8>> {
        let mut has_alph = false;
        let mut offset = 0usize;
        while offset + 8 <= sub_chunks.len() {
            let fourcc = &sub_chunks[offset..offset + 4];
            let size = u32::from_le_bytes([
                sub_chunks[offset + 4],
                sub_chunks[offset + 5],
                sub_chunks[offset + 6],
                sub_chunks[offset + 7],
            ]) as usize;
            let padded = size + (size & 1);
            if offset + 8 + size > sub_chunks.len() {
                return Err(Error::InvalidInput("truncated WebP ANMF sub-chunk".into()));
            }
            if fourcc == b"ALPH" {
                has_alph = true;
            }
            offset = (offset + 8 + padded).min(sub_chunks.len());
        }
        let vp8x_len = if has_alph { 18usize } else { 0usize };
        let riff_payload = 4usize
            .checked_add(vp8x_len)
            .and_then(|n| n.checked_add(sub_chunks.len()))
            .and_then(|n| u32::try_from(n).ok())
            .ok_or_else(|| Error::InvalidInput("WebP frame too large".into()))?;
        let mut out = Vec::with_capacity(8 + riff_payload as usize);
        out.extend_from_slice(b"RIFF");
        out.extend_from_slice(&riff_payload.to_le_bytes());
        out.extend_from_slice(b"WEBP");
        if has_alph {
            let w_m1 = width - 1;
            let h_m1 = height - 1;
            out.extend_from_slice(b"VP8X");
            out.extend_from_slice(&10u32.to_le_bytes());
            out.push(0x10); // alpha flag
            out.extend_from_slice(&[0, 0, 0]);
            out.extend_from_slice(&[w_m1 as u8, (w_m1 >> 8) as u8, (w_m1 >> 16) as u8]);
            out.extend_from_slice(&[h_m1 as u8, (h_m1 >> 8) as u8, (h_m1 >> 16) as u8]);
        }
        out.extend_from_slice(sub_chunks);
        Ok(out)
    }

    fn read_anmf_frame<R: Read + Seek>(reader: &mut R, size: u32) -> Result<AnmfFrame> {
        if size < 24 {
            return Err(Error::InvalidInput("WebP ANMF chunk too small".into()));
        }
        let mut hdr = [0u8; 16];
        reader.read_exact(&mut hdr)?;
        let x = read_u24_le(&hdr[0..3]) * 2;
        let y = read_u24_le(&hdr[3..6]) * 2;
        let width = read_u24_le(&hdr[6..9]) + 1;
        let height = read_u24_le(&hdr[9..12]) + 1;
        let duration_ms = read_u24_le(&hdr[12..15]);
        let flags = hdr[15];
        let dispose_to_bg = (flags & 0x01) != 0;
        let blend = (flags & 0x02) == 0;
        if width == 0 || height == 0 || width > MAX_DIMENSION || height > MAX_DIMENSION {
            return Err(Error::InvalidInput("invalid WebP frame dimensions".into()));
        }
        let payload_len = (size - 16) as usize;
        let mut sub_chunks = vec![0u8; payload_len];
        reader.read_exact(&mut sub_chunks)?;
        if size & 1 != 0 {
            reader.seek(SeekFrom::Current(1))?;
        }
        let single_frame_webp = wrap_anmf_subframe(width, height, &sub_chunks)?;
        Ok(AnmfFrame {
            x,
            y,
            width,
            height,
            duration_ms,
            blend,
            dispose_to_bg,
            single_frame_webp,
        })
    }

    fn decode_webp_frame_bgra_wic(
        wic: &IWICImagingFactory,
        webp_bytes: &[u8],
        frame_buf: &mut Vec<u8>,
    ) -> Result<(u32, u32)> {
        // SAFETY: WIC COM objects are created and used exclusively on this worker thread's COM apartment.
        unsafe {
            let stream = wic.CreateStream()?;
            stream.InitializeFromMemory(webp_bytes)?;
            let decoder = wic.CreateDecoderFromStream(
                &stream,
                std::ptr::null(),
                WICDecodeMetadataCacheOnDemand,
            )?;
            let frame = decoder.GetFrame(0)?;
            let mut w = 0u32;
            let mut h = 0u32;
            frame.GetSize(&mut w, &mut h)?;
            if w == 0 || h == 0 || w > MAX_DIMENSION || h > MAX_DIMENSION {
                return Err(Error::InvalidInput(
                    "decoded WebP frame size invalid".into(),
                ));
            }
            let converter = wic.CreateFormatConverter()?;
            converter.Initialize(
                &frame,
                &GUID_WICPixelFormat32bppBGRA,
                WICBitmapDitherTypeNone,
                None,
                0.0,
                WICBitmapPaletteTypeCustom,
            )?;
            let stride = w
                .checked_mul(4)
                .ok_or_else(|| Error::InvalidInput("frame stride overflow".into()))?;
            let total = (stride as usize)
                .checked_mul(h as usize)
                .ok_or_else(|| Error::InvalidInput("frame buffer overflow".into()))?;
            frame_buf.resize(total, 0);
            converter.CopyPixels(std::ptr::null(), stride, frame_buf)?;
            Ok((w, h))
        }
    }

    fn decode_webp_frame_bgra_rust(
        webp_bytes: &[u8],
        frame_buf: &mut Vec<u8>,
    ) -> Result<(u32, u32)> {
        let mut decoder = image_webp::WebPDecoder::new(std::io::Cursor::new(webp_bytes))
            .map_err(|e| Error::InvalidInput(format!("WebP frame decode failed: {e}")))?;
        let (w, h) = decoder.dimensions();
        if w == 0 || h == 0 || w > MAX_DIMENSION || h > MAX_DIMENSION {
            return Err(Error::InvalidInput(
                "decoded WebP frame size invalid".into(),
            ));
        }
        let pixels = (w as usize)
            .checked_mul(h as usize)
            .ok_or_else(|| Error::InvalidInput("frame buffer overflow".into()))?;
        let total_bgra = pixels
            .checked_mul(4)
            .ok_or_else(|| Error::InvalidInput("frame buffer overflow".into()))?;
        let src_size = decoder
            .output_buffer_size()
            .ok_or_else(|| Error::InvalidInput("frame buffer overflow".into()))?;
        let mut src = vec![0u8; src_size];
        decoder
            .read_image(&mut src)
            .map_err(|e| Error::InvalidInput(format!("WebP frame decode failed: {e}")))?;
        frame_buf.resize(total_bgra, 0);
        if decoder.has_alpha() {
            for (rgba, bgra) in src
                .as_chunks::<4>()
                .0
                .iter()
                .zip(frame_buf.as_chunks_mut::<4>().0.iter_mut())
            {
                bgra[0] = rgba[2];
                bgra[1] = rgba[1];
                bgra[2] = rgba[0];
                bgra[3] = rgba[3];
            }
        } else {
            for (rgb, bgra) in src
                .as_chunks::<3>()
                .0
                .iter()
                .zip(frame_buf.as_chunks_mut::<4>().0.iter_mut())
            {
                bgra[0] = rgb[2];
                bgra[1] = rgb[1];
                bgra[2] = rgb[0];
                bgra[3] = 255;
            }
        }
        Ok((w, h))
    }

    fn decode_webp_frame_bgra(
        wic: &IWICImagingFactory,
        webp_bytes: &[u8],
        frame_buf: &mut Vec<u8>,
    ) -> Result<(u32, u32)> {
        decode_webp_frame_bgra_wic(wic, webp_bytes, frame_buf)
            .or_else(|_| decode_webp_frame_bgra_rust(webp_bytes, frame_buf))
    }

    struct Canvas<'a> {
        pixels: &'a mut [u8],
        width: u32,
        height: u32,
    }

    #[derive(Clone, Copy)]
    struct FrameRect {
        x: u32,
        y: u32,
        width: u32,
        height: u32,
    }

    fn fill_rect(canvas: &mut Canvas<'_>, rect: FrameRect, bgra: [u8; 4]) {
        let x_end = rect.x.saturating_add(rect.width).min(canvas.width) as usize;
        let y_end = rect.y.saturating_add(rect.height).min(canvas.height) as usize;
        let stride = canvas.width as usize * 4;
        for y in (rect.y as usize)..y_end {
            let row = &mut canvas.pixels[y * stride..(y + 1) * stride];
            for x in (rect.x as usize)..x_end {
                row[x * 4..x * 4 + 4].copy_from_slice(&bgra);
            }
        }
    }

    fn composite_frame(canvas: &mut Canvas<'_>, src: &[u8], rect: FrameRect, blend: bool) {
        let copy_w = rect.width.min(canvas.width.saturating_sub(rect.x)) as usize;
        let copy_h = rect.height.min(canvas.height.saturating_sub(rect.y)) as usize;
        let dst_stride = canvas.width as usize * 4;
        let src_stride = rect.width as usize * 4;
        for row in 0..copy_h {
            let dy = rect.y as usize + row;
            let dst_row = &mut canvas.pixels[dy * dst_stride..(dy + 1) * dst_stride];
            let src_row = &src[row * src_stride..row * src_stride + copy_w * 4];
            for col in 0..copy_w {
                let d_off = (rect.x as usize + col) * 4;
                let s_off = col * 4;
                let sa = u32::from(src_row[s_off + 3]);
                if !blend || sa == 255 {
                    dst_row[d_off..d_off + 4].copy_from_slice(&src_row[s_off..s_off + 4]);
                } else if sa > 0 {
                    let da = u32::from(dst_row[d_off + 3]);
                    let inv_sa = 255 - sa;
                    let out_a = sa + (da * inv_sa + 127) / 255;
                    for c in 0..3 {
                        let sc = u32::from(src_row[s_off + c]);
                        let dc = u32::from(dst_row[d_off + c]);
                        let num = sc * sa * 255 + dc * da * inv_sa;
                        let blended = (num / 255 + out_a / 2).checked_div(out_a).unwrap_or(0);
                        dst_row[d_off + c] = blended.min(255) as u8;
                    }
                    dst_row[d_off + 3] = out_a.min(255) as u8;
                }
            }
        }
    }

    /// Convert a BGRA canvas of even dimensions `(width, height)` into an NV12 buffer (BT.601 studio range).
    fn bgra_to_nv12(bgra: &[u8], width: u32, height: u32, nv12: &mut Vec<u8>) {
        let w = width as usize;
        let h = height as usize;
        let y_len = w * h;
        let uv_len = y_len / 2;
        nv12.resize(y_len + uv_len, 0);
        let (y_plane, uv_plane) = nv12.split_at_mut(y_len);

        for y in 0..h {
            let src_row = &bgra[y * w * 4..(y + 1) * w * 4];
            let y_row = &mut y_plane[y * w..(y + 1) * w];
            for x in 0..w {
                let b = i32::from(src_row[x * 4]);
                let g = i32::from(src_row[x * 4 + 1]);
                let r = i32::from(src_row[x * 4 + 2]);
                let luma = ((66 * r + 129 * g + 25 * b + 128) >> 8) + 16;
                y_row[x] = luma.clamp(16, 235) as u8;
            }
        }

        for y in (0..h).step_by(2) {
            let row0 = &bgra[y * w * 4..(y + 1) * w * 4];
            let row1 = &bgra[(y + 1) * w * 4..(y + 2) * w * 4];
            let uv_row = &mut uv_plane[(y / 2) * w..(y / 2 + 1) * w];
            for x in (0..w).step_by(2) {
                let mut r = 0i32;
                let mut g = 0i32;
                let mut b = 0i32;
                for row in [row0, row1] {
                    for dx in 0..2 {
                        let off = (x + dx) * 4;
                        b += i32::from(row[off]);
                        g += i32::from(row[off + 1]);
                        r += i32::from(row[off + 2]);
                    }
                }
                r >>= 2;
                g >>= 2;
                b >>= 2;
                let u = ((-38 * r - 74 * g + 112 * b + 128) >> 8) + 128;
                let v = ((112 * r - 94 * g - 18 * b + 128) >> 8) + 128;
                uv_row[x] = u.clamp(16, 240) as u8;
                uv_row[x + 1] = v.clamp(16, 240) as u8;
            }
        }
    }

    fn pack_u64(high: u32, low: u32) -> u64 {
        (u64::from(high) << 32) | u64::from(low)
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    enum EncodeMode {
        /// D3D11 GPU texture upload + Media Foundation GPU Video Processor (BGRA -> NV12) + hardware H.264.
        GpuD3d11,
        /// Hardware H.264 MFT fed with CPU-converted NV12 frames.
        HardwareNv12,
        /// Software H.264 MFT fed with CPU-converted NV12 frames.
        SoftwareNv12,
    }

    struct D3d11Upload {
        device: ID3D11Device,
        context: ID3D11DeviceContext,
        video_device: ID3D11VideoDevice,
        video_context: ID3D11VideoContext,
        enumerator: ID3D11VideoProcessorEnumerator,
        processor: ID3D11VideoProcessor,
        bgra_texture: ID3D11Texture2D,
        input_view: ID3D11VideoProcessorInputView,
        _manager: IMFDXGIDeviceManager,
    }

    struct SinkWriterSession {
        writer: IMFSinkWriter,
        stream_index: u32,
        d3d: Option<D3d11Upload>,
    }

    fn force_software_encode() -> bool {
        std::env::var("LIVELY_MEDIA_CONVERT_FORCE_CPU")
            .ok()
            .is_some_and(|v| {
                let v = v.trim();
                v == "1" || v.eq_ignore_ascii_case("true") || v.eq_ignore_ascii_case("yes")
            })
    }

    fn create_d3d11_video_manager(width: u32, height: u32) -> Result<D3d11Upload> {
        // SAFETY: COM and MFStartup are active on this worker thread; D3D11/MF objects are COM ref-counted.
        unsafe {
            let levels = [D3D_FEATURE_LEVEL_11_1, D3D_FEATURE_LEVEL_11_0];
            let mut device: Option<ID3D11Device> = None;
            let mut context: Option<ID3D11DeviceContext> = None;
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_HARDWARE,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_VIDEO_SUPPORT | D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                Some(&levels),
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut context),
            )?;
            let device = device.ok_or_else(|| {
                Error::WallpaperPlugin("D3D11CreateDevice returned no device".into())
            })?;
            let context = context.ok_or_else(|| {
                Error::WallpaperPlugin("D3D11CreateDevice returned no context".into())
            })?;
            let multithread: ID3D10Multithread = device.cast()?;
            let _ = multithread.SetMultithreadProtected(true);

            let video_device: ID3D11VideoDevice = device.cast()?;
            let video_context: ID3D11VideoContext = context.cast()?;
            let content_desc = D3D11_VIDEO_PROCESSOR_CONTENT_DESC {
                InputFrameFormat: D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE,
                InputFrameRate: DXGI_RATIONAL {
                    Numerator: 30,
                    Denominator: 1,
                },
                InputWidth: width,
                InputHeight: height,
                OutputFrameRate: DXGI_RATIONAL {
                    Numerator: 30,
                    Denominator: 1,
                },
                OutputWidth: width,
                OutputHeight: height,
                Usage: D3D11_VIDEO_USAGE_OPTIMAL_SPEED,
            };
            let enumerator = video_device.CreateVideoProcessorEnumerator(&content_desc)?;
            let processor = video_device.CreateVideoProcessor(&enumerator, 0)?;

            // Single reusable BGRA input texture updated per frame via UpdateSubresource.
            let bgra_desc = D3D11_TEXTURE2D_DESC {
                Width: width,
                Height: height,
                MipLevels: 1,
                ArraySize: 1,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC {
                    Count: 1,
                    Quality: 0,
                },
                Usage: D3D11_USAGE_DEFAULT,
                BindFlags: (D3D11_BIND_SHADER_RESOURCE.0 | D3D11_BIND_RENDER_TARGET.0) as u32,
                CPUAccessFlags: 0,
                MiscFlags: 0,
            };
            let mut bgra_texture: Option<ID3D11Texture2D> = None;
            device.CreateTexture2D(&bgra_desc, None, Some(&mut bgra_texture))?;
            let bgra_texture = bgra_texture
                .ok_or_else(|| Error::WallpaperPlugin("CreateTexture2D(BGRA) failed".into()))?;

            let iv_desc = D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC {
                FourCC: 0,
                ViewDimension: D3D11_VPIV_DIMENSION_TEXTURE2D,
                Anonymous: D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC_0 {
                    Texture2D: D3D11_TEX2D_VPIV {
                        MipSlice: 0,
                        ArraySlice: 0,
                    },
                },
            };
            let mut input_view: Option<ID3D11VideoProcessorInputView> = None;
            let bgra_res: ID3D11Resource = bgra_texture.cast()?;
            video_device.CreateVideoProcessorInputView(
                &bgra_res,
                &enumerator,
                &iv_desc,
                Some(&mut input_view),
            )?;
            let input_view = input_view.ok_or_else(|| {
                Error::WallpaperPlugin("CreateVideoProcessorInputView failed".into())
            })?;

            let mut reset_token = 0u32;
            let mut manager: Option<IMFDXGIDeviceManager> = None;
            MFCreateDXGIDeviceManager(&mut reset_token, &mut manager)?;
            let manager = manager
                .ok_or_else(|| Error::WallpaperPlugin("MFCreateDXGIDeviceManager failed".into()))?;
            manager.ResetDevice(&device, reset_token)?;
            Ok(D3d11Upload {
                device,
                context,
                video_device,
                video_context,
                enumerator,
                processor,
                bgra_texture,
                input_view,
                _manager: manager,
            })
        }
    }

    fn create_sink_writer_with_mode(
        path: &Path,
        width: u32,
        height: u32,
        mode: EncodeMode,
    ) -> Result<SinkWriterSession> {
        let d3d = if mode == EncodeMode::GpuD3d11 {
            Some(create_d3d11_video_manager(width, height)?)
        } else {
            None
        };
        let hardware = mode != EncodeMode::SoftwareNv12;
        // SAFETY: MFStartup is active on this thread; all MF objects are COM-reference-counted.
        unsafe {
            let mut attrs: Option<IMFAttributes> = None;
            MFCreateAttributes(&mut attrs, if d3d.is_some() { 4 } else { 3 })?;
            let attrs =
                attrs.ok_or_else(|| Error::WallpaperPlugin("MFCreateAttributes failed".into()))?;
            attrs.SetGUID(&MF_TRANSCODE_CONTAINERTYPE, &MFTranscodeContainerType_MPEG4)?;
            // Offline import transcoding should run at full speed rather than real-time throttling.
            attrs.SetUINT32(&MF_SINK_WRITER_DISABLE_THROTTLING, 1)?;
            attrs.SetUINT32(
                &MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS,
                u32::from(hardware),
            )?;
            if let Some(d3d_upload) = &d3d {
                attrs.SetUnknown(&MF_SINK_WRITER_D3D_MANAGER, &d3d_upload._manager)?;
            }

            let url = HSTRING::from(path.as_os_str());
            let writer = MFCreateSinkWriterFromURL(&url, None, &attrs)?;

            let out_type = MFCreateMediaType()?;
            out_type.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
            out_type.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_H264)?;
            let bitrate =
                (u64::from(width) * u64::from(height) * 8).clamp(500_000, 12_000_000) as u32;
            out_type.SetUINT32(&MF_MT_AVG_BITRATE, bitrate)?;
            out_type.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
            out_type.SetUINT64(&MF_MT_FRAME_SIZE, pack_u64(width, height))?;
            out_type.SetUINT64(&MF_MT_FRAME_RATE, pack_u64(30, 1))?;
            out_type.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pack_u64(1, 1))?;
            let stream_index = writer.AddStream(&out_type)?;

            // Input is always NV12 (converted on GPU by D3D11 VideoProcessor in GpuD3d11 mode),
            // preserving exact VFR animated WebP frame counts and timestamps without MF FRC.
            let in_type = MFCreateMediaType()?;
            in_type.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
            in_type.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_NV12)?;
            in_type.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
            in_type.SetUINT64(&MF_MT_FRAME_SIZE, pack_u64(width, height))?;
            in_type.SetUINT64(&MF_MT_FRAME_RATE, pack_u64(30, 1))?;
            in_type.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pack_u64(1, 1))?;
            in_type.SetUINT32(&MF_MT_DEFAULT_STRIDE, width)?;
            writer.SetInputMediaType(stream_index, &in_type, None)?;

            writer.BeginWriting()?;
            Ok(SinkWriterSession {
                writer,
                stream_index,
                d3d,
            })
        }
    }

    fn write_d3d11_bgra_sample(
        session: &SinkWriterSession,
        bgra: &[u8],
        width: u32,
        height: u32,
        frame_index: u32,
        timestamp_hns: i64,
        duration_hns: i64,
    ) -> Result<()> {
        let d3d = session
            .d3d
            .as_ref()
            .ok_or_else(|| Error::WallpaperPlugin("D3D11 upload state missing".into()))?;
        let stride = width
            .checked_mul(4)
            .ok_or_else(|| Error::InvalidInput("video frame stride overflow".into()))?;
        let expected = (stride as usize)
            .checked_mul(height as usize)
            .ok_or_else(|| Error::InvalidInput("video frame size overflow".into()))?;
        if bgra.len() < expected {
            return Err(Error::InvalidInput("BGRA frame buffer too small".into()));
        }
        // SAFETY: `bgra` has at least `stride * height` valid bytes for synchronous upload;
        // D3D11 VideoProcessorBlt converts BGRA -> NV12 on GPU into a fresh NV12 texture owned
        // via COM ref-counting by MF's DXGI surface buffer until async hardware encode completes.
        unsafe {
            d3d.context.UpdateSubresource(
                &d3d.bgra_texture,
                0,
                None,
                bgra.as_ptr().cast(),
                stride,
                0,
            );

            let nv12_desc = D3D11_TEXTURE2D_DESC {
                Width: width,
                Height: height,
                MipLevels: 1,
                ArraySize: 1,
                Format: DXGI_FORMAT_NV12,
                SampleDesc: DXGI_SAMPLE_DESC {
                    Count: 1,
                    Quality: 0,
                },
                Usage: D3D11_USAGE_DEFAULT,
                BindFlags: D3D11_BIND_RENDER_TARGET.0 as u32,
                CPUAccessFlags: 0,
                MiscFlags: 0,
            };
            let mut nv12_texture: Option<ID3D11Texture2D> = None;
            d3d.device
                .CreateTexture2D(&nv12_desc, None, Some(&mut nv12_texture))?;
            let nv12_texture = nv12_texture
                .ok_or_else(|| Error::WallpaperPlugin("CreateTexture2D(NV12) failed".into()))?;

            let ov_desc = D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC {
                ViewDimension: D3D11_VPOV_DIMENSION_TEXTURE2D,
                Anonymous: D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC_0 {
                    Texture2D: D3D11_TEX2D_VPOV { MipSlice: 0 },
                },
            };
            let mut output_view: Option<ID3D11VideoProcessorOutputView> = None;
            let nv12_res: ID3D11Resource = nv12_texture.cast()?;
            d3d.video_device.CreateVideoProcessorOutputView(
                &nv12_res,
                &d3d.enumerator,
                &ov_desc,
                Some(&mut output_view),
            )?;
            let output_view = output_view.ok_or_else(|| {
                Error::WallpaperPlugin("CreateVideoProcessorOutputView failed".into())
            })?;

            let mut streams = [D3D11_VIDEO_PROCESSOR_STREAM {
                Enable: true.into(),
                OutputIndex: 0,
                InputFrameOrField: frame_index,
                PastFrames: 0,
                FutureFrames: 0,
                ppPastSurfaces: std::ptr::null_mut(),
                pInputSurface: std::mem::ManuallyDrop::new(Some(d3d.input_view.clone())),
                ppFutureSurfaces: std::ptr::null_mut(),
                ppPastSurfacesRight: std::ptr::null_mut(),
                pInputSurfaceRight: std::mem::ManuallyDrop::new(None),
                ppFutureSurfacesRight: std::ptr::null_mut(),
            }];
            let blt_res = d3d.video_context.VideoProcessorBlt(
                &d3d.processor,
                &output_view,
                frame_index,
                &streams,
            );
            std::mem::ManuallyDrop::drop(&mut streams[0].pInputSurface);
            blt_res?;
            drop(output_view);

            let buffer = MFCreateDXGISurfaceBuffer(&ID3D11Texture2D::IID, &nv12_texture, 0, false)?;
            let buf2d: IMF2DBuffer = buffer.cast()?;
            let length = buf2d.GetContiguousLength()?;
            buffer.SetCurrentLength(length)?;

            let sample = MFCreateSample()?;
            sample.AddBuffer(&buffer)?;
            sample.SetSampleTime(timestamp_hns)?;
            sample.SetSampleDuration(duration_hns)?;
            session.writer.WriteSample(session.stream_index, &sample)?;
            Ok(())
        }
    }

    fn write_nv12_sample(
        writer: &IMFSinkWriter,
        stream_index: u32,
        nv12: &[u8],
        timestamp_hns: i64,
        duration_hns: i64,
    ) -> Result<()> {
        let len = u32::try_from(nv12.len())
            .map_err(|_| Error::InvalidInput("video frame too large".into()))?;
        // SAFETY: MFCreateMemoryBuffer returns an owned IMFMediaBuffer; Lock/Unlock pair is
        // scoped around the bounded slice copy before passing the sample to WriteSample.
        unsafe {
            let buffer = MFCreateMemoryBuffer(len)?;
            let mut ptr = std::ptr::null_mut();
            buffer.Lock(&mut ptr, None, None)?;
            std::ptr::copy_nonoverlapping(nv12.as_ptr(), ptr, nv12.len());
            let unlock_res = buffer.Unlock();
            unlock_res?;
            buffer.SetCurrentLength(len)?;

            let sample = MFCreateSample()?;
            sample.AddBuffer(&buffer)?;
            sample.SetSampleTime(timestamp_hns)?;
            sample.SetSampleDuration(duration_hns)?;
            writer.WriteSample(stream_index, &sample)?;
            Ok(())
        }
    }

    fn unique_temp_mp4(output: &Path) -> Result<PathBuf> {
        let parent = output
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        std::fs::create_dir_all(parent)?;
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let seq = COUNTER.fetch_add(1, Ordering::Relaxed);
        Ok(parent.join(format!(
            ".lively-webp-{}-{nanos:x}-{seq}.mp4",
            std::process::id()
        )))
    }

    fn convert_streaming(
        input: &Path,
        output: &Path,
        cancel: &AtomicBool,
    ) -> Result<ConversionReport> {
        if !force_software_encode() {
            for mode in [EncodeMode::GpuD3d11, EncodeMode::HardwareNv12] {
                match convert_streaming_mode(input, output, cancel, mode) {
                    Ok(report) => return Ok(report),
                    Err(Error::Cancelled) => return Err(Error::Cancelled),
                    Err(Error::InvalidInput(msg)) => return Err(Error::InvalidInput(msg)),
                    Err(Error::Io(io)) => return Err(Error::Io(io)),
                    Err(error) => {
                        tracing::info!(
                            %error,
                            ?mode,
                            input = %input.display(),
                            "GPU/hardware Media Foundation encode failed; falling back"
                        );
                    }
                }
            }
        }
        convert_streaming_mode(input, output, cancel, EncodeMode::SoftwareNv12)
    }

    fn convert_streaming_mode(
        input: &Path,
        output: &Path,
        cancel: &AtomicBool,
        mode: EncodeMode,
    ) -> Result<ConversionReport> {
        if cancel.load(Ordering::Relaxed) {
            return Err(Error::Cancelled);
        }
        let _com = crate::platform::ComScope::enter()?;
        let _mf = MediaFoundationGuard::start()?;
        // SAFETY: COM is initialized on this worker thread; WIC factory is thread-local to it.
        let wic: IWICImagingFactory =
            unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)? };

        let file = File::open(input)?;
        let mut reader = BufReader::new(file);
        let riff_end = read_webp_riff_end(&mut reader)?;

        let mut canvas_w = 0u32;
        let mut canvas_h = 0u32;
        let mut bg_bgra = [0u8, 0, 0, 255];

        // Read header chunks (`VP8X`, `ANIM`) until the first `ANMF` chunk.
        let mut first_anmf = None;
        while let Some(chunk) = next_chunk_header(&mut reader, riff_end)? {
            match &chunk.fourcc {
                b"VP8X" => {
                    if chunk.size < 10 {
                        return Err(Error::InvalidInput("invalid WebP VP8X chunk".into()));
                    }
                    let mut vp8x = [0u8; 10];
                    reader.read_exact(&mut vp8x)?;
                    if chunk.size > 10 {
                        skip_chunk_payload(&mut reader, chunk.size - 10)?;
                    }
                    canvas_w = read_u24_le(&vp8x[4..7]) + 1;
                    canvas_h = read_u24_le(&vp8x[7..10]) + 1;
                }
                b"ANIM" => {
                    if chunk.size < 6 {
                        return Err(Error::InvalidInput("invalid WebP ANIM chunk".into()));
                    }
                    let mut anim = [0u8; 6];
                    reader.read_exact(&mut anim)?;
                    if chunk.size > 6 {
                        skip_chunk_payload(&mut reader, chunk.size - 6)?;
                    }
                    bg_bgra = [anim[0], anim[1], anim[2], anim[3]];
                }
                b"ANMF" => {
                    first_anmf = Some(read_anmf_frame(&mut reader, chunk.size)?);
                    break;
                }
                _ => skip_chunk_payload(&mut reader, chunk.size)?,
            }
        }

        let Some(first_frame) = first_anmf else {
            return Err(Error::InvalidInput(
                "WebP file is not animated (no ANMF frames)".into(),
            ));
        };
        if canvas_w == 0 || canvas_h == 0 {
            canvas_w = first_frame.x + first_frame.width;
            canvas_h = first_frame.y + first_frame.height;
        }
        if canvas_w == 0 || canvas_h == 0 || canvas_w > MAX_DIMENSION || canvas_h > MAX_DIMENSION {
            return Err(Error::InvalidInput("invalid WebP canvas dimensions".into()));
        }

        // H.264 4:2:0 requires even dimensions.
        let enc_w = (canvas_w + 1) & !1;
        let enc_h = (canvas_h + 1) & !1;

        let temp_path = unique_temp_mp4(output)?;
        let mut temp_guard = TempFileGuard::new(temp_path.clone());

        let session = create_sink_writer_with_mode(&temp_path, enc_w, enc_h, mode)?;

        // Single reusable canvas + single decoded frame buffer + single NV12 buffer:
        // frames are streamed one at a time and never accumulated in memory.
        let mut canvas_pixels = vec![0u8; (enc_w as usize) * (enc_h as usize) * 4];
        let mut canvas = Canvas {
            pixels: &mut canvas_pixels,
            width: enc_w,
            height: enc_h,
        };
        fill_rect(
            &mut canvas,
            FrameRect {
                x: 0,
                y: 0,
                width: enc_w,
                height: enc_h,
            },
            bg_bgra,
        );
        let mut frame_buf = Vec::new();
        let mut nv12_buf = Vec::new();

        let mut timestamp_hns = 0i64;
        let mut total_ms = 0u64;
        let mut frame_count = 0u32;

        let mut current = Some(first_frame);
        while let Some(frame) = current {
            if cancel.load(Ordering::Relaxed) {
                drop(session);
                return Err(Error::Cancelled);
            }
            let (dec_w, dec_h) =
                decode_webp_frame_bgra(&wic, &frame.single_frame_webp, &mut frame_buf)?;
            composite_frame(
                &mut canvas,
                &frame_buf,
                FrameRect {
                    x: frame.x,
                    y: frame.y,
                    width: dec_w,
                    height: dec_h,
                },
                frame.blend,
            );

            let dur_ms = if frame.duration_ms == 0 {
                ZERO_DURATION_FALLBACK_MS
            } else {
                frame.duration_ms
            };
            let dur_hns = i64::from(dur_ms) * 10_000;
            if session.d3d.is_some() {
                write_d3d11_bgra_sample(
                    &session,
                    canvas.pixels,
                    enc_w,
                    enc_h,
                    frame_count,
                    timestamp_hns,
                    dur_hns,
                )?;
            } else {
                bgra_to_nv12(canvas.pixels, enc_w, enc_h, &mut nv12_buf);
                write_nv12_sample(
                    &session.writer,
                    session.stream_index,
                    &nv12_buf,
                    timestamp_hns,
                    dur_hns,
                )?;
            }
            timestamp_hns += dur_hns;
            total_ms += u64::from(dur_ms);
            frame_count += 1;

            if frame.dispose_to_bg {
                fill_rect(
                    &mut canvas,
                    FrameRect {
                        x: frame.x,
                        y: frame.y,
                        width: frame.width,
                        height: frame.height,
                    },
                    bg_bgra,
                );
            }

            current = None;
            while let Some(chunk) = next_chunk_header(&mut reader, riff_end)? {
                if &chunk.fourcc == b"ANMF" {
                    current = Some(read_anmf_frame(&mut reader, chunk.size)?);
                    break;
                }
                skip_chunk_payload(&mut reader, chunk.size)?;
            }
        }

        if frame_count < 2 {
            drop(session);
            return Err(Error::InvalidInput(
                "WebP file has fewer than 2 animation frames".into(),
            ));
        }
        if cancel.load(Ordering::Relaxed) {
            drop(session);
            return Err(Error::Cancelled);
        }

        // SAFETY: All samples have been written; Finalize flushes and writes the MP4 moov atom.
        unsafe { session.writer.Finalize()? };
        drop(session);

        if output.exists() {
            let _ = std::fs::remove_file(output);
        }
        std::fs::rename(&temp_path, output)?;
        temp_guard.disarm();

        Ok(ConversionReport {
            width: enc_w,
            height: enc_h,
            frame_count,
            duration_ms: total_ms,
        })
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        /// Minimal RFC 9649 lossless VP8L bitstream for a solid RGBA rectangle of any `width x height`.
        fn solid_vp8l_payload(width: u32, height: u32, rgba: [u8; 4]) -> Vec<u8> {
            let mut bits = Vec::<u8>::new();
            let mut acc = 0u64;
            let mut nbits = 0u32;
            let mut push = |val: u32, count: u32| {
                acc |= u64::from(val) << nbits;
                nbits += count;
                while nbits >= 8 {
                    bits.push((acc & 0xff) as u8);
                    acc >>= 8;
                    nbits -= 8;
                }
            };
            push(0, 1); // no transforms
            push(0, 1); // no color cache
            push(0, 1); // no meta prefix
            // Simple 1-symbol 8-bit prefix codes for Green, Red, Blue, Alpha:
            for ch in [rgba[1], rgba[0], rgba[2], rgba[3]] {
                push(1, 1); // simple code
                push(0, 1); // 1 symbol
                push(1, 1); // 8-bit symbol
                push(u32::from(ch), 8);
            }
            // Distance code: simple 1-symbol 1-bit code = 0.
            push(1, 1);
            push(0, 1);
            push(0, 1);
            push(0, 1);
            if nbits > 0 {
                bits.push((acc & 0xff) as u8);
            }

            let mut out = Vec::with_capacity(5 + bits.len());
            out.push(0x2f);
            let header = (width - 1) | ((height - 1) << 14) | (1u32 << 28);
            out.extend_from_slice(&header.to_le_bytes());
            out.extend_from_slice(&bits);
            out
        }

        fn push_chunk(buf: &mut Vec<u8>, fourcc: &[u8; 4], payload: &[u8]) {
            buf.extend_from_slice(fourcc);
            buf.extend_from_slice(&(payload.len() as u32).to_le_bytes());
            buf.extend_from_slice(payload);
            if payload.len() & 1 != 0 {
                buf.push(0);
            }
        }

        fn make_still_webp(width: u32, height: u32, rgba: [u8; 4]) -> Vec<u8> {
            let mut body = Vec::new();
            let vp8l = solid_vp8l_payload(width, height, rgba);
            push_chunk(&mut body, b"VP8L", &vp8l);
            let mut out = Vec::with_capacity(12 + body.len());
            out.extend_from_slice(b"RIFF");
            out.extend_from_slice(&((4 + body.len()) as u32).to_le_bytes());
            out.extend_from_slice(b"WEBP");
            out.extend_from_slice(&body);
            out
        }

        type TestFrameSpec = (u32, u32, u32, u32, u32, [u8; 4]);

        fn make_animated_webp(width: u32, height: u32, frames: &[TestFrameSpec]) -> Vec<u8> {
            let mut body = Vec::new();
            let w_m1 = width - 1;
            let h_m1 = height - 1;
            let vp8x = [
                0x12u8, // animation (0x02) + alpha (0x10)
                0,
                0,
                0,
                w_m1 as u8,
                (w_m1 >> 8) as u8,
                (w_m1 >> 16) as u8,
                h_m1 as u8,
                (h_m1 >> 8) as u8,
                (h_m1 >> 16) as u8,
            ];
            push_chunk(&mut body, b"VP8X", &vp8x);
            push_chunk(&mut body, b"ANIM", &[0, 0, 0, 255, 0, 0]);
            for &(x, y, fw, fh, dur_ms, rgba) in frames {
                let mut anmf = Vec::new();
                let x2 = x / 2;
                let y2 = y / 2;
                let fw_m1 = fw - 1;
                let fh_m1 = fh - 1;
                anmf.extend_from_slice(&[x2 as u8, (x2 >> 8) as u8, (x2 >> 16) as u8]);
                anmf.extend_from_slice(&[y2 as u8, (y2 >> 8) as u8, (y2 >> 16) as u8]);
                anmf.extend_from_slice(&[fw_m1 as u8, (fw_m1 >> 8) as u8, (fw_m1 >> 16) as u8]);
                anmf.extend_from_slice(&[fh_m1 as u8, (fh_m1 >> 8) as u8, (fh_m1 >> 16) as u8]);
                anmf.extend_from_slice(&[dur_ms as u8, (dur_ms >> 8) as u8, (dur_ms >> 16) as u8]);
                anmf.push(0x00); // alpha blend, do not dispose
                let vp8l = solid_vp8l_payload(fw, fh, rgba);
                push_chunk(&mut anmf, b"VP8L", &vp8l);
                push_chunk(&mut body, b"ANMF", &anmf);
            }
            let mut out = Vec::with_capacity(12 + body.len());
            out.extend_from_slice(b"RIFF");
            out.extend_from_slice(&((4 + body.len()) as u32).to_le_bytes());
            out.extend_from_slice(b"WEBP");
            out.extend_from_slice(&body);
            out
        }

        /// Verify an encoded MP4 by decoding every video frame with Media Foundation's `IMFSourceReader`.
        fn probe_mp4_with_source_reader(path: &Path) -> (u32, u32, u32, u64, Vec<[u8; 3]>) {
            let _com = crate::platform::ComScope::enter().unwrap();
            let _mf = MediaFoundationGuard::start().unwrap();
            // SAFETY: MFStartup is active on this thread; SourceReader is read-only and released on drop.
            unsafe {
                let mut attrs: Option<IMFAttributes> = None;
                MFCreateAttributes(&mut attrs, 1).unwrap();
                let attrs = attrs.unwrap();
                attrs
                    .SetUINT32(&MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, 1)
                    .unwrap();
                let url = HSTRING::from(path.as_os_str());
                let reader = MFCreateSourceReaderFromURL(&url, &attrs).unwrap();
                let decode_type = MFCreateMediaType().unwrap();
                decode_type
                    .SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)
                    .unwrap();
                decode_type
                    .SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32)
                    .unwrap();
                reader
                    .SetCurrentMediaType(
                        MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32,
                        None,
                        &decode_type,
                    )
                    .unwrap();
                let current = reader
                    .GetCurrentMediaType(MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32)
                    .unwrap();
                let packed = current.GetUINT64(&MF_MT_FRAME_SIZE).unwrap();
                let width = (packed >> 32) as u32;
                let height = packed as u32;

                let prop = reader
                    .GetPresentationAttribute(
                        MF_SOURCE_READER_MEDIASOURCE.0 as u32,
                        &MF_PD_DURATION,
                    )
                    .unwrap();
                let duration_hns: u64 = (&prop).try_into().unwrap();
                let duration_ms = duration_hns / 10_000;

                let mut decoded_frames = 0u32;
                let mut center_rgb = Vec::new();
                loop {
                    let mut flags = 0u32;
                    let mut sample = None;
                    reader
                        .ReadSample(
                            MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32,
                            0,
                            None,
                            Some(&mut flags),
                            None,
                            Some(&mut sample),
                        )
                        .unwrap();
                    if let Some(sample) = sample {
                        decoded_frames += 1;
                        let buf = sample.ConvertToContiguousBuffer().unwrap();
                        let mut ptr = std::ptr::null_mut();
                        let mut cur_len = 0u32;
                        buf.Lock(&mut ptr, None, Some(&mut cur_len)).unwrap();
                        let slice = std::slice::from_raw_parts(ptr, cur_len as usize);
                        let center = ((height / 2) * width + (width / 2)) as usize * 4;
                        if center + 3 < slice.len() {
                            center_rgb.push([slice[center + 2], slice[center + 1], slice[center]]);
                        }
                        buf.Unlock().unwrap();
                    }
                    if flags & (MF_SOURCE_READERF_ENDOFSTREAM.0 as u32) != 0 {
                        break;
                    }
                }
                (width, height, decoded_frames, duration_ms, center_rgb)
            }
        }

        #[test]
        fn rust_webp_fallback_decodes_frame_to_bgra() {
            let webp = make_still_webp(4, 3, [220, 120, 40, 255]);
            let mut bgra = Vec::new();
            let (w, h) = decode_webp_frame_bgra_rust(&webp, &mut bgra).unwrap();
            assert_eq!((w, h), (4, 3));
            assert_eq!(bgra.len(), 4 * 3 * 4);
            for px in bgra.as_chunks::<4>().0 {
                assert_eq!(*px, [40, 120, 220, 255]);
            }
        }

        #[test]
        fn software_webp_encode_preserves_top_bottom_orientation_and_colors() {
            check_webp_encode_orientation_and_colors(EncodeMode::SoftwareNv12);
        }

        #[test]
        #[ignore = "requires a D3D11 video processor and Media Foundation DXGI input support"]
        fn gpu_d3d11_webp_encode_preserves_top_bottom_orientation_and_colors() {
            check_webp_encode_orientation_and_colors(EncodeMode::GpuD3d11);
        }

        fn check_webp_encode_orientation_and_colors(mode: EncodeMode) {
            const WIDTH: usize = 320;
            const HEIGHT: usize = 240;
            let tmp = tempfile::tempdir().unwrap();
            let anim_path = tmp.path().join("split.webp");
            // Frame 0: full red canvas; Frame 1: blue bottom half over red top half -> verifies top-down orientation.
            let frames = [
                (0, 0, WIDTH as u32, HEIGHT as u32, 100, [220, 30, 30, 255]),
                (
                    0,
                    HEIGHT as u32 / 2,
                    WIDTH as u32,
                    HEIGHT as u32 / 2,
                    100,
                    [30, 60, 230, 255],
                ),
            ];
            std::fs::write(
                &anim_path,
                make_animated_webp(WIDTH as u32, HEIGHT as u32, &frames),
            )
            .unwrap();

            let mp4_path = tmp.path().join("split.mp4");
            let cancel = AtomicBool::new(false);
            let report = convert_streaming_mode(&anim_path, &mp4_path, &cancel, mode).unwrap();
            assert_eq!(report.frame_count, 2);

            let _com = crate::platform::ComScope::enter().unwrap();
            let _mf = MediaFoundationGuard::start().unwrap();
            // SAFETY: MFStartup active; SourceReader reads our freshly encoded temp MP4.
            unsafe {
                let mut attrs: Option<IMFAttributes> = None;
                MFCreateAttributes(&mut attrs, 1).unwrap();
                let attrs = attrs.unwrap();
                attrs
                    .SetUINT32(&MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, 1)
                    .unwrap();
                let url = HSTRING::from(mp4_path.as_os_str());
                let reader = MFCreateSourceReaderFromURL(&url, &attrs).unwrap();
                let decode_type = MFCreateMediaType().unwrap();
                decode_type
                    .SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)
                    .unwrap();
                decode_type
                    .SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32)
                    .unwrap();
                reader
                    .SetCurrentMediaType(
                        MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32,
                        None,
                        &decode_type,
                    )
                    .unwrap();

                let mut last_top_bottom = None;
                loop {
                    let mut flags = 0u32;
                    let mut sample = None;
                    reader
                        .ReadSample(
                            MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32,
                            0,
                            None,
                            Some(&mut flags),
                            None,
                            Some(&mut sample),
                        )
                        .unwrap();
                    if let Some(sample) = sample {
                        let buf = sample.ConvertToContiguousBuffer().unwrap();
                        let mut ptr = std::ptr::null_mut();
                        let mut cur_len = 0u32;
                        buf.Lock(&mut ptr, None, Some(&mut cur_len)).unwrap();
                        let slice = std::slice::from_raw_parts(ptr, cur_len as usize);
                        let top = (HEIGHT / 4 * WIDTH + WIDTH / 2) * 4;
                        let bot = (HEIGHT * 3 / 4 * WIDTH + WIDTH / 2) * 4;
                        last_top_bottom = Some((
                            [slice[top + 2], slice[top + 1], slice[top]],
                            [slice[bot + 2], slice[bot + 1], slice[bot]],
                        ));
                        buf.Unlock().unwrap();
                    }
                    if flags & (MF_SOURCE_READERF_ENDOFSTREAM.0 as u32) != 0 {
                        break;
                    }
                }
                let (top_rgb, bot_rgb) = last_top_bottom.expect("expected decoded frames");
                assert!(
                    top_rgb[0] > 180 && top_rgb[2] < 80,
                    "top half should be red, got {top_rgb:?} (bottom={bot_rgb:?})"
                );
                assert!(
                    bot_rgb[2] > 180 && bot_rgb[0] < 80,
                    "bottom half should be blue, got {bot_rgb:?} (top={top_rgb:?})"
                );
            }
        }

        #[test]
        // PARITY: LIB-22 (animated WebP converts to playable H.264 MP4 keeping frame count, duration and size;
        // still WebP reports picture and needs no conversion).
        fn animated_webp_converts_to_playable_mp4_and_still_webp_is_picture() {
            let tmp = tempfile::tempdir().unwrap();
            let still_path = tmp.path().join("still.webp");
            std::fs::write(&still_path, make_still_webp(64, 48, [40, 120, 200, 255])).unwrap();
            assert!(!is_animated_webp(&still_path).unwrap());
            assert_eq!(requires_conversion(&still_path), None);
            assert_eq!(file_util::file_type(&still_path), WallpaperType::picture);

            let anim_path = tmp.path().join("anim.webp");
            let frames = [
                (0, 0, 160, 120, 100, [220, 30, 30, 255]),
                (40, 30, 80, 60, 150, [30, 210, 40, 255]),
                (0, 0, 160, 120, 200, [30, 60, 230, 255]),
                (0, 0, 160, 120, 150, [230, 220, 30, 255]),
            ];
            std::fs::write(&anim_path, make_animated_webp(160, 120, &frames)).unwrap();
            assert!(is_animated_webp(&anim_path).unwrap());
            assert_eq!(requires_conversion(&anim_path), Some(".mp4"));

            let mp4_path = tmp.path().join("anim.mp4");
            let cancel = Arc::new(AtomicBool::new(false));
            let report = convert_animated_webp_to_mp4(&anim_path, &mp4_path, &cancel).unwrap();
            assert_eq!(
                report,
                ConversionReport {
                    width: 160,
                    height: 120,
                    frame_count: 4,
                    duration_ms: 600,
                }
            );
            assert!(mp4_path.is_file());

            // Verify via Media Foundation's IMFSourceReader that the MP4 is genuinely playable
            // with the right dimensions, frame count, duration, and decoded frame colors.
            let (w, h, decoded_frames, duration_ms, center_rgb) =
                probe_mp4_with_source_reader(&mp4_path);
            assert_eq!((w, h), (160, 120));
            assert_eq!(decoded_frames, 4);
            assert!(
                duration_ms.abs_diff(600) <= 50,
                "expected ~600 ms duration, got {duration_ms} ms"
            );
            assert_eq!(center_rgb.len(), 4);
            // Frame 0 red, frame 1 green (composited sub-frame), frame 2 blue, frame 3 yellow.
            assert!(
                center_rgb[0][0] > 180 && center_rgb[0][1] < 80,
                "{center_rgb:?}"
            );
            assert!(
                center_rgb[1][1] > 170 && center_rgb[1][0] < 80,
                "{center_rgb:?}"
            );
            assert!(
                center_rgb[2][2] > 180 && center_rgb[2][0] < 80,
                "{center_rgb:?}"
            );
            assert!(
                center_rgb[3][0] > 180 && center_rgb[3][1] > 180 && center_rgb[3][2] < 80,
                "{center_rgb:?}"
            );

            // No leftover temp files in the output directory.
            let leftovers: Vec<_> = std::fs::read_dir(tmp.path())
                .unwrap()
                .filter_map(|e| e.ok())
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .filter(|n| n.starts_with(".lively-webp-"))
                .collect();
            assert!(
                leftovers.is_empty(),
                "temp files left behind: {leftovers:?}"
            );
        }

        #[test]
        // PARITY: LIB-22 (a cancelled conversion leaves neither destination nor temp file).
        fn cancelled_webp_conversion_leaves_no_file() {
            let tmp = tempfile::tempdir().unwrap();
            let anim_path = tmp.path().join("long.webp");
            let frames: Vec<_> = (0..60)
                .map(|i| (0, 0, 160, 120, 50, [(i * 4) as u8, 80, 160, 255]))
                .collect();
            std::fs::write(&anim_path, make_animated_webp(160, 120, &frames)).unwrap();

            // 1. Pre-cancelled conversion returns Cancelled and writes nothing.
            let out_pre = tmp.path().join("pre-cancel.mp4");
            let pre_cancel = Arc::new(AtomicBool::new(true));
            let err = convert_animated_webp_to_mp4(&anim_path, &out_pre, &pre_cancel).unwrap_err();
            assert!(matches!(err, Error::Cancelled), "{err:?}");
            assert!(!out_pre.exists());

            // 2. Live off-thread handle cancelled while running leaves no destination or temp file.
            let out_live = tmp.path().join("live-cancel.mp4");
            let live_cancel = Arc::new(AtomicBool::new(false));
            let handle =
                start_webp_to_mp4(anim_path.clone(), out_live.clone(), live_cancel).unwrap();
            handle.cancel();
            let result = handle.join();
            assert!(
                matches!(result, Err(Error::Cancelled)),
                "expected Cancelled, got {result:?}"
            );
            assert!(
                !out_live.exists(),
                "cancelled conversion created destination"
            );
            let entries: Vec<_> = std::fs::read_dir(tmp.path())
                .unwrap()
                .filter_map(|e| e.ok())
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect();
            assert_eq!(entries, ["long.webp"]);
        }

        #[test]
        // PARITY: LIB-32 (bulk-import filter keeps only zips and media files, marking animated WebP for conversion).
        fn bulk_import_filter_keeps_zips_and_media_and_marks_animated_webp() {
            let tmp = tempfile::tempdir().unwrap();
            let make = |name: &str, bytes: &[u8]| {
                let p = tmp.path().join(name);
                std::fs::write(&p, bytes).unwrap();
                p
            };

            let zip_file = make("pack.zip", b"PK\x05\x06");
            let mp4_file = make("clip.mp4", b"video");
            let gif_file = make("loop.gif", b"GIF89a");
            let png_file = make("photo.png", b"png");
            let still_webp = make("still.webp", &make_still_webp(32, 32, [10, 20, 30, 255]));
            let anim_webp = make(
                "anim.webp",
                &make_animated_webp(
                    32,
                    32,
                    &[
                        (0, 0, 32, 32, 100, [255, 0, 0, 255]),
                        (0, 0, 32, 32, 100, [0, 255, 0, 255]),
                    ],
                ),
            );
            let html_file = make("index.html", b"<html></html>");
            let exe_file = make("game.exe", b"MZ");
            let txt_file = make("notes.txt", b"hello");
            let no_ext = make("README", b"no ext");

            let filtered = filter_bulk_import([
                zip_file.clone(),
                mp4_file.clone(),
                gif_file.clone(),
                png_file.clone(),
                still_webp.clone(),
                anim_webp.clone(),
                html_file,
                exe_file,
                txt_file,
                no_ext,
            ]);

            assert_eq!(
                filtered,
                vec![
                    BulkImportEntry {
                        path: zip_file,
                        kind: BulkImportKind::Package,
                    },
                    BulkImportEntry {
                        path: mp4_file,
                        kind: BulkImportKind::Media {
                            wallpaper_type: WallpaperType::video,
                            convert_to_extension: None,
                        },
                    },
                    BulkImportEntry {
                        path: gif_file,
                        kind: BulkImportKind::Media {
                            wallpaper_type: WallpaperType::gif,
                            convert_to_extension: None,
                        },
                    },
                    BulkImportEntry {
                        path: png_file,
                        kind: BulkImportKind::Media {
                            wallpaper_type: WallpaperType::picture,
                            convert_to_extension: None,
                        },
                    },
                    BulkImportEntry {
                        path: still_webp,
                        kind: BulkImportKind::Media {
                            wallpaper_type: WallpaperType::picture,
                            convert_to_extension: None,
                        },
                    },
                    BulkImportEntry {
                        path: anim_webp,
                        kind: BulkImportKind::Media {
                            wallpaper_type: WallpaperType::picture,
                            convert_to_extension: Some(".mp4"),
                        },
                    },
                ]
            );
        }
    }
}

#[cfg(windows)]
pub use windows_mp4::{
    ConversionHandle, ConversionReport, convert_animated_webp_to_mp4,
    convert_animated_webp_to_mp4_scoped, start_webp_to_mp4,
};
