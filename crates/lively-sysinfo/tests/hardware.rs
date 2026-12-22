//! Reads real counters. The opt-in GPU test supplies a bounded offscreen load.
#![cfg(windows)]

#[path = "fixtures/offscreen.rs"]
mod offscreen;

use lively_sysinfo::HardwareSampler;
use std::sync::mpsc;
use std::time::{Duration, Instant};
use windows::Win32::{
    NetworkManagement::IpHelper::*,
    System::{Performance::*, SystemInformation::*},
};
use windows::core::w;

#[test]
// HW-01: about one sample a second, CPU as a percentage.
fn samples_arrive_about_once_a_second_with_cpu_in_percent() {
    let source = HardwareSampler::source();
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
// HW-05: the names are those of Windows' first processor and first video controller.
fn device_names_match_windows() {
    let sample = HardwareSampler::new().unwrap().sample().unwrap();
    let output = std::process::Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command"])
        .arg(
            r"[Console]::OutputEncoding = [Text.Encoding]::UTF8
            (Get-ItemProperty HKLM:\HARDWARE\DESCRIPTION\System\CentralProcessor\0).ProcessorNameString
            @(Get-CimInstance Win32_VideoController)[0].Name",
        )
        .output()
        .unwrap();
    let output = String::from_utf8(output.stdout).unwrap();
    let names: Vec<_> = output.lines().map(str::trim).collect();
    assert_eq!(names.len(), 2, "{output}");
    assert!(!names[0].is_empty() && !names[1].is_empty(), "{output}");
    assert_eq!(sample.name_cpu.as_deref().map(str::trim), Some(names[0]));
    assert_eq!(sample.name_gpu.as_deref().map(str::trim), Some(names[1]));
}

#[test]
// HW-03: available memory in MB and installed memory in MB.
fn memory_matches_windows() {
    let mut sampler = HardwareSampler::new().unwrap();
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
    let mut sampler = HardwareSampler::new().unwrap();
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

struct NetworkPdhReference {
    query: PDH_HQUERY,
    down: PDH_HCOUNTER,
    up: PDH_HCOUNTER,
}

impl NetworkPdhReference {
    fn start(interface: &str) -> Self {
        let wide = |s: &str| s.encode_utf16().chain(Some(0)).collect::<Vec<u16>>();
        let mut query = PDH_HQUERY::default();
        let mut down = PDH_HCOUNTER::default();
        let mut up = PDH_HCOUNTER::default();
        // SAFETY: writable outputs and NUL-terminated counter paths; owned until Drop.
        unsafe {
            assert_eq!(PdhOpenQueryW(None, 0, &mut query), 0);
            let down_path = wide(&format!(
                r"\Network Interface({interface})\Bytes Received/sec"
            ));
            let up_path = wide(&format!(r"\Network Interface({interface})\Bytes Sent/sec"));
            assert_eq!(
                PdhAddEnglishCounterW(
                    query,
                    windows::core::PCWSTR(down_path.as_ptr()),
                    0,
                    &mut down
                ),
                0
            );
            assert_eq!(
                PdhAddEnglishCounterW(query, windows::core::PCWSTR(up_path.as_ptr()), 0, &mut up),
                0
            );
            assert_eq!(PdhCollectQueryData(query), 0);
        }
        Self { query, down, up }
    }

    fn read(&self) -> (f64, f64) {
        let mut down = PDH_FMT_COUNTERVALUE::default();
        let mut up = PDH_FMT_COUNTERVALUE::default();
        // SAFETY: query and counter handles remain owned by `self`.
        unsafe {
            assert_eq!(PdhCollectQueryData(self.query), 0);
            assert_eq!(
                PdhGetFormattedCounterValue(self.down, PDH_FMT_DOUBLE, None, &mut down),
                0
            );
            assert_eq!(
                PdhGetFormattedCounterValue(self.up, PDH_FMT_DOUBLE, None, &mut up),
                0
            );
            (down.Anonymous.doubleValue, up.Anonymous.doubleValue)
        }
    }
}

impl Drop for NetworkPdhReference {
    fn drop(&mut self) {
        // SAFETY: sole owner of `self.query`.
        unsafe {
            PdhCloseQuery(self.query);
        }
    }
}

#[test]
// HW-04: NameNetCard is the card Windows sends internet traffic through, and rates are bytes/sec.
fn network_card_carries_the_route_and_reads_pdh_rates() {
    let mut sampler = HardwareSampler::new().unwrap();
    let initial = sampler.sample().unwrap();
    let mut index = 0;
    // SAFETY: writable outputs that outlive the calls. No packet is sent.
    let expected = unsafe {
        (GetBestInterface(u32::from_ne_bytes([1, 1, 1, 1]), &mut index) == 0).then(|| {
            let mut card = MIB_IF_ROW2 {
                InterfaceIndex: index,
                ..Default::default()
            };
            GetIfEntry2(&mut card).ok().unwrap();
            let name = String::from_utf16_lossy(&card.Description);
            name.trim_end_matches('\0').to_owned()
        })
    };
    if let Some(expected) = expected {
        let letters = |name: &str| name.replace(|c: char| !c.is_alphanumeric(), "");
        let card = initial.name_net_card.as_deref().unwrap();
        assert_eq!(letters(card), letters(&expected));
    }

    if let Some(card) = initial.name_net_card.as_deref() {
        let reference = NetworkPdhReference::start(card);
        std::thread::sleep(Duration::from_secs(1));
        let (ref_down, ref_up) = reference.read();
        let sample = sampler.sample().unwrap();
        assert!(sample.current_net_down.is_finite() && sample.current_net_down >= 0.0);
        assert!(sample.current_net_up.is_finite() && sample.current_net_up >= 0.0);
        // On an idle adapter both are 0; on an active adapter allow sampling-window skew.
        let down_tol = (ref_down * 0.35).max(4096.0);
        let up_tol = (ref_up * 0.35).max(4096.0);
        assert!(
            (sample.current_net_down - ref_down).abs() <= down_tol,
            "down {} vs reference {ref_down} on {card}",
            sample.current_net_down
        );
        assert!(
            (sample.current_net_up - ref_up).abs() <= up_tol,
            "up {} vs reference {ref_up} on {card}",
            sample.current_net_up
        );
    }
}

#[test]
#[ignore = "requires an active internet route to generate NIC traffic"]
// HW-04: download while sampling and compare byte/sec rates against PDH and GetIfEntry2.
fn active_network_download_matches_byte_rates() {
    use std::io::{Read, Write};
    use std::net::{TcpStream, ToSocketAddrs};

    let mut sampler = HardwareSampler::new().unwrap();
    let card = sampler
        .sample()
        .unwrap()
        .name_net_card
        .expect("active default-route network interface required");
    let reference = NetworkPdhReference::start(&card);

    let addr = ("speed.cloudflare.com", 80u16)
        .to_socket_addrs()
        .expect("resolve download host")
        .next()
        .expect("no address resolved");
    let started = Instant::now();
    sampler.sample().unwrap();
    let _ = reference.read();

    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_secs(5)).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .unwrap();
    stream
        .write_all(
            b"GET /__down?bytes=262144 HTTP/1.1\r\nHost: speed.cloudflare.com\r\nConnection: close\r\n\r\n",
        )
        .unwrap();
    let mut downloaded = 0usize;
    let mut buf = [0u8; 16384];
    loop {
        let n = stream.read(&mut buf).unwrap();
        if n == 0 {
            break;
        }
        downloaded += n;
    }
    if started.elapsed() < Duration::from_secs(1) {
        std::thread::sleep(Duration::from_secs(1) - started.elapsed());
    }
    let elapsed = started.elapsed().as_secs_f64();
    let sample = sampler.sample().unwrap();
    let (ref_down, ref_up) = reference.read();

    eprintln!(
        "HW-04 card={card} downloaded={downloaded}B elapsed={elapsed:.2}s sample=({:.1}, {:.1}) pdh=({ref_down:.1}, {ref_up:.1})",
        sample.current_net_down, sample.current_net_up
    );
    assert!(downloaded >= 200_000, "download too small: {downloaded}");
    assert!(
        sample.current_net_down >= 50_000.0,
        "expected active download rate, got {}",
        sample.current_net_down
    );
    let pdh_tol = (ref_down * 0.25).max(8192.0);
    assert!(
        (sample.current_net_down - ref_down).abs() <= pdh_tol,
        "sample down {:.1} differed from PDH {:.1}",
        sample.current_net_down,
        ref_down
    );
}
