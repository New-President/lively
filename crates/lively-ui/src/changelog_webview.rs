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
            html: &str,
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
                    .NavigateToString(&wide(html))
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

        /// Show another page.
        pub fn show(&self, html: &str) -> Result<(), UiError> {
            // SAFETY: changes the page of the STA-owned WebView2 instance.
            unsafe {
                self.webview
                    .NavigateToString(&wide(html))
                    .map_err(|e| UiError(e.to_string()))
            }
        }

        /// Run `expression` in the page as if the user had clicked, and return its JSON value.
        #[cfg(test)]
        pub fn evaluate(&self, expression: &str) -> serde_json::Value {
            let webview = self.webview.clone();
            let parameters = wide(
                &serde_json::json!({"expression": expression, "userGesture": true, "returnByValue": true})
                    .to_string(),
            );
            let (tx, rx) = mpsc::channel();
            CallDevToolsProtocolMethodCompletedHandler::wait_for_async_operation(
                Box::new(move |handler| {
                    // SAFETY: valid strings and completion handler on the UI STA thread.
                    unsafe {
                        webview
                            .CallDevToolsProtocolMethod(
                                &wide("Runtime.evaluate"),
                                &parameters,
                                &handler,
                            )
                            .map_err(Into::into)
                    }
                }),
                Box::new(move |hr, reply| {
                    hr?;
                    let _ = tx.send(reply);
                    Ok(())
                }),
            )
            .unwrap();
            let reply: serde_json::Value = serde_json::from_str(&rx.recv().unwrap()).unwrap();
            reply["result"]["value"].clone()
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
    use crate::changelog;
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};

    /// UI-55: the real WebView2 shows the notes, runs none of their scripts, has no context menu,
    /// accelerators or DevTools, and sends a clicked link to the browser.
    #[test]
    fn the_notes_are_shown_and_their_links_leave_the_app() {
        if !runtime_available() {
            return;
        }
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

        let releases = [changelog::Release {
            tag_name: "v9.8.7".into(),
            prerelease: false,
            published_at: Some("2026-12-26T00:00:00Z".into()),
            body_html: Some(
                "<p>Good news</p><a href='https://example.invalid/more'>More</a>\
                <script>document.title='ran'</script><img src='x' onerror=\"document.title='ran'\">"
                    .into(),
            ),
        }];
        let user_data = tempfile::tempdir().unwrap();
        let opened = Arc::new(Mutex::new(Vec::<String>::new()));
        let opened_cb = opened.clone();
        let view = ChangelogWebView::create(
            hwnd.0 as isize,
            user_data.path(),
            &changelog::empty_page(false),
            ChangelogWebViewConfig::upstream(),
            move |uri| opened_cb.lock().unwrap().push(uri.to_owned()),
        )
        .expect("create changelog webview");

        // Check actual ICoreWebView2Settings readback.
        let actual = view.settings_snapshot().expect("settings snapshot");
        assert_eq!(actual, ChangelogWebViewConfig::upstream());

        let pump_until = |what: &str, done: &dyn Fn() -> bool| {
            let deadline = Instant::now() + Duration::from_secs(60);
            while !done() {
                assert!(Instant::now() < deadline, "timed out: {what}");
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
        for (dark, colour) in [(false, "rgb(250, 250, 250)"), (true, "rgb(28, 28, 28)")] {
            view.show(&changelog::releases_page(&releases, false, dark))
                .unwrap();
            pump_until("the page and its colour", &|| {
                view.evaluate(
                    "document.readyState=='complete'&&getComputedStyle(document.body).backgroundColor",
                ) == colour
            });
            let text = view.evaluate("document.body.innerText");
            let text = text.as_str().unwrap();
            assert!(
                text.contains("9.8.7") && text.contains("2026-12-26") && text.contains("Good news"),
                "{text}"
            );
            assert_eq!(view.evaluate("document.title"), "", "a script ran");
        }

        assert!(opened.lock().unwrap().is_empty());
        view.evaluate("document.links[0].click()");
        pump_until("the clicked link", &|| !opened.lock().unwrap().is_empty());
        assert_eq!(*opened.lock().unwrap(), ["https://example.invalid/more"]);

        // A window that no click asked for is not opened.
        let mut routed = Vec::new();
        assert!(!handle_new_window(
            "https://example.invalid/auto",
            false,
            &mut |u| routed.push(u.to_owned())
        ));
        assert!(routed.is_empty());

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
    }
}
