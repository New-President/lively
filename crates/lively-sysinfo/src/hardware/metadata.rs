//! Initialization-only queries. COM objects never escape this calling thread.
use std::{marker::PhantomData, rc::Rc};
use windows::{
    Win32::{
        Foundation::RPC_E_CHANGED_MODE,
        NetworkManagement::IpHelper::*,
        Networking::WinSock::AF_INET,
        System::{Com::*, Rpc::*, Variant::*, Wmi::*},
    },
    core::{BSTR, w},
};

// Keep apartment ownership thread-affine even though it owns no native pointer.
struct Apartment {
    initialized: bool,
    _thread: PhantomData<Rc<()>>,
}
impl Apartment {
    fn new() -> windows::core::Result<Self> {
        // SAFETY: balanced below on this same thread. An existing STA is reused
        // without changing its model or decrementing someone else's COM count.
        let status = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        if status != RPC_E_CHANGED_MODE {
            status.ok()?;
        }
        Ok(Self {
            initialized: status.is_ok(),
            _thread: PhantomData,
        })
    }
}
impl Drop for Apartment {
    fn drop(&mut self) {
        if self.initialized {
            // SAFETY: matches this guard's successful CoInitializeEx on this thread.
            unsafe { CoUninitialize() };
        }
    }
}

pub(super) fn processor_and_gpu() -> Result<(Option<String>, Option<String>), String> {
    let query = || -> windows::core::Result<_> {
        // Declared before the interfaces so they release before COM uninitializes.
        let _apartment = Apartment::new()?;
        // SAFETY: all COM interfaces and variants are owned and scoped to this
        // apartment. Only the returned strings leave it. No global COM security
        // settings are changed in the embedding application.
        unsafe {
            let locator: IWbemLocator = CoCreateInstance(&WbemLocator, None, CLSCTX_INPROC_SERVER)?;
            let empty = BSTR::new();
            let services = locator.ConnectServer(
                &BSTR::from(r"ROOT\CIMV2"),
                &empty,
                &empty,
                &empty,
                0,
                &empty,
                None,
            )?;
            CoSetProxyBlanket(
                &services,
                RPC_C_AUTHN_WINNT,
                RPC_C_AUTHZ_NONE,
                None,
                RPC_C_AUTHN_LEVEL_CALL,
                RPC_C_IMP_LEVEL_IMPERSONATE,
                None,
                EOAC_NONE,
            )?;
            Ok((
                first_name(&services, "SELECT * FROM Win32_Processor")?,
                first_name(&services, "SELECT * FROM Win32_VideoController")?,
            ))
        }
    };
    query().map_err(|e| format!("Hardware metadata WMI: {e}"))
}

fn first_name(services: &IWbemServices, query: &str) -> windows::core::Result<Option<String>> {
    // SAFETY: services belongs to the caller's live apartment; Next writes at
    // most the single requested owned interface. VARIANT releases its BSTR.
    unsafe {
        let objects = services.ExecQuery(
            &BSTR::from("WQL"),
            &BSTR::from(query),
            WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY,
            None,
        )?;
        let mut returned = 0;
        let mut object = [None];
        objects
            .Next(WBEM_INFINITE, &mut object, &mut returned)
            .ok()?;
        let Some(object) = object[0].take() else {
            return Ok(None);
        };
        let mut value = VARIANT::default();
        object.Get(w!("Name"), 0, &mut value, None, None)?;
        if matches!(value.vt(), VT_EMPTY | VT_NULL) {
            return Ok(None);
        }
        // The previous PowerShell metadata reader trimmed each output line.
        Ok(Some(BSTR::try_from(&value)?.to_string().trim().to_owned()))
    }
}

struct Routes(*mut MIB_IPFORWARD_TABLE2);
impl Drop for Routes {
    fn drop(&mut self) {
        // SAFETY: sole ownership of the table allocated by GetIpForwardTable2.
        unsafe { FreeMibTable(self.0.cast()) };
    }
}

pub(super) fn default_route() -> Result<Option<String>, String> {
    let query = || -> windows::core::Result<_> {
        let mut pointer = std::ptr::null_mut();
        // SAFETY: native calls borrow initialized stack values. The returned
        // variable-length route table is owned by Routes until the loop ends.
        unsafe {
            GetIpForwardTable2(AF_INET, &mut pointer).ok()?;
            let table = Routes(pointer);
            let rows = std::slice::from_raw_parts(
                (*table.0).Table.as_ptr(),
                (*table.0).NumEntries as usize,
            );
            let mut best = None;
            for route in rows {
                if route.DestinationPrefix.PrefixLength != 0 {
                    continue;
                }
                let mut interface = MIB_IPINTERFACE_ROW {
                    Family: AF_INET,
                    InterfaceLuid: route.InterfaceLuid,
                    ..Default::default()
                };
                GetIpInterfaceEntry(&mut interface).ok()?;
                let metric = route_metric(route.Metric, interface.Metric);
                if best.as_ref().is_none_or(|(current, _)| metric < *current) {
                    best = Some((metric, route.InterfaceLuid));
                }
            }
            let Some((_, luid)) = best else {
                return Ok(None);
            };
            let mut interface = MIB_IF_ROW2 {
                InterfaceLuid: luid,
                ..Default::default()
            };
            GetIfEntry2(&mut interface).ok()?;
            let end = interface
                .Description
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(interface.Description.len());
            Ok(Some(counter_name(&String::from_utf16_lossy(
                &interface.Description[..end],
            ))))
        }
    };
    query().map_err(|e| format!("Default IPv4 route: {e}"))
}

fn route_metric(route: u32, interface: u32) -> u64 {
    u64::from(route) + u64::from(interface)
}

// Preserve the opt-in PowerShell probe's exact substitutions. This is not the
// legacy first-instance selector, whose names already come from perflib.
fn counter_name(description: &str) -> String {
    description
        .chars()
        .map(|c| match c {
            '(' => '[',
            ')' => ']',
            '/' => '_',
            _ => c,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn route_metric_includes_interface_cost_without_overflow() {
        assert!(route_metric(5, 100) > route_metric(50, 10));
        assert_eq!(route_metric(u32::MAX, u32::MAX), 8_589_934_590);
    }

    #[test]
    fn route_name_preserves_previous_substitution_contract() {
        assert_eq!(
            counter_name(r"Adapter (1)/\# 日本語"),
            r"Adapter [1]_\# 日本語"
        );
    }

    #[test]
    fn scoped_com_initialization_preserves_existing_apartment() {
        for model in [COINIT_MULTITHREADED, COINIT_APARTMENTTHREADED] {
            std::thread::spawn(move || {
                // SAFETY: this test owns this fresh thread and balances both
                // successful initializations after testing the scoped guard.
                unsafe {
                    assert_eq!(CoInitializeEx(None, model), windows::core::HRESULT(0));
                    drop(Apartment::new().unwrap());
                    assert_eq!(CoInitializeEx(None, model), windows::core::HRESULT(1));
                    CoUninitialize();
                    CoUninitialize();
                }
            })
            .join()
            .unwrap();
        }
    }

    #[test]
    fn scoped_com_initialization_releases_new_apartment() {
        std::thread::spawn(|| {
            drop(Apartment::new().unwrap());
            // SAFETY: this fresh test thread has no other COM owner; successful
            // STA initialization proves the temporary MTA was released.
            unsafe {
                assert_eq!(
                    CoInitializeEx(None, COINIT_APARTMENTTHREADED),
                    windows::core::HRESULT(0)
                );
                CoUninitialize();
            }
        })
        .join()
        .unwrap();
    }
}
