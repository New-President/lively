use rustfft::{FftPlanner, num_complex::Complex};
use std::{collections::VecDeque, sync::Arc};
/// MathNet FourierOptions.Default: positive exponent, symmetric 1/sqrt(N)
/// normalization. Magnitudes are independent of the exponent sign.
/// Upstream has no window and emits 128 bins with two-frame temporal and
/// asymmetric two-bin horizontal smoothing.
///
/// `process` takes the whole capture buffer (100 ms of interleaved floats). The
/// transform covers its first half: upstream writes `FloatBuffer.Length / 8`,
/// and NAudio's `FloatBuffer.Length` is the length in bytes, not floats.
pub struct Spectrum {
    history: VecDeque<Vec<f64>>,
    planner: FftPlanner<f64>,
    silent: bool,
}
impl Default for Spectrum {
    fn default() -> Self {
        Self {
            history: VecDeque::new(),
            planner: FftPlanner::new(),
            silent: false,
        }
    }
}
impl Spectrum {
    pub fn process(&mut self, buffer: &[f32]) -> Result<Option<[f64; 128]>, String> {
        let n = buffer.len() / 2;
        if n < 128 {
            return Err(format!("Upstream FFT needs at least 128 bins; got {n}"));
        }
        if buffer.iter().all(|x| *x == 0.) {
            self.history.clear();
            if self.silent {
                return Ok(None);
            }
            self.silent = true;
            return Ok(Some([0.; 128]));
        }
        self.silent = false;
        let mut values: Vec<_> = buffer[..n]
            .iter()
            .map(|&x| Complex::new(f64::from(x), 0.))
            .collect();
        let fft: Arc<dyn rustfft::Fft<f64>> = self.planner.plan_fft_forward(n);
        fft.process(&mut values);
        self.history.push_back(
            values
                .iter()
                .take(128)
                .map(|x| x.norm() / (n as f64).sqrt())
                .collect(),
        );
        if self.history.len() > 2 {
            self.history.pop_front();
        }
        let mut result = [0.; 128];
        for (i, out) in result.iter_mut().enumerate() {
            for h in i.saturating_sub(1)..(i + 1).min(128) {
                *out += self.history.iter().map(|v| v[h]).sum::<f64>() / self.history.len() as f64;
            }
            *out /= 4.;
        }
        Ok(Some(result))
    }
}
use crate::source::EventSource;
use windows::{
    Win32::{
        Foundation::{HANDLE, PROPERTYKEY},
        Media::Audio::*,
        System::{Com::*, Threading::*},
    },
    core::{PCWSTR, implement},
};
struct OwnedEvent(HANDLE);
// SAFETY: Windows event handles may be used across threads; Drop follows the final Arc.
unsafe impl Send for OwnedEvent {}
// SAFETY: SetEvent and waits are synchronized by the kernel.
unsafe impl Sync for OwnedEvent {}
impl Drop for OwnedEvent {
    fn drop(&mut self) {
        // SAFETY: unique owned event, no outstanding borrowed ownership.
        unsafe {
            let _ = windows::Win32::Foundation::CloseHandle(self.0);
        }
    }
}
#[implement(IMMNotificationClient)]
struct Notification {
    changed: Arc<OwnedEvent>,
}
impl IMMNotificationClient_Impl for Notification_Impl {
    fn OnDeviceStateChanged(&self, _: &PCWSTR, _: DEVICE_STATE) -> windows::core::Result<()> {
        Ok(())
    }
    fn OnDeviceAdded(&self, _: &PCWSTR) -> windows::core::Result<()> {
        Ok(())
    }
    fn OnDeviceRemoved(&self, _: &PCWSTR) -> windows::core::Result<()> {
        Ok(())
    }
    fn OnDefaultDeviceChanged(
        &self,
        flow: EDataFlow,
        _: ERole,
        _: &PCWSTR,
    ) -> windows::core::Result<()> {
        if flow == eRender {
            // SAFETY: owned event remains live through callback registration.
            unsafe {
                SetEvent(self.changed.0)?;
            }
        }
        Ok(())
    }
    fn OnPropertyValueChanged(&self, _: &PCWSTR, _: &PROPERTYKEY) -> windows::core::Result<()> {
        Ok(())
    }
}
pub(crate) struct ComApartment;
impl ComApartment {
    pub(crate) fn new() -> windows::core::Result<Self> {
        // SAFETY: called once on fresh source worker; paired by Drop.
        unsafe {
            CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
        }
        Ok(Self)
    }
}
impl Drop for ComApartment {
    fn drop(&mut self) {
        // SAFETY: matches successful initialization on this same worker.
        unsafe {
            CoUninitialize();
        }
    }
}
fn event() -> windows::core::Result<Arc<OwnedEvent>> {
    // SAFETY: no security attributes/name, auto-reset event owned by returned guard.
    unsafe {
        Ok(Arc::new(OwnedEvent(CreateEventW(
            None, false, false, None,
        )?)))
    }
}
/// The render device with `id`, or the default output when `id` is empty, unknown
/// or gone, as `NAudioVisualizerService.GetDeviceById` falls back.
fn render_device(
    enumerator: &IMMDeviceEnumerator,
    id: Option<&str>,
) -> windows::core::Result<IMMDevice> {
    if let Some(id) = id.filter(|id| !id.is_empty()) {
        let id: Vec<u16> = id.encode_utf16().chain(Some(0)).collect();
        // SAFETY: enumerator is valid; the NUL-terminated ID is scoped to the call.
        if let Ok(device) = unsafe { enumerator.GetDevice(PCWSTR(id.as_ptr())) } {
            return Ok(device);
        }
    }
    // SAFETY: enumerator is valid.
    unsafe { enumerator.GetDefaultAudioEndpoint(eRender, eMultimedia) }
}

pub(crate) fn device_id_string(device: &IMMDevice) -> windows::core::Result<String> {
    // SAFETY: GetId allocates with the COM task allocator; freed immediately after copying.
    unsafe {
        let id = device.GetId()?;
        let text = id.to_string().unwrap_or_default();
        CoTaskMemFree(Some(id.0.cast()));
        Ok(text)
    }
}

type OpenHook = Arc<dyn Fn(&str) + Send + Sync>;
type FindDevice =
    Arc<dyn Fn(&IMMDeviceEnumerator) -> windows::core::Result<IMMDevice> + Send + Sync>;

/// WASAPI loopback, shared mode. Captures only while subscribed and unpaused.
/// Explicit device IDs remain selected across default-device notifications.
/// Without a usable output it reports the error and waits for the next default device.
pub fn source(device_id: Option<String>) -> EventSource<Result<[f64; 128], String>> {
    source_with_hooks(
        Arc::new(move |enumerator| render_device(enumerator, device_id.as_deref())),
        None,
        None,
    )
}

fn step<T>(name: &str, result: windows::core::Result<T>) -> Result<T, String> {
    result.map_err(|e| format!("{name}: {e}"))
}

struct OwnedWaveFormat(*mut WAVEFORMATEX);
impl Drop for OwnedWaveFormat {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: pointer was allocated by COM (`GetMixFormat`/`IsFormatSupported`).
            unsafe {
                CoTaskMemFree(Some(self.0.cast()));
            }
        }
    }
}

/// Inspects a valid `WAVEFORMATEX` returned by WASAPI.
///
/// # Safety
/// `format` must be non-null and point to a complete `WAVEFORMATEX` (and `WAVEFORMATEXTENSIBLE`
/// when `wFormatTag == 65534` and `cbSize >= 22`).
unsafe fn wave_format_info(format: *const WAVEFORMATEX) -> (u16, u32, u16, bool) {
    // SAFETY: caller guarantees `format` points to a complete WASAPI `WAVEFORMATEX`.
    let (channels, rate, bits, tag, cb_size) = unsafe {
        (
            (*format).nChannels,
            (*format).nSamplesPerSec,
            (*format).wBitsPerSample,
            (*format).wFormatTag,
            (*format).cbSize,
        )
    };
    // SAFETY: `cb_size >= 22` guarantees the `WAVEFORMATEXTENSIBLE` tail is present.
    let ieee_float = unsafe {
        if tag == 3 {
            true
        } else if tag == 65534 && cb_size >= 22 {
            let sub = (*format.cast::<WAVEFORMATEXTENSIBLE>()).SubFormat;
            sub == windows::Win32::Media::Multimedia::KSDATAFORMAT_SUBTYPE_IEEE_FLOAT
        } else {
            false
        }
    };
    (channels, rate, bits, ieee_float)
}

fn initialize_loopback(device: &IMMDevice) -> Result<(IAudioClient, u16, u32), String> {
    // SAFETY: device activation returns a COM-owned interface.
    let client: IAudioClient = step("Activate(IAudioClient)", unsafe {
        device.Activate(CLSCTX_ALL, None)
    })?;
    // SAFETY: mix format allocated by COM; freed by `OwnedWaveFormat::drop`.
    let format = OwnedWaveFormat(step("GetMixFormat", unsafe { client.GetMixFormat() })?);
    // SAFETY: `format.0` is a complete `WAVEFORMATEX` from `GetMixFormat`.
    let (channels, rate, bits, ieee_float) = unsafe { wave_format_info(format.0) };
    // SAFETY: valid mix format, shared loopback mode, event-driven capture.
    let initialized = unsafe {
        client.Initialize(
            AUDCLNT_SHAREMODE_SHARED,
            AUDCLNT_STREAMFLAGS_LOOPBACK | AUDCLNT_STREAMFLAGS_EVENTCALLBACK,
            1_000_000,
            0,
            format.0,
            None,
        )
    };
    let (client, channels, rate, bits, ieee_float) = match initialized {
        Ok(()) => (client, channels, rate, bits, ieee_float),
        Err(err) if err.code() == AUDCLNT_E_UNSUPPORTED_FORMAT => {
            // Virtual-surround APOs (such as Nahimic) can hook GetMixFormat to report 7.1 while
            // shared loopback only accepts the endpoint's real mix format. Ask WASAPI for the
            // closest shared format first; if the APO also reports S_OK with no closest format,
            // fall back to stereo IEEE float at the same sample rate.
            let mut closest: *mut WAVEFORMATEX = std::ptr::null_mut();
            // SAFETY: `format.0` is valid; any returned `closest` is owned by `OwnedWaveFormat`.
            let _ = unsafe {
                client.IsFormatSupported(AUDCLNT_SHAREMODE_SHARED, format.0, Some(&mut closest))
            };
            let closest = OwnedWaveFormat(closest);
            // SAFETY: device activation returns a fresh COM-owned `IAudioClient`.
            let retry_client: IAudioClient = step("Activate(IAudioClient retry)", unsafe {
                device.Activate(CLSCTX_ALL, None)
            })?;
            let result = if !closest.0.is_null() {
                // SAFETY: `closest.0` is a complete `WAVEFORMATEX` from `IsFormatSupported`.
                let info = unsafe { wave_format_info(closest.0) };
                // SAFETY: `closest.0` remains alive for the duration of `Initialize`.
                unsafe {
                    retry_client.Initialize(
                        AUDCLNT_SHAREMODE_SHARED,
                        AUDCLNT_STREAMFLAGS_LOOPBACK | AUDCLNT_STREAMFLAGS_EVENTCALLBACK,
                        1_000_000,
                        0,
                        closest.0,
                        None,
                    )
                }
                .map(|()| info)
            } else {
                let stereo = WAVEFORMATEX {
                    wFormatTag: 3, // WAVE_FORMAT_IEEE_FLOAT
                    nChannels: 2,
                    nSamplesPerSec: rate,
                    nAvgBytesPerSec: rate.saturating_mul(8),
                    nBlockAlign: 8,
                    wBitsPerSample: 32,
                    cbSize: 0,
                };
                // SAFETY: `stereo` is a valid stack `WAVEFORMATEX` for `Initialize`.
                unsafe {
                    retry_client.Initialize(
                        AUDCLNT_SHAREMODE_SHARED,
                        AUDCLNT_STREAMFLAGS_LOOPBACK | AUDCLNT_STREAMFLAGS_EVENTCALLBACK,
                        1_000_000,
                        0,
                        &stereo,
                        None,
                    )
                }
                .map(|()| (2u16, rate, 32u16, true))
            };
            let (ch, rt, bt, flt) = step("Initialize(fallback)", result)?;
            (retry_client, ch, rt, bt, flt)
        }
        Err(err) => return Err(format!("Initialize: {err}")),
    };
    if bits != 32 || !ieee_float || channels == 0 || rate < 10240 {
        return Err(format!(
            "unsupported mix format: bits={bits} ieee_float={ieee_float} channels={channels} rate={rate}"
        ));
    }
    Ok((client, channels, rate))
}

fn source_with_hooks(
    find_device: FindDevice,
    restart_event: Option<Arc<OwnedEvent>>,
    on_open: Option<OpenHook>,
) -> EventSource<Result<[f64; 128], String>> {
    EventSource::new(move |stop, emit| {
        let result = (|| -> Result<(), String> {
            let _apartment = step("CoInitializeEx", ComApartment::new())?;
            let done = step("CreateEvent(done)", event())?;
            let changed = match restart_event.as_ref() {
                Some(existing) => existing.clone(),
                None => step("CreateEvent(changed)", event())?,
            };
            let ready = step("CreateEvent(ready)", event())?;
            // SAFETY: COM apartment is initialized, MMDeviceEnumerator is an in-process COM class.
            let enumerator: IMMDeviceEnumerator =
                step("CoCreateInstance(MMDeviceEnumerator)", unsafe {
                    CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
                })?;
            let notification: IMMNotificationClient = Notification {
                changed: changed.clone(),
            }
            .into();
            // SAFETY: callback interface remains alive until unregistered below.
            step("RegisterEndpointNotificationCallback", unsafe {
                enumerator.RegisterEndpointNotificationCallback(&notification)
            })?;
            let done_thread = done.clone();
            let _stopper = crate::source::StopBridge::new(stop, move || {
                // SAFETY: Arc owns the event until this call completes.
                unsafe {
                    let _ = SetEvent(done_thread.0);
                }
            });
            let mut dsp = Spectrum::default();
            // Captures until the output changes (true) or the source stops (false).
            let mut capture = || -> Result<bool, String> {
                let device = step("render_device", find_device(&enumerator))?;
                let opened_id = on_open
                    .as_ref()
                    .map(|_| step("GetId", device_id_string(&device)))
                    .transpose()?;
                let (client, channels, rate) = initialize_loopback(&device)?;
                // SAFETY: initialized client accepts owned event; capture service lives until client stop.
                let capture: IAudioCaptureClient = unsafe {
                    step("SetEventHandle", client.SetEventHandle(ready.0))?;
                    step("GetService(IAudioCaptureClient)", client.GetService())?
                };
                // SAFETY: client has been initialized and event configured.
                step("Start", unsafe { client.Start() })?;
                if let (Some(hook), Some(id)) = (on_open.as_ref(), opened_id.as_deref()) {
                    hook(id);
                }
                let frames = (rate as usize / 10) * channels as usize;
                let mut buffer = vec![0f32; frames];
                let mut offset = 0;
                let mut quit = false;
                let running = (|| -> Result<(), String> {
                    loop {
                        // A timeout emits one silence frame if the endpoint stops producing packets.
                        // SAFETY: all three event handles stay alive during the wait.
                        let wait = unsafe {
                            WaitForMultipleObjects(&[done.0, changed.0, ready.0], false, 100)
                        }
                        .0;
                        if wait == 0 {
                            quit = true;
                            break;
                        }
                        if wait == 1 {
                            break;
                        }
                        if wait == 258 {
                            if let Some(z) = dsp.process(&vec![0.; frames])? {
                                emit(Ok(z));
                            }
                            continue;
                        }
                        if wait != 2 {
                            return Err(format!(
                                "WaitForMultipleObjects: {}",
                                windows::core::Error::from_thread()
                            ));
                        }
                        // SAFETY: capture interface valid; each successful buffer acquisition is released below.
                        unsafe {
                            while step("GetNextPacketSize", capture.GetNextPacketSize())? > 0 {
                                let (mut data, mut count, mut flags) = (std::ptr::null_mut(), 0, 0);
                                step(
                                    "GetBuffer",
                                    capture
                                        .GetBuffer(&mut data, &mut count, &mut flags, None, None),
                                )?;
                                for i in 0..count as usize * channels as usize {
                                    buffer[offset] =
                                        if flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 {
                                            0.
                                        } else {
                                            *data.cast::<f32>().add(i)
                                        };
                                    offset += 1;
                                    if offset == frames / 2 {
                                        match dsp.process(&buffer) {
                                            Ok(Some(v)) => emit(Ok(v)),
                                            Ok(None) => {}
                                            Err(e) => emit(Err(e)),
                                        }
                                        offset = 0;
                                    }
                                }
                                step("ReleaseBuffer", capture.ReleaseBuffer(count))?;
                            }
                        }
                    }
                    Ok(())
                })();
                // SAFETY: started client is stopped before its interfaces are released, including on error.
                unsafe {
                    let _ = client.Stop();
                }
                running?;
                Ok(!quit)
            };
            loop {
                match capture() {
                    Ok(true) => {}
                    Ok(false) => break,
                    Err(error) => {
                        emit(Err(error));
                        // Upstream opens a new capture at the next device change.
                        // SAFETY: both event handles stay alive during the wait.
                        let wait = unsafe {
                            WaitForMultipleObjects(&[done.0, changed.0], false, INFINITE)
                        };
                        if wait.0 != 1 {
                            break;
                        }
                    }
                }
            }
            // SAFETY: enumerator and notification remain alive until unregister returns.
            unsafe {
                let _ = enumerator.UnregisterEndpointNotificationCallback(&notification);
            }
            Ok(())
        })();
        if let Err(e) = result {
            emit(Err(e));
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn constant_reference() {
        // 2048 floats: 1024 samples, so a constant 1 gives 1024 / sqrt(1024) = 32
        // in bin 0, and the two-bin sum divided by four gives 8.
        let mut s = Spectrum::default();
        let r = s.process(&vec![1.; 2048]).unwrap().unwrap();
        assert!((r[0] - 8.).abs() < 1e-10);
        assert!((r[1] - 8.).abs() < 1e-10);
        assert!(r[2..].iter().all(|x| x.abs() < 1e-10));
    }
    #[test]
    fn temporal_smoothing_reference() {
        let mut s = Spectrum::default();
        s.process(&vec![1.; 2048]).unwrap();
        let r = s.process(&vec![3.; 2048]).unwrap().unwrap();
        assert!((r[0] - 16.).abs() < 1e-10);
        assert!((r[1] - 16.).abs() < 1e-10);
    }
    /// The capture buffer `generate-spectrum.ps1` feeds to upstream.
    fn capture_buffer(frame: usize) -> Vec<f32> {
        (0..4096)
            .map(|i| (((i * 17 * frame + i * i) % 31) as f32 - 15.) / 16.)
            .collect()
    }
    #[test]
    // AV-02: the fixture was written by upstream's own NAudioVisualizerService.
    fn matches_upstream_output() {
        let fixture = include_str!("../tests/fixtures/spectrum-upstream-2.2.1.0.txt");
        let mut s = Spectrum::default();
        let mut frames = 0;
        for (i, line) in fixture.lines().enumerate() {
            let expected: Vec<f64> = line.split(' ').map(|v| v.parse().unwrap()).collect();
            assert_eq!(expected.len(), 128);
            let actual = s.process(&capture_buffer(i + 1)).unwrap().unwrap();
            for (bin, (a, e)) in actual.iter().zip(&expected).enumerate() {
                assert!(
                    (a - e).abs() <= 1e-9 * e.abs().max(1.),
                    "frame {i} bin {bin}: {a} instead of {e}"
                );
            }
            frames += 1;
        }
        assert_eq!(frames, 3);
    }
    #[test]
    // AV-04, AUD-06: a chosen device is used; an empty or unknown id means the default.
    // Reads device ids only; nothing is captured or played.
    fn device_selection_falls_back_to_the_default() {
        let _apartment = ComApartment::new().unwrap();
        // SAFETY: COM is initialized on this thread; ids are freed after copying.
        unsafe {
            let enumerator: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).unwrap();
            let id_of = |device: IMMDevice| {
                let id = device.GetId().unwrap();
                let text = id.to_string().unwrap();
                CoTaskMemFree(Some(id.0.cast()));
                text
            };
            let default_device = match enumerator.GetDefaultAudioEndpoint(eRender, eMultimedia) {
                Ok(device) => device,
                Err(err)
                    if err.code() == windows::Win32::Foundation::ERROR_NOT_FOUND.to_hresult() =>
                {
                    // Headless CI runners have no audio output endpoints; verify fallback
                    // reports an error cleanly rather than panicking when none exist.
                    let devices = enumerator
                        .EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)
                        .unwrap();
                    assert_eq!(devices.GetCount().unwrap(), 0);
                    assert!(render_device(&enumerator, None).is_err());
                    return;
                }
                Err(err) => panic!("this test needs an audio output device: {err:?}"),
            };
            let default = id_of(default_device);
            for bogus in [None, Some(""), Some("{0.0.0.00000000}.{bogus}")] {
                assert_eq!(id_of(render_device(&enumerator, bogus).unwrap()), default);
            }
            let devices = enumerator
                .EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)
                .unwrap();
            for i in 0..devices.GetCount().unwrap() {
                let id = id_of(devices.Item(i).unwrap());
                assert_eq!(id_of(render_device(&enumerator, Some(&id)).unwrap()), id);
            }
        }
    }
    #[test]
    fn sine_reference() {
        let n = 512;
        let mut b = vec![0.; n * 2];
        for (i, v) in b[..n].iter_mut().enumerate() {
            *v = (std::f64::consts::TAU * 20. * i as f64 / n as f64).sin() as f32;
        }
        let r = Spectrum::default().process(&b).unwrap().unwrap();
        let expected = (n as f64).sqrt() / 8.;
        assert!((r[20] - expected).abs() < 1e-6);
        assert!((r[21] - expected).abs() < 1e-6);
        assert!(r[19].abs() < 1e-6);
    }
    #[test]
    fn direct_dft_reference() {
        let n = 640;
        let b: Vec<_> = (0..n * 2)
            .map(|i| ((i * 17 % 31) as f32 - 15.) / 16.)
            .collect();
        let r = Spectrum::default().process(&b).unwrap().unwrap();
        let bins: Vec<f64> = (0..128)
            .map(|k| {
                let (mut re, mut im) = (0., 0.);
                for (j, x) in b[..n].iter().enumerate() {
                    let angle = std::f64::consts::TAU * (j * k) as f64 / n as f64;
                    re += f64::from(*x) * angle.cos();
                    im += f64::from(*x) * angle.sin();
                }
                (re * re + im * im).sqrt() / (n as f64).sqrt()
            })
            .collect();
        for i in 0usize..128 {
            let expected = bins[i.saturating_sub(1)..(i + 1).min(128)]
                .iter()
                .sum::<f64>()
                / 4.;
            assert!((r[i] - expected).abs() < 1e-10);
        }
    }
    #[test]
    fn silence_and_restart() {
        let mut s = Spectrum::default();
        assert!(s.process(&vec![0.; 2048]).unwrap().is_some());
        assert!(s.process(&vec![0.; 2048]).unwrap().is_none());
        assert!(s.process(&vec![1.; 2048]).unwrap().is_some());
        assert!(
            s.process(&vec![0.; 2048])
                .unwrap()
                .unwrap()
                .iter()
                .all(|x| *x == 0.)
        );
    }

    #[test]
    // AV-03: default-device notifications signal a capture restart for render devices only.
    fn default_device_notification_signals_render_changes_only() {
        let changed = event().unwrap();
        let notification: IMMNotificationClient = Notification {
            changed: changed.clone(),
        }
        .into();
        // SAFETY: calls the local COM implementation and polls our owned event handle.
        unsafe {
            notification
                .OnDefaultDeviceChanged(eCapture, eMultimedia, PCWSTR::null())
                .unwrap();
            assert_eq!(WaitForSingleObject(changed.0, 0).0, 258);
            notification
                .OnDefaultDeviceChanged(eRender, eMultimedia, PCWSTR::null())
                .unwrap();
            assert_eq!(WaitForSingleObject(changed.0, 0).0, 0);
        }
    }

    #[test]
    // AV-03: without an output the worker reports it and tries again at each device change,
    // and only then. Needs no audio device.
    fn failed_capture_is_opened_again_at_the_next_device_change() {
        let changed = event().unwrap();
        let source = source_with_hooks(
            Arc::new(|_| Err(windows::Win32::Foundation::ERROR_NOT_FOUND.into())),
            Some(changed.clone()),
            None,
        );
        let sub = source.subscribe();
        for attempt in 1..=3 {
            let report = sub
                .receiver
                .recv_timeout(std::time::Duration::from_secs(5))
                .unwrap_or_else(|error| panic!("attempt {attempt}: {error}"));
            assert!(report.unwrap_err().starts_with("render_device:"));
            assert!(
                sub.receiver
                    .recv_timeout(std::time::Duration::from_millis(150))
                    .is_err(),
                "tried again without a device change"
            );
            // SAFETY: our own live event handle.
            unsafe { SetEvent(changed.0) }.unwrap();
        }
        // Dropping joins the worker, which must also stop while it waits.
        drop(sub);
    }

    #[test]
    #[ignore = "opens a loopback capture on the real default audio output device (plays and changes nothing)"]
    // AV-03: the notification restarts the live loopback capture on the default render device.
    fn default_device_change_restarts_capture() {
        let changed = event().unwrap();
        let notification: IMMNotificationClient = Notification {
            changed: changed.clone(),
        }
        .into();

        let (opened_tx, opened_rx) = std::sync::mpsc::channel();
        let source = source_with_hooks(
            Arc::new(|enumerator| render_device(enumerator, None)),
            Some(changed),
            Some(Arc::new(move |id| {
                let _ = opened_tx.send(id.to_owned());
            })),
        );
        let sub = source.subscribe();
        let first_id = opened_rx
            .recv_timeout(std::time::Duration::from_secs(5))
            .expect("initial loopback capture did not open");
        assert!(!first_id.is_empty());

        // Trigger the exact notification callback wired to the live loopback worker.
        // SAFETY: invokes the local IMMNotificationClient implementation with a null device id.
        unsafe {
            notification
                .OnDefaultDeviceChanged(eRender, eMultimedia, PCWSTR::null())
                .unwrap();
        }
        let second_id = opened_rx
            .recv_timeout(std::time::Duration::from_secs(5))
            .unwrap_or_else(|err| {
                let mut seen = Vec::new();
                while let Ok(item) = sub.receiver.try_recv() {
                    seen.push(item.map(|_| "frame"));
                }
                panic!(
                    "default-device notification did not restart loopback capture: {err}; received={seen:?}"
                );
            });
        assert_eq!(second_id, first_id);

        // Capture stays healthy after restart.
        let frame = sub
            .receiver
            .recv_timeout(std::time::Duration::from_secs(5))
            .expect("no audio frame received")
            .expect("loopback capture failed");
        assert_eq!(frame.len(), 128);
        drop(sub);
    }
}
