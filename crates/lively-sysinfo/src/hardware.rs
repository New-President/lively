use crate::Source;
use serde::{Deserialize, Serialize};
use std::os::windows::process::CommandExt;
use std::{ffi::c_void, process::Command, time::Duration};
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
#[derive(Clone, Copy, Default)]
pub enum NetworkSelection {
    #[default]
    UpstreamFirst,
    DefaultRoute,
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
#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetSystemTimes(idle: *mut FileTime, kernel: *mut FileTime, user: *mut FileTime) -> i32;
    fn GlobalMemoryStatusEx(memory: *mut Memory) -> i32;
    fn GetPhysicallyInstalledSystemMemory(kb: *mut u64) -> i32;
    fn GetCurrentProcess() -> isize;
    fn GetProcessTimes(
        process: isize,
        created: *mut FileTime,
        exited: *mut FileTime,
        kernel: *mut FileTime,
        user: *mut FileTime,
    ) -> i32;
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
pub struct Query {
    adapter_usage: std::collections::BTreeMap<(i32, u32), f64>,
    handle: isize,
    gpu: isize,
    down: isize,
    up: isize,
    buffer: Vec<u64>,
}
impl Query {
    pub fn new(network: Option<&str>) -> Result<Self, String> {
        let mut q = Self {
            adapter_usage: Default::default(),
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
                check(PdhAddEnglishCounterW(
                    q.handle,
                    wide(&format!(r"\Network Interface({n})\Bytes Received/sec")).as_ptr(),
                    0,
                    &mut q.down,
                ))?;
                check(PdhAddEnglishCounterW(
                    q.handle,
                    wide(&format!(r"\Network Interface({n})\Bytes Sent/sec")).as_ptr(),
                    0,
                    &mut q.up,
                ))?;
            }
            if q.gpu != 0 || q.down != 0 || q.up != 0 {
                let _ = PdhCollectQueryData(q.handle);
            }
        }
        Ok(q)
    }
    pub fn collect(&mut self) -> Result<(f64, f64, f64), String> {
        if self.gpu == 0 && self.down == 0 && self.up == 0 {
            self.adapter_usage.clear();
            return Ok((0., 0., 0.));
        }
        // SAFETY: query and counter handles remain owned until Drop. Buffer is u64 aligned and sized in bytes.
        unsafe {
            check(PdhCollectQueryData(self.handle))?;
            let mut gpu = 0.;
            self.adapter_usage.clear();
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
                                let parts: Vec<_> = name.split('_').collect();
                                if let Some(index) = parts.iter().position(|s| *s == "luid")
                                    && let (Some(hi), Some(lo)) =
                                        (parts.get(index + 1), parts.get(index + 2))
                                    && let (Ok(hi), Ok(lo)) = (
                                        u32::from_str_radix(hi.trim_start_matches("0x"), 16),
                                        u32::from_str_radix(lo.trim_start_matches("0x"), 16),
                                    )
                                {
                                    *self.adapter_usage.entry((hi as i32, lo)).or_default() +=
                                        item.value.value;
                                }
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
            // SAFETY: this is the sole owner and closes exactly once.
            unsafe {
                PdhCloseQuery(self.handle);
            }
        }
    }
}
// .NET Framework's GetInstanceNames order is observable upstream behavior.
// Native PDH and newer .NET enumeration can pick another adapter, so retain
// this single compatibility probe for the default selection only.
fn legacy_first_network() -> Result<Option<String>, String> {
    let out = Command::new("powershell.exe")
        .creation_flags(0x08000000)
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            "([System.Diagnostics.PerformanceCounterCategory]::new('Network Interface')).GetInstanceNames() | Select-Object -First 1",
        ])
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).into_owned());
    }
    Ok(String::from_utf8_lossy(&out.stdout)
        .lines()
        .next()
        .map(|x| x.trim().to_owned()))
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
#[derive(Clone, Copy, Default)]
pub enum GpuNameSelection {
    #[default]
    UpstreamFirst,
    MostActivePhysical,
}
type AdapterName = ((i32, u32), String);
fn physical_adapters() -> Result<Vec<AdapterName>, String> {
    use windows::Win32::Graphics::Dxgi::*;
    // SAFETY: DXGI factory creation and enumeration return owned COM interfaces; descriptors are values.
    unsafe {
        let factory: IDXGIFactory1 = CreateDXGIFactory1().map_err(|e| e.to_string())?;
        let mut result = vec![];
        let mut i = 0;
        loop {
            let adapter = match factory.EnumAdapters1(i) {
                Ok(a) => a,
                Err(e) if e.code() == DXGI_ERROR_NOT_FOUND => break,
                Err(e) => return Err(e.to_string()),
            };
            i += 1;
            let d = adapter.GetDesc1().map_err(|e| e.to_string())?;
            if d.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 != 0 {
                continue;
            }
            let end = d
                .Description
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(d.Description.len());
            result.push((
                (d.AdapterLuid.HighPart, d.AdapterLuid.LowPart),
                String::from_utf16_lossy(&d.Description[..end]),
            ));
        }
        Ok(result)
    }
}
pub struct HardwareSampler {
    physical_names: Vec<((i32, u32), String)>,
    query: Query,
    last: (u64, u64),
    data: HardwareUsage,
}
impl HardwareSampler {
    pub fn new(selection: NetworkSelection) -> Result<Self, String> {
        Self::with_gpu_name(selection, GpuNameSelection::UpstreamFirst)
    }
    pub fn with_gpu_name(
        selection: NetworkSelection,
        gpu_name: GpuNameSelection,
    ) -> Result<Self, String> {
        let (name_cpu, name_gpu) = metadata::processor_and_gpu()?;
        let net = match selection {
            NetworkSelection::UpstreamFirst => legacy_first_network()?,
            NetworkSelection::DefaultRoute => metadata::default_route()?,
        };
        let mut kb = 0;
        // SAFETY: writable u64 output for the duration of the call.
        if unsafe { GetPhysicallyInstalledSystemMemory(&mut kb) } == 0 {
            return Err(std::io::Error::last_os_error().to_string());
        }
        Ok(Self {
            physical_names: match gpu_name {
                GpuNameSelection::UpstreamFirst => vec![],
                GpuNameSelection::MostActivePhysical => physical_adapters()?,
            },
            query: Query::new(net.as_deref())?,
            last: cpu()?,
            data: HardwareUsage {
                name_cpu,
                name_gpu,
                name_net_card: net,
                total_ram: kb / 1024,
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
        let mut m = Memory {
            length: std::mem::size_of::<Memory>() as u32,
            ..Default::default()
        };
        // SAFETY: structure has required size and writable backing storage.
        if unsafe { GlobalMemoryStatusEx(&mut m) } == 0 {
            return Err(std::io::Error::last_os_error().to_string());
        }
        self.data.current_ram_avail = (m.avail / 1048576) as f64;
        (
            self.data.current_gpu_3d,
            self.data.current_net_down,
            self.data.current_net_up,
        ) = self.query.collect()?;
        if let Some((_, name)) = self.physical_names.iter().max_by(|(a, _), (b, _)| {
            self.query
                .adapter_usage
                .get(a)
                .unwrap_or(&0.)
                .total_cmp(self.query.adapter_usage.get(b).unwrap_or(&0.))
        }) {
            self.data.name_gpu = Some(name.clone());
        }
        Ok(self.data.clone())
    }
    pub fn source(selection: NetworkSelection) -> Source<HardwareUsage> {
        Self::source_with_gpu_name(selection, GpuNameSelection::UpstreamFirst)
    }
    pub fn source_with_gpu_name(
        selection: NetworkSelection,
        gpu_name: GpuNameSelection,
    ) -> Source<HardwareUsage> {
        Source::new(Duration::from_secs(1), move || {
            let mut sampler = Self::with_gpu_name(selection, gpu_name)?;
            Ok(Box::new(move || sampler.sample()))
        })
    }
}
/// Process kernel + user CPU time, in seconds (not wall-clock time).
pub fn process_cpu_seconds() -> Result<f64, String> {
    let (mut c, mut e, mut k, mut u) = (
        FileTime::default(),
        FileTime::default(),
        FileTime::default(),
        FileTime::default(),
    );
    // SAFETY: pseudo-handle requires no close; all four outputs are live FILETIMEs.
    if unsafe { GetProcessTimes(GetCurrentProcess(), &mut c, &mut e, &mut k, &mut u) } == 0 {
        return Err(std::io::Error::last_os_error().to_string());
    }
    Ok((k.ticks() + u.ticks()) as f64 / 1e7)
}
// Keep raw FFI layouts private; no borrowed native pointers leave a collection.
const _: usize = std::mem::size_of::<*const c_void>();

/// Independent PDH Processor/Memory reference, for side-by-side validation.
pub struct PerformanceReference {
    query: isize,
    cpu: isize,
    ram: isize,
}
impl PerformanceReference {
    pub fn new() -> Result<Self, String> {
        let mut s = Self {
            query: 0,
            cpu: 0,
            ram: 0,
        };
        // SAFETY: writable outputs and NUL-terminated counter paths, query is owned by s.
        unsafe {
            check(PdhOpenQueryW(std::ptr::null(), 0, &mut s.query))?;
            check(PdhAddEnglishCounterW(
                s.query,
                wide(r"\Processor(_Total)\% Processor Time").as_ptr(),
                0,
                &mut s.cpu,
            ))?;
            check(PdhAddEnglishCounterW(
                s.query,
                wide(r"\Memory\Available MBytes").as_ptr(),
                0,
                &mut s.ram,
            ))?;
            check(PdhCollectQueryData(s.query))?;
        }
        Ok(s)
    }
    pub fn sample(&mut self) -> Result<(f64, f64), String> {
        // SAFETY: query is live and counter outputs are aligned Value structs.
        unsafe {
            check(PdhCollectQueryData(self.query))?;
            let (mut c, mut r) = (
                Value {
                    status: 0,
                    value: 0.,
                },
                Value {
                    status: 0,
                    value: 0.,
                },
            );
            check(PdhGetFormattedCounterValue(
                self.cpu,
                0x200,
                std::ptr::null_mut(),
                &mut c,
            ))?;
            check(PdhGetFormattedCounterValue(
                self.ram,
                0x200,
                std::ptr::null_mut(),
                &mut r,
            ))?;
            if c.status > 1 || r.status > 1 {
                return Err("Reference counter data invalid".into());
            }
            Ok((c.value, r.value))
        }
    }
}
impl Drop for PerformanceReference {
    fn drop(&mut self) {
        if self.query != 0 {
            // SAFETY: sole query owner.
            unsafe {
                PdhCloseQuery(self.query);
            }
        }
    }
}

unsafe extern "C" {
    fn lively_gpu_open(output: *mut *mut c_void) -> i32;
    fn lively_gpu_ticks(probe: *mut c_void, total: *mut u64) -> i32;
    fn lively_gpu_close(probe: *mut c_void);
}
/// D3DKMT node-global 3D running-time prototype. Compare against PDH before use:
/// adapter-global accounting may differ from summed process engine accounting.
pub struct D3dkmtProbe {
    pointer: *mut c_void,
}
// SAFETY: this opaque probe has sole ownership and is never accessed concurrently.
unsafe impl Send for D3dkmtProbe {}
impl D3dkmtProbe {
    pub fn new() -> Result<Self, String> {
        let mut pointer = std::ptr::null_mut();
        // SAFETY: C helper writes one owned allocation; its API returns status before use.
        let status = unsafe { lively_gpu_open(&mut pointer) };
        if status != 0 {
            return Err(format!("D3DKMT open status 0x{status:08x}"));
        }
        Ok(Self { pointer })
    }
    pub fn ticks(&mut self) -> Result<u64, String> {
        let mut total = 0;
        // SAFETY: pointer remains exclusively owned and output points to a live u64.
        let status = unsafe { lively_gpu_ticks(self.pointer, &mut total) };
        if status != 0 {
            return Err(format!("D3DKMT query status 0x{status:08x}"));
        }
        Ok(total)
    }
}
impl Drop for D3dkmtProbe {
    fn drop(&mut self) {
        // SAFETY: releases exactly the allocation returned by open, including adapter handles.
        unsafe {
            lively_gpu_close(self.pointer);
        }
    }
}

unsafe extern "C" {
    fn lively_net_find(name: *const u16, index: *mut u32) -> i32;
    fn lively_net_octets(index: u32, down: *mut u64, up: *mut u64) -> i32;
}
/// GetIfTable2 at initialization, then GetIfEntry2 for the chosen interface.
pub struct NetworkProbe {
    index: u32,
}
impl NetworkProbe {
    pub fn new(name: &str) -> Result<Self, String> {
        let mut index = 0;
        // SAFETY: NUL-terminated UTF-16 name is borrowed only for this call; output is writable.
        let status = unsafe { lively_net_find(wide(name).as_ptr(), &mut index) };
        if status != 0 {
            return Err(format!("GetIfTable2/find: {status}"));
        }
        Ok(Self { index })
    }
    pub fn octets(&mut self) -> Result<(u64, u64), String> {
        let (mut down, mut up) = (0, 0);
        // SAFETY: writable u64 outputs; index is a value, no retained native allocation.
        let status = unsafe { lively_net_octets(self.index, &mut down, &mut up) };
        if status != 0 {
            return Err(format!("GetIfEntry2: {status}"));
        }
        Ok((down, up))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
