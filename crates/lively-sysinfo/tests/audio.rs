//! Live WASAPI loopback capture verification (AV-01).
#![cfg(windows)]

use lively_sysinfo::audio;
use std::time::{Duration, Instant};
use windows::Win32::{
    Media::{Audio::*, Multimedia::KSDATAFORMAT_SUBTYPE_IEEE_FLOAT},
    System::Com::*,
};

struct ComGuard;
impl ComGuard {
    fn new() -> Self {
        // SAFETY: initializes COM on this test thread; paired by Drop.
        unsafe {
            CoInitializeEx(None, COINIT_MULTITHREADED).ok().unwrap();
        }
        Self
    }
}
impl Drop for ComGuard {
    fn drop(&mut self) {
        // SAFETY: matches successful CoInitializeEx on this thread.
        unsafe {
            CoUninitialize();
        }
    }
}

fn default_render_device_id() -> String {
    let _com = ComGuard::new();
    // SAFETY: COM is initialized on this thread; CoTaskMemFree releases GetId's string.
    unsafe {
        let enumerator: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).unwrap();
        let device = enumerator
            .GetDefaultAudioEndpoint(eRender, eMultimedia)
            .expect("default render endpoint required");
        let id = device.GetId().unwrap();
        let text = id.to_string().unwrap();
        CoTaskMemFree(Some(id.0.cast()));
        text
    }
}

/// Plays a quiet IEEE-float sine tone on the default render endpoint for `duration`.
fn play_quiet_tone(frequency_hz: f64, amplitude: f32, duration: Duration) {
    let _com = ComGuard::new();
    // SAFETY: COM is initialized on this thread; all buffers and COM objects are released cleanly.
    unsafe {
        let enumerator: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).unwrap();
        let device = enumerator
            .GetDefaultAudioEndpoint(eRender, eMultimedia)
            .expect("default render endpoint required");
        let client: IAudioClient = device.Activate(CLSCTX_ALL, None).unwrap();
        let format = client.GetMixFormat().unwrap();
        let channels = (*format).nChannels as usize;
        let rate = (*format).nSamplesPerSec as f64;
        let bits = (*format).wBitsPerSample;
        let tag = (*format).wFormatTag;
        let ieee_float = if tag == 3 {
            true
        } else if tag == 65534 && (*format).cbSize >= 22 {
            let sub = (*format.cast::<WAVEFORMATEXTENSIBLE>()).SubFormat;
            sub == KSDATAFORMAT_SUBTYPE_IEEE_FLOAT
        } else {
            false
        };
        let init = client.Initialize(AUDCLNT_SHAREMODE_SHARED, 0, 1_000_000, 0, format, None);
        CoTaskMemFree(Some(format.cast()));
        init.unwrap();
        assert!(bits == 32 && ieee_float && channels > 0);

        let buffer_frames = client.GetBufferSize().unwrap();
        let render: IAudioRenderClient = client.GetService().unwrap();
        let mut frame_index: u64 = 0;

        let write_frames = |count: u32, frame_index: &mut u64| {
            let ptr = render.GetBuffer(count).unwrap().cast::<f32>();
            for frame in 0..count as usize {
                let sample = amplitude
                    * (std::f64::consts::TAU * frequency_hz * (*frame_index as f64) / rate).sin()
                        as f32;
                for ch in 0..channels {
                    *ptr.add(frame * channels + ch) = sample;
                }
                *frame_index += 1;
            }
            render.ReleaseBuffer(count, 0).unwrap();
        };

        write_frames(buffer_frames, &mut frame_index);
        client.Start().unwrap();
        let end = Instant::now() + duration;
        while Instant::now() < end {
            std::thread::sleep(Duration::from_millis(20));
            let padding = client.GetCurrentPadding().unwrap();
            let available = buffer_frames.saturating_sub(padding);
            if available > 0 {
                write_frames(available, &mut frame_index);
            }
        }
        let _ = client.Stop();
    }
}

fn assert_loopback_detects_tone(device_id: Option<String>) {
    const TONE_HZ: f64 = 1000.0;
    // Half of the 100 ms loopback buffer is 50 ms, so 1000 Hz lands at bin 50 (smoothed across 50..=51).
    let expected_bin = (TONE_HZ * 0.05).round() as usize;

    let source = audio::source(device_id);
    let sub = source.subscribe();
    // Let loopback capture spin up before starting the tone.
    std::thread::sleep(Duration::from_millis(120));

    let player = std::thread::spawn(|| {
        play_quiet_tone(TONE_HZ, 0.02, Duration::from_millis(450));
    });

    let deadline = Instant::now() + Duration::from_secs(3);
    let mut best_peak: Option<(usize, f64)> = None;
    while Instant::now() < deadline {
        match sub.receiver.recv_timeout(Duration::from_millis(200)) {
            Ok(Ok(bins)) => {
                if let Some((index, &value)) =
                    bins.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1))
                    && value > best_peak.map_or(0.0, |(_, best)| best)
                {
                    best_peak = Some((index, value));
                }
                if best_peak.is_some_and(|(idx, val)| val > 0.01 && idx.abs_diff(expected_bin) <= 2)
                {
                    break;
                }
            }
            Ok(Err(err)) => panic!("WASAPI loopback error: {err}"),
            Err(_) => {}
        }
    }
    player.join().unwrap();
    drop(sub);

    let (peak_bin, peak_val) = best_peak.expect("no loopback spectrum frame received");
    eprintln!("loopback peak: bin={peak_bin} value={peak_val:.5} (expected ~{expected_bin})");
    assert!(
        peak_val > 0.01,
        "loopback spectrum stayed near zero (peak {peak_val:.6} at bin {peak_bin})"
    );
    assert!(
        peak_bin.abs_diff(expected_bin) <= 2,
        "loopback peak bin {peak_bin} did not match {TONE_HZ} Hz tone (expected ~{expected_bin})"
    );
}

#[test]
#[ignore = "plays a brief quiet 1 kHz tone on the default audio output device"]
// AV-01: WASAPI loopback captures audio from both the default and an explicitly chosen device.
fn wasapi_loopback_captures_tone_from_default_and_chosen_device() {
    assert_loopback_detects_tone(None);
    let id = default_render_device_id();
    assert_loopback_detects_tone(Some(id));
}
