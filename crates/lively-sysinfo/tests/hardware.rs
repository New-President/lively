//! Reads real counters. The opt-in GPU test supplies a bounded offscreen load.
#![cfg(windows)]

#[path = "fixtures/offscreen.rs"]
mod offscreen;

use lively_sysinfo::{HardwareSampler, NetworkSelection};
use std::sync::mpsc;
use std::time::{Duration, Instant};
use windows::Win32::System::{Performance::*, SystemInformation::*};
use windows::core::w;

#[test]
// HW-01: about one sample a second, CPU as a percentage.
fn samples_arrive_about_once_a_second_with_cpu_in_percent() {
    let source = HardwareSampler::source(NetworkSelection::DefaultRoute);
    let (send, receive) = mpsc::channel();
    // Timestamp on the source worker so delayed receiver scheduling cannot
    // compress the apparent gap between two independently published samples.
    let _subscription = source.subscribe_with(move |sample| {
        let cpu = sample
            .as_ref()
            .map(|sample| sample.current_cpu)
            .map_err(Clone::clone);
        let _ = send.send((Instant::now(), cpu));
    });
    let mut times = Vec::new();
    for _ in 0..3 {
        let (time, cpu) = receive
            .recv_timeout(Duration::from_secs(30))
            .expect("no sample");
        let cpu = cpu.expect("sampling failed");
        times.push(time);
        assert!((0.0..=100.0).contains(&cpu), "cpu {cpu}");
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

#[derive(Debug, Default)]
struct ReferenceLoad {
    total_3d: f64,
    fixture_3d: f64,
    active_3d_instances: usize,
}

impl Reference {
    fn start() -> Self {
        let mut query = PDH_HQUERY::default();
        // SAFETY: writable outputs and static NUL-terminated paths.
        unsafe {
            assert_eq!(PdhOpenQueryW(None, 0, &mut query), 0);
            let mut reference = Self {
                query,
                counter: PDH_HCOUNTER::default(),
            };
            assert_eq!(
                PdhAddEnglishCounterW(
                    reference.query,
                    w!("\\GPU Engine(*)\\Utilization Percentage"),
                    0,
                    &mut reference.counter
                ),
                0
            );
            assert_eq!(PdhCollectQueryData(reference.query), 0);
            reference
        }
    }
    fn read(&self) -> ReferenceLoad {
        let (mut bytes, mut count) = (0, 0);
        const PDH_FMT_NOCAP100: u32 = 0x8000;
        let format = PDH_FMT(PDH_FMT_DOUBLE.0 | PDH_FMT_NOCAP100);
        let fixture_prefix = format!("pid_{}_", std::process::id());
        // SAFETY: the first call asks for the size; the second gets a buffer that
        // large, aligned for the items, and the names point into it.
        unsafe {
            assert_eq!(PdhCollectQueryData(self.query), 0);
            assert_eq!(
                PdhGetFormattedCounterArrayW(self.counter, format, &mut bytes, &mut count, None),
                PDH_MORE_DATA
            );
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
            let mut result = ReferenceLoad::default();
            for item in std::slice::from_raw_parts(items, count as usize) {
                if item.FmtValue.CStatus > 1 {
                    continue;
                }
                let name = item.szName.to_string().unwrap();
                if name.ends_with("engtype_3D") {
                    let value = item.FmtValue.Anonymous.doubleValue;
                    result.total_3d += value;
                    result.active_3d_instances += usize::from(value > 0.0);
                    if name.starts_with(&fixture_prefix) {
                        result.fixture_3d += value;
                    }
                }
            }
            result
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
#[ignore = "requires a hardware D3D11 device and briefly runs offscreen GPU work"]
// HW-02: compare steady active samples against a separate PDH wildcard query.
fn active_gpu_load_matches_the_wildcard_query() {
    let mut sampler = HardwareSampler::new(NetworkSelection::DefaultRoute).unwrap();
    let load = offscreen::Offscreen::new();
    load.draw_for(Duration::from_secs(1));
    let reference = Reference::start();
    sampler.sample().unwrap();
    let mut seen = Vec::new();
    for _ in 0..3 {
        load.draw_for(Duration::from_secs(1));
        let expected = reference.read();
        let actual = sampler.sample().unwrap().current_gpu_3d;
        eprintln!("production_3d={actual:.4} reference={expected:?}");
        seen.push((actual, expected));
    }
    for (actual, expected) in seen {
        assert!(
            expected.fixture_3d >= 1.0,
            "the offscreen workload did not produce enough sustained hardware 3D activity"
        );
        let tolerance = (0.5 + expected.total_3d * 0.15).min(expected.total_3d / 2.0);
        assert!(
            (actual - expected.total_3d).abs() <= tolerance,
            "GPU sum differed by more than {tolerance:.4} percentage points"
        );
    }
}
