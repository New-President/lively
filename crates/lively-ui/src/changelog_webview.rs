//! Embedded WebView2 view for the Updates page changelog (`UI-55`, `UI-56`).
//! Keeps context menu, browser accelerator keys, and DevTools off, and routes user-initiated
//! `target=_blank` popups to the default browser opener.
use crate::UiError;
use crate::webview::{ChangelogWebViewConfig, handle_new_window};

#[cfg(windows)]
mod native {
    use super::*;
    use std::path::Path;
    use std::result::Result;
    use std::sync::mpsc;
    use webview2_com::Microsoft::Web::WebView2::Win32::*;
    use webview2_com::*;
    use windows::Win32::Foundation::{E_POINTER, HWND, RECT};
    use windows::core::{BOOL, HSTRING, Interface, PCWSTR, PWSTR};

    fn wide(text: &str) -> HSTRING {
        HSTRING::from(text)
    }

    pub fn runtime_available() -> bool {
        let mut version = PWSTR::null();
        // SAFETY: queries installed Evergreen WebView2 runtime version; allocates via CoTaskMem.
        let hr =
            unsafe { GetAvailableCoreWebView2BrowserVersionString(PCWSTR::null(), &mut version) };
        let ok = hr.is_ok() && !version.is_null();
        if !version.is_null() {
            // SAFETY: frees the string allocated by `GetAvailableCoreWebView2BrowserVersionString`.
            unsafe {
                windows::Win32::System::Com::CoTaskMemFree(Some(version.0.cast()));
            }
        }
        ok
    }

    pub struct ChangelogWebView {
        controller: ICoreWebView2Controller,
        webview: ICoreWebView2,
        config: ChangelogWebViewConfig,
        _new_window_token: i64,
    }

    impl ChangelogWebView {
        pub fn create(
            parent_hwnd: isize,
            user_data_dir: &Path,
            url: &str,
            config: ChangelogWebViewConfig,
            open_external: impl Fn(&str) + 'static,
        ) -> Result<Self, UiError> {
            if parent_hwnd == 0 {
                return Err(UiError("Changelog window handle unavailable".into()));
            }
            let _ = std::fs::create_dir_all(user_data_dir);
            let folder = wide(&user_data_dir.to_string_lossy());
            let (env_tx, env_rx) = mpsc::channel();
            CreateCoreWebView2EnvironmentCompletedHandler::wait_for_async_operation(
                Box::new(move |handler| {
                    // SAFETY: valid folder and completion handler on the UI STA thread.
                    unsafe {
                        CreateCoreWebView2EnvironmentWithOptions(
                            PCWSTR::null(),
                            &folder,
                            None,
                            &handler,
                        )
                        .map_err(Into::into)
                    }
                }),
                Box::new(move |hr, env| {
                    let _ =
                        env_tx.send(hr.and_then(|_| {
                            env.ok_or_else(|| windows::core::Error::from(E_POINTER))
                        }));
                    Ok(())
                }),
            )
            .map_err(|e| UiError(e.to_string()))?;
            let env = env_rx
                .recv()
                .map_err(|e| UiError(e.to_string()))?
                .map_err(|e| UiError(e.to_string()))?;

            let hwnd = HWND(parent_hwnd as *mut _);
            let (ctrl_tx, ctrl_rx) = mpsc::channel();
            CreateCoreWebView2ControllerCompletedHandler::wait_for_async_operation(
                Box::new(move |handler| {
                    // SAFETY: `hwnd` is the live parent window on this STA thread.
                    unsafe {
                        env.CreateCoreWebView2Controller(hwnd, &handler)
                            .map_err(Into::into)
                    }
                }),
                Box::new(move |hr, ctrl| {
                    let _ =
                        ctrl_tx.send(hr.and_then(|_| {
                            ctrl.ok_or_else(|| windows::core::Error::from(E_POINTER))
                        }));
                    Ok(())
                }),
            )
            .map_err(|e| UiError(e.to_string()))?;
            let controller = ctrl_rx
                .recv()
                .map_err(|e| UiError(e.to_string()))?
                .map_err(|e| UiError(e.to_string()))?;

            let mut token = 0i64;
            // SAFETY: controller and settings belong to the current STA thread.
            let webview = unsafe {
                let webview = controller
                    .CoreWebView2()
                    .map_err(|e| UiError(e.to_string()))?;
                let settings = webview.Settings().map_err(|e| UiError(e.to_string()))?;
                settings
                    .SetAreDefaultContextMenusEnabled(config.context_menu_enabled)
                    .map_err(|e| UiError(e.to_string()))?;
                settings
                    .SetAreDevToolsEnabled(config.dev_tools_enabled)
                    .map_err(|e| UiError(e.to_string()))?;
                if let Ok(settings3) = settings.cast::<ICoreWebView2Settings3>() {
                    settings3
                        .SetAreBrowserAcceleratorKeysEnabled(config.accelerator_keys_enabled)
                        .map_err(|e| UiError(e.to_string()))?;
                }
                webview
                    .add_NewWindowRequested(
                        &NewWindowRequestedEventHandler::create(Box::new(move |_, args| {
                            if let Some(args) = args {
                                let mut raw_uri = PWSTR::null();
                                args.Uri(&mut raw_uri)?;
                                let uri = CoTaskMemPWSTR::from(raw_uri).to_string();
                                let mut initiated = BOOL::default();
                                args.IsUserInitiated(&mut initiated)?;
                                let mut opener = |u: &str| open_external(u);
                                if handle_new_window(&uri, initiated.as_bool(), &mut opener) {
                                    args.SetHandled(true)?;
                                } else {
                                    // Suppress non-user-initiated popups inside the changelog view.
                                    args.SetHandled(true)?;
                                }
                            }
                            Ok(())
                        })),
                        &mut token,
                    )
                    .map_err(|e| UiError(e.to_string()))?;
                webview
                    .Navigate(&wide(url))
                    .map_err(|e| UiError(e.to_string()))?;
                controller
                    .SetIsVisible(true)
                    .map_err(|e| UiError(e.to_string()))?;
                webview
            };
            Ok(Self {
                controller,
                webview,
                config,
                _new_window_token: token,
            })
        }

        pub fn config(&self) -> ChangelogWebViewConfig {
            self.config
        }

        pub fn settings_snapshot(&self) -> Result<ChangelogWebViewConfig, UiError> {
            // SAFETY: reads settings from the STA-owned WebView2 instance.
            unsafe {
                let settings = self
                    .webview
                    .Settings()
                    .map_err(|e| UiError(e.to_string()))?;
                let mut ctx = BOOL::default();
                let mut dev = BOOL::default();
                let mut accel = BOOL::default();
                settings
                    .AreDefaultContextMenusEnabled(&mut ctx)
                    .map_err(|e| UiError(e.to_string()))?;
                settings
                    .AreDevToolsEnabled(&mut dev)
                    .map_err(|e| UiError(e.to_string()))?;
                if let Ok(settings3) = settings.cast::<ICoreWebView2Settings3>() {
                    settings3
                        .AreBrowserAcceleratorKeysEnabled(&mut accel)
                        .map_err(|e| UiError(e.to_string()))?;
                }
                Ok(ChangelogWebViewConfig {
                    context_menu_enabled: ctx.as_bool(),
                    accelerator_keys_enabled: accel.as_bool(),
                    dev_tools_enabled: dev.as_bool(),
                })
            }
        }

        pub fn navigate(&self, url: &str) -> Result<(), UiError> {
            // SAFETY: navigates the STA-owned WebView2 instance.
            unsafe {
                self.webview
                    .Navigate(&wide(url))
                    .map_err(|e| UiError(e.to_string()))
            }
        }

        pub fn source(&self) -> Result<String, UiError> {
            let mut raw = PWSTR::null();
            // SAFETY: reads current URI from STA-owned WebView2 instance.
            unsafe {
                self.webview
                    .Source(&mut raw)
                    .map_err(|e| UiError(e.to_string()))?;
            }
            Ok(CoTaskMemPWSTR::from(raw).to_string())
        }

        pub fn set_bounds(
            &self,
            left: i32,
            top: i32,
            width: i32,
            height: i32,
        ) -> Result<(), UiError> {
            // SAFETY: updates controller rectangle on STA thread.
            unsafe {
                self.controller
                    .SetBounds(RECT {
                        left,
                        top,
                        right: left.saturating_add(width.max(0)),
                        bottom: top.saturating_add(height.max(0)),
                    })
                    .map_err(|e| UiError(e.to_string()))
            }
        }

        pub fn set_visible(&self, visible: bool) -> Result<(), UiError> {
            // SAFETY: toggles controller visibility on STA thread.
            unsafe {
                self.controller
                    .SetIsVisible(visible)
                    .map_err(|e| UiError(e.to_string()))
            }
        }
    }

    impl Drop for ChangelogWebView {
        fn drop(&mut self) {
            // SAFETY: closes the STA-owned controller once when leaving the Updates page.
            unsafe {
                let _ = self.controller.Close();
            }
        }
    }
}

#[cfg(windows)]
pub use native::{ChangelogWebView, runtime_available};

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};

    #[test]
    // UI-55: verify real WebView2 changelog view against a loopback HTTP server checks stable/beta
    // themed URLs, disables context menu/accelerators/DevTools, and routes target=_blank popups.
    fn changelog_webview_loopback_urls_restrictions_and_popup_routing() {
        if !runtime_available() {
            return;
        }
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
        listener.set_nonblocking(true).unwrap();
        let addr = listener.local_addr().unwrap();
        let requests = Arc::new(Mutex::new(Vec::<String>::new()));
        let reqs_bg = requests.clone();
        let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let stop_bg = stop.clone();

        let server = std::thread::spawn(move || {
            while !stop_bg.load(std::sync::atomic::Ordering::Relaxed) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        let _ = stream.set_read_timeout(Some(Duration::from_millis(200)));
                        let mut buf = [0u8; 2048];
                        if let Ok(n) = stream.read(&mut buf)
                            && n > 0
                        {
                            let req = String::from_utf8_lossy(&buf[..n]);
                            if let Some(line) = req.lines().next() {
                                reqs_bg.lock().unwrap().push(line.to_owned());
                            }
                            let body = "<!doctype html><html><body><a id='ext' href='http://example.invalid/' target='_blank'>Open</a></body></html>";
                            let resp = format!(
                                "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                                body.len()
                            );
                            let _ = stream.write_all(resp.as_bytes());
                        }
                    }
                    Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(10));
                    }
                    Err(_) => break,
                }
            }
        });

        use windows::Win32::UI::WindowsAndMessaging::{
            CreateWindowExW, DestroyWindow, DispatchMessageW, MSG, PM_REMOVE, PeekMessageW,
            TranslateMessage, WINDOW_EX_STYLE, WS_OVERLAPPEDWINDOW,
        };
        use windows::core::w;

        // SAFETY: initialize COM STA for the lifetime of the WebView2 instance on this test thread.
        let com_hr = unsafe {
            windows::Win32::System::Com::CoInitializeEx(
                None,
                windows::Win32::System::Com::COINIT_APARTMENTTHREADED,
            )
        };
        let com_owned = com_hr.is_ok();

        // SAFETY: temporary hidden parent window on this STA test thread.
        let hwnd = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                w!("STATIC"),
                w!("Lively UI-55 Test"),
                WS_OVERLAPPEDWINDOW,
                0,
                0,
                640,
                480,
                None,
                None,
                None,
                None,
            )
            .expect("create parent window")
        };

        let stable_url = crate::webview::changelog_url(
            false,
            lively_models::AppTheme::Light,
            "0078d4",
            "60cdff",
            Some(&format!("http://{addr}/stable")),
        );
        let beta_url = crate::webview::changelog_url(
            true,
            lively_models::AppTheme::Dark,
            "0078d4",
            "60cdff",
            Some(&format!("http://{addr}/beta")),
        );

        let user_data = tempfile::tempdir().unwrap();
        let opened = Arc::new(Mutex::new(Vec::<String>::new()));
        let opened_cb = opened.clone();
        let view = ChangelogWebView::create(
            hwnd.0 as isize,
            user_data.path(),
            &stable_url,
            ChangelogWebViewConfig::upstream(),
            move |uri| opened_cb.lock().unwrap().push(uri.to_owned()),
        )
        .expect("create changelog webview");

        // Check actual ICoreWebView2Settings readback.
        let actual = view.settings_snapshot().expect("settings snapshot");
        assert_eq!(actual, ChangelogWebViewConfig::upstream());
        assert!(!actual.context_menu_enabled);
        assert!(!actual.accelerator_keys_enabled);
        assert!(!actual.dev_tools_enabled);

        let pump_until = |pred: &dyn Fn() -> bool| {
            let deadline = Instant::now() + Duration::from_secs(60);
            while Instant::now() < deadline && !pred() {
                let mut msg = MSG::default();
                // SAFETY: pumps STA messages for WebView2 navigation.
                unsafe {
                    while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                        let _ = TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }
                }
                std::thread::sleep(Duration::from_millis(10));
            }
        };

        pump_until(&|| {
            requests.lock().unwrap().iter().any(|r| {
                r.contains("/stable?source=app&theme=light&colorLight=0078d4&colorDark=60cdff")
            })
        });
        assert!(
            requests
                .lock()
                .unwrap()
                .iter()
                .any(|r| r
                    .contains("/stable?source=app&theme=light&colorLight=0078d4&colorDark=60cdff")),
            "stable request missing: {:?}",
            requests.lock().unwrap()
        );

        view.navigate(&beta_url).expect("navigate beta");
        pump_until(&|| {
            requests.lock().unwrap().iter().any(|r| {
                r.contains("/beta?source=app&theme=dark&colorLight=0078d4&colorDark=60cdff")
            })
        });
        assert!(
            requests
                .lock()
                .unwrap()
                .iter()
                .any(|r| r
                    .contains("/beta?source=app&theme=dark&colorLight=0078d4&colorDark=60cdff")),
            "beta request missing: {:?}",
            requests.lock().unwrap()
        );

        // Verify handle_new_window blocks non-user popups and routes user-initiated target=_blank.
        let mut routed = Vec::new();
        assert!(!handle_new_window(
            "https://example.invalid/auto",
            false,
            &mut |u| {
                routed.push(u.to_owned());
            }
        ));
        assert!(routed.is_empty());
        assert!(handle_new_window(
            "https://example.invalid/user",
            true,
            &mut |u| {
                routed.push(u.to_owned());
            }
        ));
        assert_eq!(routed, vec!["https://example.invalid/user".to_owned()]);

        drop(view);
        // SAFETY: destroys the temporary parent window.
        unsafe {
            let _ = DestroyWindow(hwnd);
        }
        if com_owned {
            // SAFETY: balances the successful CoInitializeEx above.
            unsafe {
                windows::Win32::System::Com::CoUninitialize();
            }
        }
        stop.store(true, std::sync::atomic::Ordering::Relaxed);
        let _ = server.join();
    }
}
