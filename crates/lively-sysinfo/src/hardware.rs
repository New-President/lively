use crate::Source;
use serde::{Deserialize, Serialize};
use std::time::Duration;
mod metadata;
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct HardwareUsage {
    pub name_cpu: Option<String>,
    pub name_gpu: Option<String>,
    pub name_net_card: Option<String>,
    pub current_cpu: f64,
    #[serde(rename = "CurrentGpu3D")]
    pub current_gpu_3d: f64,
    pub current_ram_avail: f64,
    pub current_net_down: f64,
    pub current_net_up: f64,
    pub total_ram: u64,
}
#[repr(C)]
#[derive(Default, Clone, Copy)]
struct FileTime {
    low: u32,
    high: u32,
}
impl FileTime {
    fn ticks(self) -> u64 {
        (u64::from(self.high) << 32) | u64::from(self.low)
    }
}
#[repr(C)]
#[derive(Default)]
struct Memory {
    length: u32,
    load: u32,
    total: u64,
    avail: u64,
    page: u64,
    avail_page: u64,
    virt: u64,
    avail_virt: u64,
    ext: u64,
}
#[repr(C)]
struct Value {
    status: u32,
    value: f64,
}
#[repr(C)]
struct Item {
    name: *const u16,
    value: Value,
}
#[link(name = "pdh")]
unsafe extern "system" {
    fn PdhOpenQueryW(source: *const u16, user: usize, query: *mut isize) -> u32;
    fn PdhAddEnglishCounterW(
        query: isize,
        path: *const u16,
        user: usize,
        counter: *mut isize,
    ) -> u32;
    fn PdhCollectQueryData(query: isize) -> u32;
    fn PdhGetFormattedCounterArrayW(
        counter: isize,
        format: u32,
        bytes: *mut u32,
        count: *mut u32,
        items: *mut Item,
    ) -> u32;
    fn PdhGetFormattedCounterValue(
        counter: isize,
        format: u32,
        kind: *mut u32,
        value: *mut Value,
    ) -> u32;
    fn PdhCloseQuery(query: isize) -> u32;
}
const HKEY_PERFORMANCE_DATA: isize = 0x8000_0004_u32 as i32 as isize;
#[link(name = "advapi32")]
unsafe extern "system" {
    fn RegCloseKey(key: isize) -> i32;
}
#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetSystemTimes(idle: *mut FileTime, kernel: *mut FileTime, user: *mut FileTime) -> i32;
    fn GlobalMemoryStatusEx(memory: *mut Memory) -> i32;
    fn GetPhysicallyInstalledSystemMemory(kb: *mut u64) -> i32;
}
fn check(status: u32) -> Result<(), String> {
    if status == 0 {
        Ok(())
    } else {
        Err(format!("PDH status 0x{status:08x}"))
    }
}
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}
/// Owned persistent PDH query. A wildcard is retained across collections.
struct Query {
    handle: isize,
    gpu: isize,
    down: isize,
    up: isize,
    buffer: Vec<u64>,
}
impl Query {
    fn new(network: Option<&str>) -> Result<Self, String> {
        let mut q = Self {
            handle: 0,
            gpu: 0,
            down: 0,
            up: 0,
            buffer: vec![],
        };
        // SAFETY: all output pointers reference live, aligned storage; strings are NUL terminated.
        unsafe {
            check(PdhOpenQueryW(std::ptr::null(), 0, &mut q.handle))?;
            // Headless VMs (e.g. CI runners without WDDM GPU counters) may not expose
            // `\GPU Engine(*)`; keep CPU, memory, and network sampling working when absent.
            if PdhAddEnglishCounterW(
                q.handle,
                wide(r"\GPU Engine(*)\Utilization Percentage").as_ptr(),
                0,
                &mut q.gpu,
            ) != 0
            {
                q.gpu = 0;
            }
            if let Some(n) = network {
                for (name, counter) in [
                    ("Bytes Received/sec", &mut q.down),
                    ("Bytes Sent/sec", &mut q.up),
                ] {
                    let path = wide(&format!(r"\Network Interface({n})\{name}"));
                    if PdhAddEnglishCounterW(q.handle, path.as_ptr(), 0, counter) != 0 {
                        *counter = 0;
                    }
                }
            }
            if q.gpu != 0 || q.down != 0 || q.up != 0 {
                let _ = PdhCollectQueryData(q.handle);
            }
        }
        Ok(q)
    }
    fn collect(&mut self) -> Result<(f64, f64, f64), String> {
        if self.gpu == 0 && self.down == 0 && self.up == 0 {
            return Ok((0., 0., 0.));
        }
        // SAFETY: query and counter handles remain owned until Drop. Buffer is u64 aligned and sized in bytes.
        unsafe {
            check(PdhCollectQueryData(self.handle))?;
            let mut gpu = 0.;
            if self.gpu != 0 {
                let mut count = 0;
                let mut bytes = (self.buffer.len() * 8) as u32;
                let mut status = PdhGetFormattedCounterArrayW(
                    self.gpu,
                    0x200 | 0x8000,
                    &mut bytes,
                    &mut count,
                    self.buffer.as_mut_ptr().cast(),
                );
                if status == 0x800007d2 {
                    self.buffer.resize((bytes as usize).div_ceil(8), 0);
                    status = PdhGetFormattedCounterArrayW(
                        self.gpu,
                        0x200 | 0x8000,
                        &mut bytes,
                        &mut count,
                        self.buffer.as_mut_ptr().cast(),
                    );
                }
                // PDH_INVALID_DATA (0xc0000bc6), PDH_NO_DATA (0x800007d5), PDH_CSTATUS_NO_INSTANCE (0x800007d1):
                // treat missing/unpopulated GPU engine instances as 0% rather than failing CPU/RAM sampling.
                if status == 0 {
                    for item in std::slice::from_raw_parts(
                        self.buffer.as_ptr().cast::<Item>(),
                        count as usize,
                    ) {
                        if item.value.status <= 1 && !item.name.is_null() {
                            let mut len = 0;
                            while *item.name.add(len) != 0 {
                                len += 1;
                            }
                            let name = String::from_utf16_lossy(std::slice::from_raw_parts(
                                item.name, len,
                            ));
                            if name.ends_with("engtype_3D") {
                                gpu += item.value.value;
                            }
                        }
                    }
                } else if !matches!(status, 0xc0000bc6 | 0x800007d5 | 0x800007d1 | 0x800007d6) {
                    check(status)?;
                }
            }
            Ok((gpu, self.value(self.down)?, self.value(self.up)?))
        }
    }
    fn value(&self, c: isize) -> Result<f64, String> {
        if c == 0 {
            return Ok(0.);
        }
        let mut v = Value {
            status: 0,
            value: 0.,
        };
        // SAFETY: valid counter handle and writable output structure.
        let status = unsafe { PdhGetFormattedCounterValue(c, 0x200, std::ptr::null_mut(), &mut v) };
        if matches!(status, 0xc0000bc6 | 0x800007d5 | 0x800007d1 | 0x800007d6) {
            return Ok(0.);
        }
        check(status)?;
        if v.status > 1 {
            return Err(format!("Counter data status {}", v.status));
        }
        Ok(v.value)
    }
}
impl Drop for Query {
    fn drop(&mut self) {
        if self.handle != 0 {
            // SAFETY: this is the sole owner and closes exactly once. The predefined key can be
            // closed at any time. Without that, Windows keeps every provider of counters open, which
            // is about a hundred handles; it opens them again for the next query.
            unsafe {
                PdhCloseQuery(self.handle);
                RegCloseKey(HKEY_PERFORMANCE_DATA);
            }
        }
    }
}
fn cpu() -> Result<(u64, u64), String> {
    let (mut i, mut k, mut u) = (
        FileTime::default(),
        FileTime::default(),
        FileTime::default(),
    );
    // SAFETY: writable FILETIME outputs, no retained pointers.
    if unsafe { GetSystemTimes(&mut i, &mut k, &mut u) } == 0 {
        return Err(std::io::Error::last_os_error().to_string());
    }
    Ok((i.ticks(), k.ticks() + u.ticks()))
}
fn memory() -> Result<Memory, String> {
    let mut memory = Memory {
        length: std::mem::size_of::<Memory>() as u32,
        ..Default::default()
    };
    // SAFETY: structure has required size and writable backing storage.
    if unsafe { GlobalMemoryStatusEx(&mut memory) } == 0 {
        return Err(std::io::Error::last_os_error().to_string());
    }
    Ok(memory)
}
/// The firmware tables this comes from are missing or invalid in some virtual machines, Windows
/// Sandbox among them. Upstream then reports 0; the memory Windows can use is closer.
fn installed_memory_mib() -> Result<u64, String> {
    let mut kib = 0;
    // SAFETY: writable u64 output for the duration of the call.
    if unsafe { GetPhysicallyInstalledSystemMemory(&mut kib) } != 0 {
        return Ok(kib / 1024);
    }
    Ok(memory()?.total / 1048576)
}
pub struct HardwareSampler {
    query: Query,
    last: (u64, u64),
    data: HardwareUsage,
}
impl HardwareSampler {
    /// As upstream, a machine that cannot tell one of these still reports all the others.
    pub fn new() -> Result<Self, String> {
        let (name_cpu, name_gpu) = metadata::processor_and_gpu().unwrap_or_default();
        let network = metadata::network_card().unwrap_or_default();
        Ok(Self {
            query: Query::new(network.as_deref())?,
            last: cpu()?,
            data: HardwareUsage {
                name_cpu,
                name_gpu,
                name_net_card: network,
                total_ram: installed_memory_mib()?,
                ..Default::default()
            },
        })
    }
    pub fn sample(&mut self) -> Result<HardwareUsage, String> {
        let current = cpu()?;
        let total = current.1.saturating_sub(self.last.1);
        self.data.current_cpu = if total == 0 {
            0.
        } else {
            100. * (1. - current.0.saturating_sub(self.last.0) as f64 / total as f64)
        };
        self.last = current;
        self.data.current_ram_avail = (memory()?.avail / 1048576) as f64;
        (
            self.data.current_gpu_3d,
            self.data.current_net_down,
            self.data.current_net_up,
        ) = self.query.collect().unwrap_or_default();
        Ok(self.data.clone())
    }
    pub fn source() -> Source<HardwareUsage> {
        Source::new(Duration::from_secs(1), || {
            let mut sampler = Self::new()?;
            Ok(Box::new(move || sampler.sample()))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// In a process of its own, because other tests open handles as well.
    #[test]
    fn a_closed_query_leaves_no_handles_behind() {
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn GetProcessHandleCount(process: isize, count: *mut u32) -> i32;
        }
        const CHILD: &str = "LIVELY_TEST_COUNTERS";
        if std::env::var_os(CHILD).is_none() {
            let name = "hardware::tests::a_closed_query_leaves_no_handles_behind";
            let child = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", name, "--nocapture"])
                .env(CHILD, "1")
                .output()
                .unwrap();
            assert!(child.status.success(), "{child:?}");
            return;
        }
        let handles = || {
            let mut count = 0;
            // SAFETY: -1 is this process, and the output is writable.
            assert_ne!(unsafe { GetProcessHandleCount(-1, &mut count) }, 0);
            i64::from(count)
        };
        // The libraries of the counters stay loaded.
        drop(Query::new(Some("*")).unwrap());
        let before = handles();
        let query = Query::new(Some("*")).unwrap();
        let open = handles();
        drop(query);
        let after = handles();
        println!("{before} handles, {open} with a query, {after} later");
        assert!(open > before + 20, "{before}, {open}");
        assert!(after <= before + 5, "{before}, {open}, {after}");
    }

    #[test]
    fn a_missing_network_card_leaves_the_other_readings() {
        let mut sampler = HardwareSampler {
            query: Query::new(Some("no such card")).unwrap(),
            last: cpu().unwrap(),
            data: HardwareUsage {
                total_ram: installed_memory_mib().unwrap(),
                ..Default::default()
            },
        };
        let usage = sampler.sample().unwrap();
        assert_eq!((usage.current_net_down, usage.current_net_up), (0., 0.));
        assert!(usage.current_ram_avail > 0.);
        assert!(usage.total_ram as f64 >= usage.current_ram_avail);
    }

    #[test]
    // PARITY: JS-07 (exact key names, order, types and null handling from HardwareUsageEventArgs.cs).
    fn js07_hardware_usage_json_matches_csharp_event_args() {
        let expected_keys = [
            "NameCpu",
            "NameGpu",
            "NameNetCard",
            "CurrentCpu",
            "CurrentGpu3D",
            "CurrentRamAvail",
            "CurrentNetDown",
            "CurrentNetUp",
            "TotalRam",
        ];

        // Default/unset values: nullable strings are explicit null, numerics are 0.
        let empty = serde_json::to_value(HardwareUsage::default()).unwrap();
        let obj = empty.as_object().unwrap();
        let keys: Vec<&str> = obj.keys().map(String::as_str).collect();
        assert_eq!(keys, expected_keys);
        for key in ["NameCpu", "NameGpu", "NameNetCard"] {
            assert!(obj[key].is_null(), "{key} must serialize as null");
        }
        for key in [
            "CurrentCpu",
            "CurrentGpu3D",
            "CurrentRamAvail",
            "CurrentNetDown",
            "CurrentNetUp",
        ] {
            assert_eq!(obj[key].as_f64(), Some(0.0), "{key}");
        }
        assert_eq!(obj["TotalRam"].as_u64(), Some(0));

        // Populated values wrapped in the exact envelope telemetry.rs:105 sends to the web player.
        let sample = HardwareUsage {
            name_cpu: Some("Fixture CPU".into()),
            name_gpu: Some("Fixture GPU".into()),
            name_net_card: Some("Fixture NIC".into()),
            current_cpu: 12.5,
            current_gpu_3d: 34.25,
            current_ram_avail: 8192.0,
            current_net_down: 1024.5,
            current_net_up: 512.75,
            total_ram: 16384,
        };
        let envelope = serde_json::json!({"Type": 10, "Info": sample});
        let info_str = envelope["Info"].to_string();
        let parsed: serde_json::Value = serde_json::from_str(&info_str).unwrap();
        let obj = parsed.as_object().unwrap();
        assert_eq!(
            obj.keys().map(String::as_str).collect::<Vec<_>>(),
            expected_keys
        );
        assert_eq!(obj["NameCpu"].as_str(), Some("Fixture CPU"));
        assert_eq!(obj["NameGpu"].as_str(), Some("Fixture GPU"));
        assert_eq!(obj["NameNetCard"].as_str(), Some("Fixture NIC"));
        assert_eq!(obj["CurrentCpu"].as_f64(), Some(12.5));
        assert_eq!(obj["CurrentGpu3D"].as_f64(), Some(34.25));
        assert_eq!(obj["CurrentRamAvail"].as_f64(), Some(8192.0));
        assert_eq!(obj["CurrentNetDown"].as_f64(), Some(1024.5));
        assert_eq!(obj["CurrentNetUp"].as_f64(), Some(512.75));
        assert_eq!(obj["TotalRam"].as_u64(), Some(16384));
        assert!(obj["TotalRam"].is_u64(), "TotalRam must be an integer");
    }
}
