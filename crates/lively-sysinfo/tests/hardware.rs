//! Reads real counters; nothing on the machine is changed.
#![cfg(windows)]
use lively_sysinfo::{HardwareSampler, NetworkSelection};
use std::time::{Duration, Instant};
use windows::Win32::System::{Performance::*, SystemInformation::*};
use windows::core::w;

#[test]
// HW-01: about one sample a second, CPU as a percentage.
fn samples_arrive_about_once_a_second_with_cpu_in_percent() {
    let source = HardwareSampler::source(NetworkSelection::DefaultRoute);
    let subscription = source.subscribe();
    let mut times = Vec::new();
    for _ in 0..3 {
        let sample = subscription
            .receiver
            .recv_timeout(Duration::from_secs(30))
            .expect("no sample")
            .expect("sampling failed");
        times.push(Instant::now());
        assert!(
            (0.0..=100.0).contains(&sample.current_cpu),
            "cpu {}",
            sample.current_cpu
        );
    }
    for pair in times.windows(2) {
        let gap = pair[1] - pair[0];
        assert!(
            (Duration::from_millis(700)..Duration::from_millis(1800)).contains(&gap),
            "{gap:?}"
        );
    }
}

#[test]
// HW-03: available memory in MB and installed memory in MB.
fn memory_matches_windows() {
    let mut sampler = HardwareSampler::new(NetworkSelection::DefaultRoute).unwrap();
    let mut status = MEMORYSTATUSEX {
        dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    let mut installed_kb = 0;
    // SAFETY: both outputs are writable and the structure states its size.
    unsafe {
        GlobalMemoryStatusEx(&mut status).unwrap();
        GetPhysicallyInstalledSystemMemory(&mut installed_kb).unwrap();
    }
    let sample = sampler.sample().unwrap();
    assert_eq!(sample.total_ram, installed_kb / 1024);
    let available = (status.ullAvailPhys / 1_048_576) as f64;
    // Other programs allocate between the two readings.
    assert!(
        (sample.current_ram_avail - available).abs() < sample.total_ram as f64 * 0.05,
        "{} against {available}",
        sample.current_ram_avail
    );
}

/// The sum of every `engtype_3D` instance of the wildcard counter, read with a
/// query of the test's own.
struct Reference {
    query: PDH_HQUERY,
    counter: PDH_HCOUNTER,
}
impl Reference {
    fn start() -> Self {
        let mut query = PDH_HQUERY::default();
        let mut counter = PDH_HCOUNTER::default();
        // SAFETY: writable outputs and static NUL-terminated paths.
        unsafe {
            assert_eq!(PdhOpenQueryW(None, 0, &mut query), 0);
            assert_eq!(
                PdhAddEnglishCounterW(
                    query,
                    w!("\\GPU Engine(*)\\Utilization Percentage"),
                    0,
                    &mut counter
                ),
                0
            );
            assert_eq!(PdhCollectQueryData(query), 0);
        }
        Self { query, counter }
    }
    fn sum(&self) -> f64 {
        let (mut bytes, mut count) = (0, 0);
        let format = PDH_FMT(PDH_FMT_DOUBLE.0 | 0x8000); // no cap at 100
        // SAFETY: the first call asks for the size; the second gets a buffer that
        // large, aligned for the items, and the names point into it.
        unsafe {
            assert_eq!(PdhCollectQueryData(self.query), 0);
            PdhGetFormattedCounterArrayW(self.counter, format, &mut bytes, &mut count, None);
            let mut buffer = vec![0u64; (bytes as usize).div_ceil(8)];
            let items = buffer.as_mut_ptr().cast::<PDH_FMT_COUNTERVALUE_ITEM_W>();
            assert_eq!(
                PdhGetFormattedCounterArrayW(
                    self.counter,
                    format,
                    &mut bytes,
                    &mut count,
                    Some(items)
                ),
                0
            );
            std::slice::from_raw_parts(items, count as usize)
                .iter()
                .filter(|item| item.FmtValue.CStatus <= 1)
                .filter(|item| item.szName.to_string().unwrap().ends_with("engtype_3D"))
                .map(|item| item.FmtValue.Anonymous.doubleValue)
                .sum()
        }
    }
}
impl Drop for Reference {
    fn drop(&mut self) {
        // SAFETY: the query is owned by this value.
        unsafe {
            PdhCloseQuery(self.query);
        }
    }
}

#[test]
// HW-02: compare with the PDH wildcard query over the same second.
fn gpu_load_matches_the_wildcard_query() {
    let mut sampler = HardwareSampler::new(NetworkSelection::DefaultRoute).unwrap();
    let mut seen = Vec::new();
    // Load changes between the two reads; one close second out of five is enough.
    for _ in 0..5 {
        sampler.sample().unwrap();
        let reference = Reference::start();
        std::thread::sleep(Duration::from_secs(1));
        let expected = reference.sum();
        let actual = sampler.sample().unwrap().current_gpu_3d;
        if (actual - expected).abs() <= 2.0 + expected * 0.2 {
            return;
        }
        seen.push((actual, expected));
    }
    panic!("GPU load never matched: {seen:?}");
}
