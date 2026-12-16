#![cfg(windows)]
mod common;

use lively_models::WallpaperScaler;
use lively_player_media::picture;
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize};

fn image_metadata(path: &std::path::Path) -> (u32, u32, u32) {
    use windows::Win32::Foundation::GENERIC_READ;
    use windows::Win32::Graphics::Imaging::*;
    use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
    // SAFETY: Caller initialized COM; strings and writable sizes remain valid.
    unsafe {
        let factory: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).unwrap();
        let decoder = factory
            .CreateDecoderFromFilename(
                &windows::core::HSTRING::from(path.as_os_str()),
                None,
                GENERIC_READ,
                WICDecodeMetadataCacheOnLoad,
            )
            .unwrap();
        let mut width = 0;
        let mut height = 0;
        decoder
            .GetFrame(0)
            .unwrap()
            .GetSize(&mut width, &mut height)
            .unwrap();
        (width, height, decoder.GetFrameCount().unwrap())
    }
}

#[test]
fn wic_decodes_and_places_fixture_pixels_for_every_scaler() {
    struct Apartment;
    impl Drop for Apartment {
        fn drop(&mut self) {
            // SAFETY: Balances the successful initialization on this test thread.
            unsafe {
                CoUninitialize();
            }
        }
    }
    // SAFETY: Only this test thread's COM apartment is initialized.
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).ok().unwrap();
    }
    let _apartment = Apartment;
    let directory = tempfile::tempdir().unwrap();
    let input = directory.path().join("picture.bmp");
    common::write_bmp(&input, 320, 240, [30, 90, 170]);
    for mode in [
        WallpaperScaler::none,
        WallpaperScaler::fill,
        WallpaperScaler::uniform,
        WallpaperScaler::uniformFill,
    ] {
        let output = picture::render(&input, mode, (640, 360), [43, 43, 43]).unwrap();
        let pixel = |x: usize, y: usize| &output.pixels[(y * 640 + x) * 4..(y * 640 + x) * 4 + 4];
        assert_eq!(pixel(320, 180), &[170, 90, 30, 255]);
        assert_eq!(
            pixel(2, 2),
            if mode == WallpaperScaler::none || mode == WallpaperScaler::uniform {
                &[43, 43, 43, 255]
            } else {
                &[170, 90, 30, 255]
            }
        );
        // Exercise the same GDI DIB blit used by the process's window painter,
        // independently of DWM/off-screen PrintWindow behavior.
        // SAFETY: All GDI handles are local and restored/released before assert.
        let blitted = unsafe {
            use windows::Win32::Graphics::Gdi::*;
            let screen = GetDC(None);
            let dc = CreateCompatibleDC(Some(screen));
            let bitmap = CreateCompatibleBitmap(screen, 640, 360);
            let previous = SelectObject(dc, bitmap.into());
            output.draw(dc);
            let _ = GdiFlush();
            SelectObject(dc, previous);
            let mut header = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: 640,
                    biHeight: -360,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut pixels = vec![0_u8; 640 * 360 * 4];
            let lines = GetDIBits(
                screen,
                bitmap,
                0,
                360,
                Some(pixels.as_mut_ptr().cast()),
                &mut header,
                DIB_RGB_COLORS,
            );
            let _ = DeleteObject(bitmap.into());
            let _ = DeleteDC(dc);
            ReleaseDC(None, screen);
            (lines, pixels)
        };
        assert_eq!(blitted.0, 360);
        assert_eq!(&blitted.1[((180 * 640 + 320) * 4)..][..3], &[170, 90, 30]);
    }
    let output = directory.path().join("first-frame.jpg");
    picture::save_first_frame_jpeg(&input, &output, 1920).unwrap();
    assert_eq!(image_metadata(&output), (1920, 1440, 1));
    let jpeg = picture::render(&output, WallpaperScaler::none, (1920, 1440), [0, 0, 0]).unwrap();
    assert_eq!((jpeg.width, jpeg.height), (1920, 1440));
    let centre = &jpeg.pixels[((720 * 1920 + 960) * 4)..][..3];
    for (got, expected) in centre.iter().zip([170_i16, 90, 30]) {
        assert!((i16::from(*got) - expected).abs() <= 2);
    }

    // Two real GIF frames: a solid red 2x1 frame followed by solid blue.
    // Each image uses a clear, two literal palette indices and an end code.
    let gif = directory.path().join("red-then-blue.gif");
    let mut animation = b"GIF89a\x02\0\x01\0\x80\0\0\xff\0\0\0\0\xff".to_vec();
    for codes in [[0x04, 0x0a], [0x4c, 0x0a]] {
        animation.extend_from_slice(b"\x21\xf9\x04\0\x0a\0\0\0\x2c\0\0\0\0\x02\0\x01\0\0\x02\x02");
        animation.extend_from_slice(&codes);
        animation.push(0);
    }
    animation.push(0x3b);
    std::fs::write(&gif, animation).unwrap();
    assert_eq!(image_metadata(&gif), (2, 1, 2));
    let gif_snapshot = directory.path().join("gif-first.jpg");
    picture::save_first_frame_jpeg(&gif, &gif_snapshot, 1920).unwrap();
    assert_eq!(image_metadata(&gif_snapshot), (1920, 960, 1));
    let first =
        picture::render(&gif_snapshot, WallpaperScaler::none, (1920, 960), [0, 0, 0]).unwrap();
    let centre = &first.pixels[((480 * 1920 + 960) * 4)..][..3];
    assert!(
        centre[0] < 5 && centre[1] < 5 && centre[2] > 250,
        "GIF screenshot is not its first red frame: {centre:?}"
    );
}
