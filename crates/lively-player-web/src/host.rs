use crate::*;
use anyhow::{Context, Result, anyhow};
use std::{
    collections::HashMap,
    io::{self, BufRead, Write},
    path::Path,
    sync::mpsc,
    time::{Duration, Instant},
};
use webview2_com::{Microsoft::Web::WebView2::Win32::*, *};
use windows::{
    Win32::{Foundation::*, System::Com::*, UI::WindowsAndMessaging::*},
    core::{HSTRING, Interface, PCWSTR, w},
};
// Debug integration tests observe external window requests without showing those windows.
#[cfg(debug_assertions)]
fn trace_external_windows() -> bool {
    std::env::var_os("LIVELY_WEB_TEST_EXTERNAL_WINDOWS").is_some()
}

/// Serve a local document at the URL selected by the real player, with no upstream traffic.
#[cfg(debug_assertions)]
fn serve_test_document(web: &ICoreWebView2, id: Option<String>, file: &Path) -> Result<()> {
    let page = std::fs::read(file)?;
    let mut token = 0;
    // SAFETY: registration and all request, response, and stream objects stay on the WebView STA.
    unsafe {
        let env = web.cast::<ICoreWebView2_2>()?.Environment()?;
        web.AddWebResourceRequestedFilter(w!("*"), COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT)?;
        web.add_WebResourceRequested(
            &WebResourceRequestedEventHandler::create(Box::new(move |_, e| {
                if let Some(e) = e {
                    let mut context = COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL;
                    e.ResourceContext(&mut context)?;
                    if context != COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT {
                        return Ok(());
                    }
                    let headers = e.Request()?.Headers()?;
                    let mut referer = windows::core::PWSTR::null();
                    if headers.GetHeader(w!("Referer"), &mut referer).is_ok() {
                        log(&id, format!("Referer: {}", CoTaskMemPWSTR::from(referer)));
                    }
                    let data = windows::Win32::UI::Shell::SHCreateMemStream(Some(&page))
                        .ok_or_else(|| windows::core::Error::from(E_OUTOFMEMORY))?;
                    e.SetResponse(&env.CreateWebResourceResponse(
                        &data,
                        200,
                        w!("OK"),
                        w!("Content-Type: text/html; charset=utf-8"),
                    )?)?;
                }
                Ok(())
            })),
            &mut token,
        )?;
    }
    Ok(())
}

thread_local! {
    static CONTROLLERS: std::cell::RefCell<HashMap<isize, ICoreWebView2Controller>> = Default::default();
    static MIRRORS: std::cell::RefCell<HashMap<isize, isize>> = Default::default();
    /// The last frame of each paused page, by window.
    static STILLS: std::cell::RefCell<HashMap<isize, crate::still::Still>> = Default::default();
}
fn wide(s: &str) -> HSTRING {
    HSTRING::from(s)
}
/// The browser log of this start (`Cef\\logfile.txt`), which the log export includes. WebView2's own
/// `--enable-logging` is not used: it opens a console window on the desktop.
struct BrowserLog {
    file: std::fs::File,
    left: usize,
}
static BROWSER_LOG: std::sync::Mutex<Option<BrowserLog>> = std::sync::Mutex::new(None);
/// A page that logs every frame must not fill the disk.
const BROWSER_LOG_LIMIT: usize = 1 << 20;
fn write_browser_log(id: &Option<String>, kind: &str, text: &str) {
    let mut log = BROWSER_LOG.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(log) = log.as_mut() {
        // SAFETY: plain query without arguments.
        let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
        let line = format!(
            "{:04}-{:02}-{:02} {:02}:{:02}:{:02}.{:03}|{kind}|{}|{text}\n",
            t.wYear,
            t.wMonth,
            t.wDay,
            t.wHour,
            t.wMinute,
            t.wSecond,
            t.wMilliseconds,
            id.as_deref().unwrap_or_default(),
        );
        if line.len() <= log.left {
            log.left -= line.len();
            let _ = log.file.write_all(line.as_bytes());
        } else {
            log.left = 0;
        }
    }
}
fn emit(id: &Option<String>, v: Value) {
    let v = match id {
        Some(id) => json!({"id":id,"msg":v}),
        None => v,
    };
    let mut out = io::stdout().lock();
    let _ = writeln!(out, "{v}");
}
fn error(id: &Option<String>, e: impl std::fmt::Display) {
    let message = e.to_string();
    write_browser_log(id, "ERROR", &message);
    emit(id, json!({"Type":1,"Category":1,"Message":message}));
}
/// A message for the core's log that is not a failure of the wallpaper.
fn log(id: &Option<String>, message: impl std::fmt::Display) {
    let message = message.to_string();
    write_browser_log(id, "INFO", &message);
    emit(id, json!({"Type":1,"Category":0,"Message":message}));
}
const SHADERTOY_CLEANUP: &str = "(()=>{const c=document.querySelector('canvas');\
if(c){c.style.cursor='auto';c.ondblclick=()=>{}}for(const s of ['#shaderInfo','#playerBar']){\
const e=document.querySelector(s);if(e)e.style.display='none'}})()";
fn playback_script(paused: bool) -> String {
    script(
        "livelyWallpaperPlaybackChanged",
        &[json!(json!({"IsPaused":paused}).to_string())],
    )
}
fn emit_closed(id: &str, unknown: bool) {
    let value = if unknown {
        json!({"id":id,"closed":true,"unknown":true})
    } else {
        json!({"id":id,"closed":true})
    };
    let _ = writeln!(io::stdout().lock(), "{value}");
}
struct Window(HWND);
impl Window {
    fn close(&mut self) -> Result<()> {
        if !self.0.is_invalid() {
            // SAFETY: owned window on its creating UI thread; clear only after success.
            unsafe {
                DestroyWindow(self.0)?;
            }
            self.0 = HWND::default();
        }
        Ok(())
    }
}
impl Drop for Window {
    fn drop(&mut self) {
        // SAFETY: owned window, dropped on its creating UI thread.
        unsafe {
            if !self.0.is_invalid() {
                let _ = DestroyWindow(self.0);
            }
        }
    }
}
struct Apartment;
impl Drop for Apartment {
    fn drop(&mut self) {
        // SAFETY: balances the successful CoInitializeEx in run.
        unsafe { CoUninitialize() }
    }
}
struct Player {
    ready: std::rc::Rc<std::cell::Cell<Option<bool>>>,
    controller: ICoreWebView2Controller,
    web: ICoreWebView2,
    window: Window,
    args: StartArgs,
    /// Shared with the process-failure handler.
    paused: std::rc::Rc<std::cell::Cell<bool>>,
    /// The core asked for `visible:false`; independent of pause.
    hidden: bool,
    /// What the volume setting asks for. A paused page is muted whatever it says.
    muted: bool,
    loaded: bool,
    pending: Vec<IpcMessage>,
    track: Option<Value>,
    deferred: Vec<String>,
    restore_pending: bool,
    reload_pending: bool,
}
impl Player {
    fn close(&mut self) -> Result<()> {
        self.drop_still();
        CONTROLLERS.with(|map| {
            map.borrow_mut().remove(&(self.window.0.0 as isize));
        });
        // SAFETY: closes the controller on its owning STA before destroying the window.
        unsafe {
            self.controller.Close()?;
        }
        self.window.close()
    }
}
impl Drop for Player {
    fn drop(&mut self) {
        self.drop_still();
        CONTROLLERS.with(|map| {
            map.borrow_mut().remove(&(self.window.0.0 as isize));
        });
        // SAFETY: controller belongs to this STA and closes before its parent window.
        unsafe {
            let _ = self.controller.Close();
        }
    }
}

fn close_on_input_end(
    players: &mut HashMap<String, Player>,
    mirrors: &mut HashMap<String, Mirror>,
) {
    #[cfg(debug_assertions)]
    if std::env::var_os("LIVELY_WEB_TEST_SHUTDOWN").is_some() {
        log(&None, "Closing input");
    }
    use std::{
        collections::hash_map::Entry,
        os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
        rc::Rc,
    };
    use windows::Win32::System::Threading::{CreateEventW, INFINITE, SetEvent};

    let mut exits = HashMap::new();
    // SAFETY: environment event subscriptions, controller closure and the COM message pump
    // are all on the owning STA. Each callback owns a reference to its Win32 event handle.
    unsafe {
        for p in players.values() {
            let Ok(env) = p
                .web
                .cast::<ICoreWebView2_2>()
                .and_then(|web| web.Environment())
                .and_then(|env| env.cast::<ICoreWebView2Environment5>())
            else {
                continue;
            };
            if let Entry::Vacant(entry) = exits.entry(env.as_raw()) {
                let Ok(event) = CreateEventW(None, true, false, PCWSTR::null()) else {
                    continue;
                };
                let event = Rc::new(OwnedHandle::from_raw_handle(event.0));
                let signal = event.clone();
                #[cfg(debug_assertions)]
                let started = Instant::now();
                let handler = BrowserProcessExitedEventHandler::create(Box::new(move |_, _| {
                    #[cfg(debug_assertions)]
                    if std::env::var_os("LIVELY_WEB_TEST_SHUTDOWN").is_some() {
                        emit(
                            &None,
                            json!({"Type":1,"Category":0,"Message":"BrowserProcessExited",
                            "ElapsedMs":started.elapsed().as_millis()}),
                        );
                    }
                    SetEvent(HANDLE(signal.as_raw_handle()))
                }));
                let mut token = 0;
                if env.add_BrowserProcessExited(&handler, &mut token).is_ok() {
                    entry.insert((env, token, event));
                }
            }
        }
        mirrors.clear();
        players.clear();
        let mut handles: Vec<_> = exits
            .values()
            .map(|(_, _, event)| HANDLE(event.as_raw_handle()))
            .collect();
        if !handles.is_empty() {
            // CoWaitForMultipleHandles returns CO_E_NOT_SUPPORTED on this STA,
            // including with wait-any. Use the native window/event wait instead,
            // so WebView2 can actually deliver BrowserProcessExited before exit.
            // These environments reserve their profiles exclusively for this host.
            // Await their actual teardown instead of abandoning browser children at
            // an arbitrary cutoff (even two seconds expires under build load).
            // The core's job and exit deadline still bound a hung runtime externally.
            while !handles.is_empty() {
                let result = MsgWaitForMultipleObjectsEx(
                    Some(&handles),
                    INFINITE,
                    QS_ALLINPUT,
                    MWMO_INPUTAVAILABLE,
                );
                let index = result.0.wrapping_sub(WAIT_OBJECT_0.0) as usize;
                if index < handles.len() {
                    handles.swap_remove(index);
                } else if index == handles.len() {
                    let mut message = MSG::default();
                    while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                        let _ = TranslateMessage(&message);
                        DispatchMessageW(&message);
                    }
                } else {
                    break;
                }
            }
        }
        for (env, token, _) in exits.into_values() {
            let _ = env.remove_BrowserProcessExited(token);
        }
    }
}

extern "system" fn wndproc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if m == WM_QUERYENDSESSION {
        // The core closes the player when the session ends; do not hold up the logoff.
        return LRESULT(1);
    }
    if m == WM_SIZE {
        let controller = CONTROLLERS.with(|map| map.borrow().get(&(h.0 as isize)).cloned());
        let mirror_thumb = MIRRORS.with(|map| map.borrow().get(&(h.0 as isize)).copied());
        if controller.is_some() || mirror_thumb.is_some() {
            // SAFETY: callbacks, controllers, and thumbnails live on this same UI thread; rect is writable.
            unsafe {
                let mut rect = RECT::default();
                if GetClientRect(h, &mut rect).is_ok() {
                    if let Some(c) = controller {
                        let _ = c.SetBounds(rect);
                    }
                    if let Some(thumb) = mirror_thumb
                        && rect.right > rect.left
                        && rect.bottom > rect.top
                    {
                        use windows::Win32::Graphics::Dwm::*;
                        let _ = DwmUpdateThumbnailProperties(
                            thumb,
                            &DWM_THUMBNAIL_PROPERTIES {
                                dwFlags: DWM_TNP_RECTDESTINATION,
                                rcDestination: rect,
                                ..Default::default()
                            },
                        );
                    }
                }
            }
        }
    }
    if m == WM_DPICHANGED && l.0 != 0 {
        let tracked = CONTROLLERS.with(|map| map.borrow().contains_key(&(h.0 as isize)))
            || MIRRORS.with(|map| map.borrow().contains_key(&(h.0 as isize)));
        if tracked {
            // SAFETY: Windows passes a valid system-suggested RECT* in lParam for WM_DPICHANGED.
            unsafe {
                let suggested = *(l.0 as *const RECT);
                let cx = suggested.right - suggested.left;
                let cy = suggested.bottom - suggested.top;
                if cx > 0 && cy > 0 {
                    let _ = SetWindowPos(
                        h,
                        None,
                        suggested.left,
                        suggested.top,
                        cx,
                        cy,
                        SWP_NOZORDER | SWP_NOACTIVATE,
                    );
                }
            }
        }
    }
    if m == WM_ERASEBKGND {
        use windows::Win32::Graphics::Gdi::*;
        // SAFETY: WM_ERASEBKGND supplies a live HDC; brush and RECT are locally owned.
        unsafe {
            if STILLS.with(|map| {
                map.borrow()
                    .get(&(h.0 as isize))
                    .is_some_and(|still| still.paint(h, HDC(w.0 as _)).is_ok())
            }) {
                return LRESULT(1);
            }
            let color = GetWindowLongPtrW(h, GWLP_USERDATA) as u32;
            let brush = CreateSolidBrush(COLORREF(color));
            if !brush.is_invalid() {
                let mut rect = RECT::default();
                let _ = GetClientRect(h, &mut rect);
                FillRect(HDC(w.0 as _), &rect, brush);
                let _ = DeleteObject(brush.into());
                return LRESULT(1);
            }
        }
    }
    // SAFETY: forwards the unchanged window message to the system procedure.
    unsafe { DefWindowProcW(h, m, w, l) }
}
fn eval(web: &ICoreWebView2, code: &str) -> Result<String> {
    let web = web.clone();
    let code = code.to_owned();
    let (tx, rx) = mpsc::channel();
    ExecuteScriptCompletedHandler::wait_for_async_operation(
        Box::new(move |handler| {
            // SAFETY: called on the owning STA with live strings and callback.
            unsafe {
                web.ExecuteScript(&wide(&code), &handler)
                    .map_err(Into::into)
            }
        }),
        Box::new(move |hr, result| {
            let _ = tx.send(hr.map(|_| result));
            Ok(())
        }),
    )?;
    Ok(rx.recv()??)
}
/// Run a script without waiting for it, as upstream does for callbacks. Waiting would let
/// one wallpaper stuck in a script stall every other one and the close messages.
/// WebView2 runs queued scripts in order.
fn post(web: &ICoreWebView2, code: &str) -> Result<()> {
    let handler = ExecuteScriptCompletedHandler::create(Box::new(|_, _| Ok(())));
    // SAFETY: called on the owning STA; WebView2 copies the string before returning.
    unsafe { web.ExecuteScript(&wide(code), &handler)? };
    Ok(())
}
fn devtools(web: &ICoreWebView2, method: &str, params: &str) -> Result<String> {
    let web = web.clone();
    let method = method.to_owned();
    let params = params.to_owned();
    let (tx, rx) = mpsc::channel();
    CallDevToolsProtocolMethodCompletedHandler::wait_for_async_operation(
        Box::new(move |handler| {
            // SAFETY: all COM values are STA-local and inputs remain live through the call.
            unsafe {
                web.CallDevToolsProtocolMethod(&wide(&method), &wide(&params), &handler)
                    .map_err(Into::into)
            }
        }),
        Box::new(move |hr, result| {
            let _ = tx.send(hr.map(|_| result));
            Ok(())
        }),
    )?;
    Ok(rx.recv()??)
}
fn suspend(web: &ICoreWebView2) -> Result<()> {
    let suspend_web = web.cast::<ICoreWebView2_3>()?;
    let (tx, rx) = mpsc::channel();
    TrySuspendCompletedHandler::wait_for_async_operation(
        Box::new(move |handler| {
            // SAFETY: suspension and its completion callback run on the owning STA.
            unsafe { suspend_web.TrySuspend(&handler).map_err(Into::into) }
        }),
        Box::new(move |hr, success| {
            let _ = tx.send(hr.map(|_| success));
            Ok(())
        }),
    )?;
    if !rx.recv()?? {
        return Err(anyhow!("WebView2 refused TrySuspend"));
    }
    Ok(())
}
fn memory_target(web: &ICoreWebView2, low: bool) -> Result<()> {
    if let Ok(web) = web.cast::<ICoreWebView2_19>() {
        // SAFETY: optional memory hint on the WebView's owning STA.
        unsafe {
            web.SetMemoryUsageTargetLevel(if low {
                COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW
            } else {
                COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL
            })?;
        }
    }
    Ok(())
}
fn environment(args: &StartArgs) -> Result<ICoreWebView2Environment> {
    let options = CoreWebView2EnvironmentOptions::default();
    let flags = browser_arguments(&args.flags());
    // SAFETY: options are not shared and remain on this STA.
    unsafe {
        options.set_additional_browser_arguments(flags);
        // The shared host owns every controller in this profile, so shutdown can
        // await its browser without waiting for another application's WebViews.
        options.set_exclusive_user_data_folder_access(true);
    }
    let options: ICoreWebView2EnvironmentOptions = options.into();
    let root = args
        .wallpaper_user_data
        .as_ref()
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::env::temp_dir().join(format!("lively-web-{}", std::process::id())));
    let folder = wide(&root.to_string_lossy());
    let (tx, rx) = mpsc::channel();
    CreateCoreWebView2EnvironmentCompletedHandler::wait_for_async_operation(
        Box::new(move |handler| {
            // SAFETY: valid options, folder and completion handler on the initialized STA.
            unsafe {
                CreateCoreWebView2EnvironmentWithOptions(
                    PCWSTR::null(),
                    &folder,
                    &options,
                    &handler,
                )
                .map_err(Into::into)
            }
        }),
        Box::new(move |hr, env| {
            let _ =
                tx.send(hr.and_then(|_| env.ok_or_else(|| windows::core::Error::from(E_POINTER))));
            Ok(())
        }),
    )?;
    let environment = rx.recv()??;
    let mut version = windows::core::PWSTR::null();
    // SAFETY: a live environment on its STA; the returned string is freed by its wrapper.
    let version = unsafe {
        environment.BrowserVersionString(&mut version)?;
        CoTaskMemPWSTR::from(version).to_string()
    };
    write_browser_log(&None, "INFO", &format!("WebView2 {version}"));
    Ok(environment)
}
/// Writes the page's console messages and uncaught exceptions to the browser log.
fn log_console(web: &ICoreWebView2, id: &Option<String>) -> Result<()> {
    // SAFETY: COM calls and event registrations on the WebView's owning STA.
    unsafe {
        for event in ["Runtime.consoleAPICalled", "Runtime.exceptionThrown"] {
            let id = id.clone();
            web.GetDevToolsProtocolEventReceiver(&wide(event))?
                .add_DevToolsProtocolEventReceived(
                    &DevToolsProtocolEventReceivedEventHandler::create(Box::new(move |_, e| {
                        if let Some(e) = e {
                            let mut json = windows::core::PWSTR::null();
                            e.ParameterObjectAsJson(&mut json)?;
                            let json = CoTaskMemPWSTR::from(json).to_string();
                            if let Ok(value) = serde_json::from_str::<Value>(&json) {
                                let (kind, text) = console_entry(&value);
                                write_browser_log(&id, &kind, &text);
                            }
                        }
                        Ok(())
                    })),
                    &mut 0,
                )?;
        }
        web.CallDevToolsProtocolMethod(w!("Runtime.enable"), w!("{}"), None)?;
    }
    Ok(())
}
impl Player {
    fn create_window(args: &StartArgs) -> Result<(Window, i32, i32)> {
        args.validate()?;
        let (w, h) = args.size()?;
        // On the raised desktop of Windows 11 24H2 and later an attached window whose size never
        // changed costs the compositor about half as much again for each frame. So this one is a
        // little taller than its page until the core attaches it. The page does not hear of that.
        let spare = i32::from(!args.show);
        // SAFETY: creates a nonactivating top-level window on the initialized UI thread.
        let window = Window(unsafe {
            CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                w!("LivelyRustWeb"),
                w!("Lively Web"),
                WS_POPUP,
                -9999,
                0,
                w,
                h + spare,
                None,
                None,
                None,
                None,
            )?
        });
        let theme = match args.wallpaper_color_scheme.to_ascii_lowercase().as_str() {
            "light" => lively_models::AppTheme::Light,
            "dark" => lively_models::AppTheme::Dark,
            _ => lively_common::platform::system::windows_theme(),
        };
        let color = if theme == lively_models::AppTheme::Light {
            0xf0f0f0
        } else {
            0x1e1e1e
        };
        // SAFETY: this window's user-data slot is reserved for its RGB background color.
        unsafe {
            SetWindowLongPtrW(window.0, GWLP_USERDATA, color);
        }
        Ok((window, w, h))
    }
    fn from_controller(
        args: StartArgs,
        window: Window,
        w: i32,
        h: i32,
        controller: ICoreWebView2Controller,
        id: Option<String>,
    ) -> Result<Self> {
        // SAFETY: controller and all interfaces are used only on their owning STA.
        let web = unsafe {
            controller.SetBounds(RECT {
                left: 0,
                top: 0,
                right: w,
                bottom: h,
            })?;
            controller.SetIsVisible(true)?;
            controller.CoreWebView2()?
        };
        let player = Self {
            ready: Default::default(),
            controller,
            web,
            window,
            muted: args.wallpaper_volume == 0,
            args,
            paused: Default::default(),
            hidden: false,
            loaded: false,
            pending: Vec::new(),
            track: None,
            deferred: Vec::new(),
            restore_pending: false,
            reload_pending: false,
        };
        CONTROLLERS.with(|map| {
            map.borrow_mut()
                .insert(player.window.0.0 as isize, player.controller.clone());
        });
        player.setup(id)?;
        Ok(player)
    }
    fn create(args: StartArgs, env: ICoreWebView2Environment, id: Option<String>) -> Result<Self> {
        let (window, w, h) = Self::create_window(&args)?;
        let hwnd = window.0;
        let (tx, rx) = mpsc::channel();
        CreateCoreWebView2ControllerCompletedHandler::wait_for_async_operation(
            Box::new(move |handler| {
                // SAFETY: environment and parent are live on this STA.
                unsafe {
                    env.CreateCoreWebView2Controller(hwnd, &handler)
                        .map_err(Into::into)
                }
            }),
            Box::new(move |hr, c| {
                let _ = tx
                    .send(hr.and_then(|_| c.ok_or_else(|| windows::core::Error::from(E_POINTER))));
                Ok(())
            }),
        )?;
        let controller = rx.recv()??;
        Self::from_controller(args, window, w, h, controller, id)
    }
    /// Wait until the browser has given the still empty page the size it was asked for. The size
    /// arrives on its own time, and a local page can be faster on a busy computer. It would then
    /// start at the size of a browser window, and many wallpapers measure themselves only once.
    /// Scaled sizes are rounded more than once, so they may be a little off.
    fn wait_for_size(&self) -> Result<()> {
        let deadline = Instant::now() + Duration::from_secs(2);
        let (width, height) = self.args.size()?;
        let sized = format!(
            "Math.abs(innerWidth-{width}/devicePixelRatio)<3&&Math.abs(innerHeight-{height}/devicePixelRatio)<3"
        );
        loop {
            if eval(&self.web, &sized)? == "true" || Instant::now() > deadline {
                return Ok(());
            }
        }
    }
    fn restore(&self) -> Result<()> {
        if let Some(path) = &self.args.wallpaper_property {
            if path.is_empty() {
                return Ok(());
            }
            let properties = lively_models::from_slice(&std::fs::read(path)?)?;
            let mut scripts = Vec::new();
            lively_common::properties::apply_properties(&properties, self.root(), |key, value| {
                scripts.push(script("livelyPropertyListener", &[json!(key), value]));
                Ok(())
            })?;
            if let Some((last, rest)) = scripts.split_last() {
                for code in rest {
                    post(&self.web, code)?;
                }
                eval(&self.web, last)?;
            }
        }
        Ok(())
    }
    fn root(&self) -> &Path {
        Path::new(self.args.wallpaper_url.as_deref().unwrap_or(""))
            .parent()
            .unwrap_or(Path::new(""))
    }
    fn setup(&self, id: Option<String>) -> Result<()> {
        // SAFETY: configuration and event registration stay on this WebView's STA.
        unsafe {
            self.web.cast::<ICoreWebView2_8>()?.SetIsMuted(self.muted)?;
            self.controller
                .cast::<ICoreWebView2Controller2>()?
                .SetDefaultBackgroundColor(COREWEBVIEW2_COLOR {
                    A: 0,
                    R: 0,
                    G: 0,
                    B: 0,
                })?;
            if let Some(scale) = self.args.wallpaper_scale {
                let c = self.controller.cast::<ICoreWebView2Controller3>()?;
                c.SetShouldDetectMonitorScaleChanges(false)?;
                c.SetRasterizationScale(scale)?;
            }
            let scheme = match self
                .args
                .wallpaper_color_scheme
                .to_ascii_lowercase()
                .as_str()
            {
                "dark" => COREWEBVIEW2_PREFERRED_COLOR_SCHEME_DARK,
                "light" => COREWEBVIEW2_PREFERRED_COLOR_SCHEME_LIGHT,
                _ => COREWEBVIEW2_PREFERRED_COLOR_SCHEME_AUTO,
            };
            let profile = self.web.cast::<ICoreWebView2_13>()?.Profile()?;
            profile.SetPreferredColorScheme(scheme)?;
            // Downloads are cancelled below; should one ever start, it stays out of the
            // user's Downloads folder.
            let mut folder = windows::core::PWSTR::null();
            profile.ProfilePath(&mut folder)?;
            let folder = CoTaskMemPWSTR::from(folder).to_string();
            profile.SetDefaultDownloadFolderPath(&wide(&format!("{folder}\\Downloads")))?;
            let debugging = self.args.debugging();
            let settings = self.web.Settings()?;
            settings.SetAreDevToolsEnabled(debugging)?;
            settings.SetAreDefaultContextMenusEnabled(debugging)?;
            settings
                .cast::<ICoreWebView2Settings3>()?
                .SetAreBrowserAcceleratorKeysEnabled(debugging)?;
            if debugging {
                #[cfg(debug_assertions)]
                if trace_external_windows() {
                    log(&id, "OpenDevToolsWindow");
                } else {
                    self.web.OpenDevToolsWindow()?;
                }
                #[cfg(not(debug_assertions))]
                self.web.OpenDevToolsWindow()?;
            }
            let mut token = 0;
            let hwnd = self.window.0.0 as usize;
            self.web.add_DocumentTitleChanged(
                &DocumentTitleChangedEventHandler::create(Box::new(move |web, _| {
                    if let Some(web) = web {
                        let mut title = windows::core::PWSTR::null();
                        web.DocumentTitle(&mut title)?;
                        let title = CoTaskMemPWSTR::from(title);
                        SetWindowTextW(HWND(hwnd as _), *title.as_ref().as_pcwstr())?;
                    }
                    Ok(())
                })),
                &mut token,
            )?;
            if BROWSER_LOG.lock().is_ok_and(|log| log.is_some()) {
                log_console(&self.web, &id)?;
            }
            let in_view = self.args.wallpaper_popups_in_view;
            let superseded = std::rc::Rc::new(std::cell::Cell::new(false));
            let popup_superseded = superseded.clone();
            #[cfg(debug_assertions)]
            let report = id.clone();
            self.web.add_NewWindowRequested(
                &NewWindowRequestedEventHandler::create(Box::new(move |web, e| {
                    if let Some(e) = e {
                        e.SetHandled(true)?;
                        let mut uri = windows::core::PWSTR::null();
                        e.Uri(&mut uri)?;
                        let uri = CoTaskMemPWSTR::from(uri).to_string();
                        let mut initiated = windows::core::BOOL::default();
                        e.IsUserInitiated(&mut initiated)?;
                        if in_view {
                            if let Some(web) = web {
                                popup_superseded.set(true);
                                web.Navigate(&wide(&uri))?;
                            }
                        } else if initiated.as_bool()
                            && let Some(link) = browser_link(&uri)
                            && let Err(err) =
                                lively_common::links::sanitize_url(&link).and_then(|url| {
                                    #[cfg(debug_assertions)]
                                    if trace_external_windows() {
                                        log(&report, format!("open_browser: {url}"));
                                        return Ok(());
                                    }
                                    lively_common::platform::open_browser(&url)
                                })
                        {
                            error(&None, err);
                        }
                    }
                    Ok(())
                })),
                &mut token,
            )?;
            self.web.cast::<ICoreWebView2_4>()?.add_DownloadStarting(
                &DownloadStartingEventHandler::create(Box::new(|_, e| {
                    if let Some(e) = e {
                        e.SetCancel(true)?;
                    }
                    Ok(())
                })),
                &mut token,
            )?;
            let report = id.clone();
            let paused = self.paused.clone();
            self.web.add_ProcessFailed(
                &ProcessFailedEventHandler::create(Box::new(move |_, e| {
                    let mut kind = COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED;
                    if let Some(e) = e {
                        e.ProcessFailedKind(&mut kind)?;
                    }
                    // A paused page does not answer; upstream ignores that too.
                    if !(paused.get()
                        && kind == COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_UNRESPONSIVE)
                    {
                        error(&report, format!("WebView2 process failed: {kind:?}"));
                    }
                    Ok(())
                })),
                &mut token,
            )?;
            let c = self.controller.cast::<ICoreWebView2Controller2>()?;
            let ready = self.ready.clone();
            let report = id.clone();
            let online = (self.args.wallpaper_type == "online")
                .then(|| self.args.wallpaper_url.clone().unwrap_or_default());
            let showing_error = std::rc::Rc::new(std::cell::Cell::new(false));
            self.web.add_NavigationCompleted(
                &NavigationCompletedEventHandler::create(Box::new(move |web, args| {
                    c.SetDefaultBackgroundColor(COREWEBVIEW2_COLOR {
                        A: 255,
                        R: 255,
                        G: 255,
                        B: 255,
                    })?;
                    let mut success = windows::core::BOOL::default();
                    if let Some(args) = args {
                        args.IsSuccess(&mut success)?;
                        if !success.as_bool() {
                            let mut status = COREWEBVIEW2_WEB_ERROR_STATUS_UNKNOWN;
                            args.WebErrorStatus(&mut status)?;
                            // Another navigation replaced this one; its own result follows.
                            if status == COREWEBVIEW2_WEB_ERROR_STATUS_OPERATION_CANCELED
                                || (status == COREWEBVIEW2_WEB_ERROR_STATUS_CONNECTION_ABORTED
                                    && superseded.replace(false))
                            {
                                return Ok(());
                            }
                            let mut http = 0;
                            args.cast::<ICoreWebView2NavigationCompletedEventArgs2>()?
                                .HttpStatusCode(&mut http)?;
                            if let Some(url) = &online {
                                if http != 0 {
                                    // The server answered with its own error page: show it.
                                    success = true.into();
                                } else if !showing_error.replace(true)
                                    && let Some(web) = web
                                {
                                    log(&report, format!("WebView navigation failed: {status:?}"));
                                    // Its completion reports the wallpaper as loaded, so
                                    // that the core keeps it on screen.
                                    let page = error_page(url, &format!("{status:?}"));
                                    return web.NavigateToString(&wide(&page));
                                }
                            } else {
                                error(&report, format!("WebView navigation failed: {status:?}"));
                            }
                        } else {
                            superseded.set(false);
                            showing_error.set(false);
                        }
                    }
                    ready.set(Some(success.as_bool()));
                    Ok(())
                })),
                &mut token,
            )?;
            if self.args.fps.is_some() || self.args.measure_frames {
                let code = include_str!("frames.js")
                    .replace("__FPS__", &self.args.fps.unwrap_or(0).to_string())
                    .replace(
                        "__MEASURE__",
                        if self.args.measure_frames {
                            "true"
                        } else {
                            "false"
                        },
                    );
                let web = self.web.clone();
                AddScriptToExecuteOnDocumentCreatedCompletedHandler::wait_for_async_operation(
                    Box::new(move |h| {
                        web.AddScriptToExecuteOnDocumentCreated(&wide(&code), &h)
                            .map_err(Into::into)
                    }),
                    Box::new(|hr, _| hr),
                )?;
            }
            let url = self.args.wallpaper_url.as_deref().context("missing URL")?;
            if self.args.wallpaper_type == "local" {
                self.wait_for_size()?;
                let file = std::path::absolute(Path::new(url))?;
                let host = format!(
                    "{}.localhost",
                    lively_common::links::stable_host_name(Path::new(url))
                );
                self.web
                    .cast::<ICoreWebView2_3>()?
                    .SetVirtualHostNameToFolderMapping(
                        &wide(&host),
                        &wide(&file.parent().context("no directory")?.to_string_lossy()),
                        COREWEBVIEW2_HOST_RESOURCE_ACCESS_KIND_ALLOW,
                    )?;
                let name = file.file_name().context("no filename")?.to_string_lossy();
                self.web.Navigate(&wide(&local_url(&host, &name)))?;
            } else {
                let target = match online_target(url) {
                    Target::Youtube(target) => {
                        self.web.AddWebResourceRequestedFilter(
                            w!("*youtube.com/*"),
                            COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL,
                        )?;
                        self.web.add_WebResourceRequested(
                            &WebResourceRequestedEventHandler::create(Box::new(|_, e| {
                                if let Some(e) = e {
                                    let headers = e.Request()?.Headers()?;
                                    let mut present = windows::core::BOOL::default();
                                    headers.Contains(w!("Referer"), &mut present)?;
                                    if !present.as_bool() {
                                        headers
                                            .SetHeader(w!("Referer"), w!("https://localhost/"))?;
                                    }
                                }
                                Ok(())
                            })),
                            &mut token,
                        )?;
                        target
                    }
                    Target::Shadertoy(target) | Target::Page(target) => target,
                };
                #[cfg(debug_assertions)]
                if let Some(file) = std::env::var_os("LIVELY_WEB_TEST_ONLINE_PAGE") {
                    serve_test_document(&self.web, id.clone(), Path::new(&file))?;
                }
                self.web.Navigate(&wide(&target))?;
            }
            if self.args.show {
                SetWindowPos(
                    self.window.0,
                    Some(HWND_BOTTOM),
                    self.args.window_x,
                    0,
                    0,
                    0,
                    SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
                )?;
            }
        }
        emit(&id, json!({"Type":0,"Hwnd":self.window.0.0 as i64}));
        Ok(())
    }
    fn show_controller(&self, visible: bool) -> Result<()> {
        // SAFETY: changes only this controller on its owning STA.
        unsafe { self.controller.SetIsVisible(visible)? };
        Ok(())
    }
    fn mute(&self, muted: bool) -> Result<()> {
        // SAFETY: STA-local WebView interface.
        unsafe { self.web.cast::<ICoreWebView2_8>()?.SetIsMuted(muted)? };
        Ok(())
    }
    /// `visible:false` and pause both hide the page; only when neither holds is it shown.
    /// Showing a suspended page would resume it, so a paused page stays hidden.
    fn set_visible(&mut self, visible: bool) -> Result<()> {
        let became_visible = self.hidden && visible;
        let paused = self.paused.get();
        if !paused {
            self.show_controller(visible)?;
            memory_target(&self.web, !visible)?;
        }
        self.hidden = !visible;
        if became_visible && !paused && self.loaded && self.args.wallpaper_system_nowplaying {
            post(&self.web, &self.current_track_script())?;
        }
        Ok(())
    }
    fn current_track_script(&self) -> String {
        let track = self.track.as_ref().unwrap_or(&Value::Null);
        script("livelyCurrentTrack", &[json!(track.to_string())])
    }
    fn pause(&mut self, id: &Option<String>) -> Result<()> {
        if self.paused.get() {
            return Ok(());
        }
        // A hidden page draws nothing, so the window shows the page's last frame meanwhile.
        if !self.hidden
            && let Err(e) = self.keep_still()
        {
            log(id, format!("last frame not kept: {e:#}"));
        }
        // Close the frame boundary before the page is told it is paused.
        self.show_controller(false)?;
        self.mute(true)?;
        if self.args.pauses_media() {
            eval(
                &self.web,
                "document.querySelectorAll('video,audio').forEach(e=>e.pause())",
            )?;
        }
        if self.args.wallpaper_pause_event {
            eval(&self.web, &playback_script(true))?;
        }
        self.paused.set(true);
        if let Err(e) = suspend(&self.web) {
            memory_target(&self.web, true)?;
            // WebView2 refuses while, for one, the page produces audio. Hidden and muted it
            // draws nothing and is not heard, so it stays paused.
            log(id, format!("page not suspended: {e}"));
        }
        Ok(())
    }
    fn drop_still(&self) {
        STILLS.with(|map| map.borrow_mut().remove(&(self.window.0.0 as isize)));
    }
    /// Paint the page's last frame on the window below the page.
    fn keep_still(&self) -> Result<()> {
        use windows::Win32::Graphics::Gdi::*;
        let window = self.window.0;
        let still = crate::still::Still::capture(window)?;
        STILLS.with(|map| map.borrow_mut().insert(window.0 as isize, still));
        self.renew_surface()?;
        // SAFETY: repaints this owned window on its UI thread.
        let painted = unsafe {
            RedrawWindow(
                Some(window),
                None,
                None,
                RDW_INVALIDATE | RDW_ERASE | RDW_UPDATENOW | RDW_NOCHILDREN,
            )
        };
        anyhow::ensure!(painted.as_bool(), "RedrawWindow failed");
        // Have the picture on screen before the page goes, or the background shows for a moment.
        // SAFETY: both calls only wait for drawing already requested.
        unsafe {
            let _ = GdiFlush();
            windows::Win32::Graphics::Dwm::DwmFlush()?;
        }
        Ok(())
    }
    /// On the raised desktop of Windows 11 24H2 and later the attached window has no surface to
    /// show what is painted on it until its size changes. The page does not hear of this change.
    fn renew_surface(&self) -> Result<()> {
        let window = self.window.0;
        let key = window.0 as isize;
        let controller = CONTROLLERS.with(|map| map.borrow_mut().remove(&key));
        let mut rect = RECT::default();
        // SAFETY: resizes this owned window on its UI thread; rect is writable.
        let result = unsafe {
            GetWindowRect(window, &mut rect).and_then(|()| {
                let (width, height) = (rect.right - rect.left, rect.bottom - rect.top);
                let flags = SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE;
                SetWindowPos(window, None, 0, 0, width, height + 1, flags)?;
                SetWindowPos(window, None, 0, 0, width, height, flags)
            })
        };
        if let Some(controller) = controller {
            CONTROLLERS.with(|map| map.borrow_mut().insert(key, controller));
        }
        Ok(result?)
    }
    fn resume(&mut self) -> Result<()> {
        if !self.paused.get() {
            return Ok(());
        }
        // The window keeps showing the picture until the page draws over it.
        self.drop_still();
        // SAFETY: resume this WebView on its STA before making it visible.
        unsafe { self.web.cast::<ICoreWebView2_3>()?.Resume()? };
        memory_target(&self.web, self.hidden)?;
        self.paused.set(false);
        self.mute(self.muted)?;
        if std::mem::take(&mut self.reload_pending) {
            // The new page loads its properties and reports itself loaded again.
            self.deferred.clear();
            self.restore_pending = false;
            self.reload()?;
            return self.show_controller(!self.hidden);
        }
        if std::mem::take(&mut self.restore_pending) {
            self.restore()?;
        }
        for code in std::mem::take(&mut self.deferred) {
            eval(&self.web, &code)?;
        }
        if self.args.pauses_media() {
            eval(
                &self.web,
                "document.querySelectorAll('video,audio').forEach(e=>e.play().catch(()=>{}))",
            )?;
        }
        if self.args.wallpaper_pause_event {
            eval(&self.web, &playback_script(false))?;
        }
        // Upstream sends the current track again, `null` when there is none.
        if self.args.wallpaper_system_nowplaying && !self.hidden {
            eval(&self.web, &self.current_track_script())?;
        }
        // Let the page finish restoring state and handling the resume before it can draw.
        self.show_controller(!self.hidden)
    }
    /// Reload without the cache, as upstream's CefSharp player does.
    fn reload(&self) -> Result<()> {
        let handler = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(|_, _| Ok(())));
        // SAFETY: called on the owning STA with live strings.
        unsafe {
            self.web.CallDevToolsProtocolMethod(
                w!("Page.reload"),
                w!("{\"ignoreCache\":true}"),
                &handler,
            )?;
        }
        Ok(())
    }
    fn state(&self) -> Result<Value> {
        let flag = |read: &dyn Fn(*mut windows::core::BOOL) -> windows::core::Result<()>| {
            let mut value = windows::core::BOOL::default();
            read(&mut value).map(|()| value.as_bool())
        };
        // SAFETY: read-only getters on this STA's objects with writable out parameters.
        unsafe {
            let settings = self.web.Settings()?;
            let keys = settings.cast::<ICoreWebView2Settings3>()?;
            let audio = self.web.cast::<ICoreWebView2_8>()?;
            let memory = if let Ok(web) = self.web.cast::<ICoreWebView2_19>() {
                let mut level = COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL;
                web.MemoryUsageTargetLevel(&mut level)?;
                Some(if level == COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW {
                    "low"
                } else {
                    "normal"
                })
            } else {
                None
            };
            Ok(json!({
                "paused": self.paused.get(),
                "memoryTarget": memory,
                "visible": flag(&|v| self.controller.IsVisible(v))?,
                "muted": flag(&|v| audio.IsMuted(v))?,
                "devTools": flag(&|v| settings.AreDevToolsEnabled(v))?,
                "contextMenus": flag(&|v| settings.AreDefaultContextMenusEnabled(v))?,
                "acceleratorKeys": flag(&|v| keys.AreBrowserAcceleratorKeysEnabled(v))?,
            }))
        }
    }
    fn message(&mut self, msg: IpcMessage, id: &Option<String>) -> Result<()> {
        let telemetry = match &msg {
            IpcMessage::LivelySystemInformation(_) => Some(self.args.wallpaper_system_information),
            IpcMessage::LivelySystemNowPlaying(_) => Some(self.args.wallpaper_system_nowplaying),
            _ => None,
        };
        if telemetry == Some(false) {
            return Ok(());
        }
        if !self.loaded {
            self.pending.push(msg);
            return Ok(());
        }
        if let IpcMessage::LivelySystemNowPlaying(track) = &msg {
            self.track = Some(serde_json::to_value(&track.info)?);
        }
        if telemetry.is_some() && (self.paused.get() || self.hidden) {
            return Ok(());
        }
        if let Some(code) = message_script(&msg, self.root())? {
            if !self.paused.get() && (telemetry.is_none() || !self.hidden) {
                post(&self.web, &code)?;
            } else if telemetry.is_none() {
                self.deferred.push(code);
            }
            return Ok(());
        }
        match msg {
            IpcMessage::LivelyButton(b) if b.is_default => {
                if self.paused.get() {
                    self.restore_pending = true
                } else {
                    self.restore()?;
                }
            }
            IpcMessage::LivelySuspendCmd(_) => self.pause(id)?,
            IpcMessage::LivelyResumeCmd(_) => self.resume()?,
            IpcMessage::LivelyVolumeCmd(v) => {
                self.muted = v.volume == 0;
                if !self.paused.get() {
                    self.mute(self.muted)?;
                }
            }
            IpcMessage::LivelyReloadCmd(_) => {
                if self.paused.get() {
                    self.reload_pending = true;
                } else {
                    self.reload()?;
                }
            }
            IpcMessage::LivelyScreenshotCmd(s) => {
                let Some(path) = s.file_path else {
                    emit(id, json!({"Type":3,"FileName":null,"Success":false}));
                    return Err(anyhow!("missing screenshot path"));
                };
                let result = (|| -> Result<bool> {
                    let f = match s.format {
                        lively_models::ScreenshotFormat::jpeg => "jpeg",
                        lively_models::ScreenshotFormat::webp => "webp",
                        _ => "png",
                    };
                    // A suspended or hidden page never completes Page.captureScreenshot.
                    // Wake only for capture, preserving logical pause and its events.
                    let paused = self.paused.get();
                    let wake = paused || self.hidden;
                    if paused {
                        // SAFETY: resume this STA-local WebView before requesting its frame.
                        unsafe { self.web.cast::<ICoreWebView2_3>()?.Resume()? };
                    }
                    let captured = (|| -> Result<String> {
                        if wake {
                            memory_target(&self.web, false)?;
                            self.show_controller(true)?;
                        }
                        devtools(
                            &self.web,
                            "Page.captureScreenshot",
                            &json!({"format":f}).to_string(),
                        )
                    })();
                    if wake {
                        self.show_controller(false)?;
                        if !paused {
                            memory_target(&self.web, true)?;
                        }
                    }
                    if paused && let Err(e) = suspend(&self.web) {
                        memory_target(&self.web, true)?;
                        log(id, format!("page not suspended: {e}"));
                    }
                    let result = captured?;
                    let v: Value = serde_json::from_str(&result)?;
                    use base64::Engine;
                    let data = base64::engine::general_purpose::STANDARD
                        .decode(v["data"].as_str().context("missing image data")?)?;
                    let nonuniform = if self.args.measure_frames {
                        let img = image::load_from_memory(&data)?.to_rgba8();
                        let first = img.get_pixel(0, 0);
                        img.pixels().any(|p| p != first)
                    } else {
                        false
                    };
                    if s.format == lively_models::ScreenshotFormat::bmp {
                        image::load_from_memory(&data)?
                            .save_with_format(&path, image::ImageFormat::Bmp)?;
                    } else {
                        std::fs::write(&path, data)?;
                    }
                    Ok(nonuniform)
                })();
                emit(
                    id,
                    json!({"Type":3,"FileName":Path::new(&path).file_name().map(|s|s.to_string_lossy()),"Success":result.is_ok(),"NonUniform":result.as_ref().copied().unwrap_or(false)}),
                );
                result?;
            }
            IpcMessage::Unknown(_) => {}
            _ => {}
        }
        Ok(())
    }
}
pub fn run(args: StartArgs) -> Result<()> {
    let browser_log = args
        .browser_log
        .as_deref()
        .map(std::path::absolute)
        .transpose()?;
    if let Some(path) = &browser_log {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let file = std::fs::File::create(path)
            .with_context(|| format!("creating browser log {}", path.display()))?;
        *BROWSER_LOG.lock().unwrap_or_else(|e| e.into_inner()) = Some(BrowserLog {
            file,
            left: BROWSER_LOG_LIMIT,
        });
    }
    enable_dpi_awareness();
    // SAFETY: main thread initializes and owns the COM STA until all players drop.
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(wndproc),
            lpszClassName: w!("LivelyRustWeb"),
            ..Default::default()
        });
    }
    let _apartment = Apartment;
    struct PendingCreate {
        seq: u64,
        window: Window,
        w: i32,
        h: i32,
        args: StartArgs,
        pending_messages: Vec<IpcMessage>,
        pending_visible: Option<bool>,
        cancelled: bool,
    }
    let mut environments: HashMap<(Option<String>, String), ICoreWebView2Environment> =
        HashMap::new();
    // Declare players before mirrors so mirrors always drop and unregister before source windows.
    let mut players = HashMap::new();
    let mut creating: HashMap<String, PendingCreate> = HashMap::new();
    let mut create_seq: u64 = 0;
    let mut mirrors: HashMap<String, Mirror> = HashMap::new();
    type CreatedController = (String, u64, windows::core::Result<ICoreWebView2Controller>);
    let created_controllers: std::rc::Rc<std::cell::RefCell<Vec<CreatedController>>> =
        Default::default();
    if !args.multi {
        let env = environment(&args)?;
        players.insert(String::new(), Player::create(args.clone(), env, None)?);
    }
    let (tx, rx) = mpsc::channel();
    // SAFETY: creating a hidden message-only notification window on this thread.
    let wake = Window(unsafe {
        CreateWindowExW(
            Default::default(),
            w!("LivelyRustWeb"),
            w!("IPC"),
            Default::default(),
            0,
            0,
            0,
            0,
            Some(HWND_MESSAGE),
            None,
            None,
            None,
        )?
    });
    let hwnd = wake.0.0 as usize;
    std::thread::spawn(move || {
        for line in io::stdin().lock().lines() {
            if tx.send(Some(line)).is_err() {
                return;
            } // SAFETY: posts only a wakeup; the HWND is never dereferenced by this reader thread.
            unsafe {
                let _ = PostMessageW(Some(HWND(hwnd as _)), WM_APP, WPARAM(0), LPARAM(0));
            }
        }
        let _ = tx.send(None); // SAFETY: same non-owning wakeup, with no pointers in the message.
        unsafe {
            let _ = PostMessageW(Some(HWND(hwnd as _)), WM_APP, WPARAM(0), LPARAM(0));
        }
    });
    loop {
        let mut m = MSG::default(); // SAFETY: standard Win32 message pump on the owning thread.
        unsafe {
            let status = GetMessageW(&mut m, None, 0, 0).0;
            if status == -1 {
                return Err(windows::core::Error::from_thread().into());
            }
            if status == 0 {
                break;
            }
            let _ = TranslateMessage(&m);
            DispatchMessageW(&m);
        }
        // WebView2 calls below pump messages, which can complete another page's
        // navigation or consume the reader's wake-up. Repeat until a pass finds nothing.
        loop {
            let mut worked = false;
            let completed = std::mem::take(&mut *created_controllers.borrow_mut());
            for (key, seq, controller) in completed {
                worked = true;
                if creating.get(&key).is_some_and(|p| p.seq == seq) {
                    let mut pending = creating.remove(&key).expect("checked pending create");
                    if pending.cancelled {
                        if let Ok(controller) = controller {
                            // SAFETY: close on the owning STA before destroying the parent HWND.
                            unsafe { controller.Close()? };
                        }
                        pending.window.close()?;
                        emit_closed(&key, false);
                        continue;
                    }
                    let id = Some(key.clone());
                    let built = controller.map_err(anyhow::Error::from).and_then(|c| {
                        let mut p = Player::from_controller(
                            pending.args,
                            pending.window,
                            pending.w,
                            pending.h,
                            c,
                            id.clone(),
                        )?;
                        if let Some(visible) = pending.pending_visible {
                            p.set_visible(visible)?;
                        }
                        p.pending.extend(pending.pending_messages);
                        Ok(p)
                    });
                    match built {
                        Ok(p) => {
                            players.insert(key, p);
                        }
                        Err(err) => error(&id, err),
                    }
                } else {
                    if let Ok(controller) = controller {
                        // SAFETY: close an unexpected controller on its owning STA.
                        unsafe {
                            let _ = controller.Close();
                        }
                    }
                }
            }
            for (key, p) in &mut players {
                if let Some(success) = p.ready.take() {
                    worked = true;
                    let id = args.multi.then(|| key.clone());
                    if success {
                        if let Err(e) = p.restore() {
                            error(&id, e)
                        }
                        if matches!(
                            online_target(p.args.wallpaper_url.as_deref().unwrap_or("")),
                            Target::Shadertoy(_)
                        ) {
                            let _ = eval(&p.web, SHADERTOY_CLEANUP);
                        }
                    }
                    p.loaded = success;
                    emit(&id, json!({"Type":2,"Success":success}));
                    if success {
                        for msg in std::mem::take(&mut p.pending) {
                            if let Err(e) = p.message(msg, &id) {
                                error(&id, e);
                            }
                        }
                    }
                }
            }
            while let Ok(line) = rx.try_recv() {
                worked = true;
                let Some(line) = line else {
                    if !(players.is_empty() && creating.is_empty()) {
                        lively_common::platform::orphan::input_ended();
                    }
                    creating.clear();
                    close_on_input_end(&mut players, &mut mirrors);
                    return Ok(());
                };
                let line = match line {
                    Ok(l) => l,
                    Err(e) => {
                        error(&None, e);
                        return Ok(());
                    }
                };
                let envelope = if args.multi {
                    serde_json::from_str::<Envelope>(&line)
                } else {
                    serde_json::from_str::<IpcMessage>(&line).map(|msg| Envelope {
                        id: String::new(),
                        request: Request::Message { msg },
                    })
                };
                let e = match envelope {
                    Ok(e) => e,
                    Err(e) => {
                        let parse_id = args
                            .multi
                            .then(|| {
                                serde_json::from_str::<Value>(&line)
                                    .ok()
                                    .and_then(|v| v["id"].as_str().map(str::to_owned))
                            })
                            .flatten();
                        error(&parse_id, e);
                        continue;
                    }
                };
                let id = args.multi.then(|| e.id.clone());
                if players
                    .get(&e.id)
                    .is_some_and(|p| p.args.wallpaper_verbose_log)
                {
                    log(&id, &line);
                }
                let result = (|| -> Result<()> {
                    match e.request {
                        Request::Devtools {
                            devtools: method,
                            params,
                        } => {
                            anyhow::ensure!(
                                !mirrors.contains_key(&e.id),
                                "mirror instance does not support devtools"
                            );
                            let p = players.get(&e.id).context("unknown instance")?;
                            let report = id.clone();
                            let completed_method = method.clone();
                            let handler = CallDevToolsProtocolMethodCompletedHandler::create(
                                Box::new(move |hr, result| {
                                    match hr.and_then(|_| {
                                        serde_json::from_str::<Value>(&result)
                                            .map_err(|_| windows::core::Error::from(E_INVALIDARG))
                                    }) {
                                        Ok(result) => emit(
                                            &report,
                                            json!({
                                                "devtools":completed_method,"result":result
                                            }),
                                        ),
                                        Err(err) => error(&report, err),
                                    }
                                    Ok(())
                                }),
                            );
                            // A method such as Page.crash may never complete. Keep
                            // the main pump free to deliver ProcessFailed and EOF.
                            // SAFETY: the WebView and callback are STA-local; input strings are copied.
                            unsafe {
                                p.web.CallDevToolsProtocolMethod(
                                    &wide(&method),
                                    &wide(&params.to_string()),
                                    &handler,
                                )?;
                            }
                        }
                        Request::Mirror {
                            mirror,
                            display,
                            x,
                            y,
                            width,
                            height,
                            show,
                        } => {
                            anyhow::ensure!(
                                !players.contains_key(&e.id) && !mirrors.contains_key(&e.id),
                                "duplicate id"
                            );
                            anyhow::ensure!(
                                !mirrors.contains_key(&mirror),
                                "cannot mirror another mirror"
                            );
                            let source = players.get(&mirror).context("unknown mirror source")?;
                            let spec = MirrorSpec {
                                display,
                                x,
                                y,
                                width,
                                height,
                                show,
                            };
                            let m = Mirror::new(mirror, source, &spec)?;
                            let (bounds, dpi) = window_bounds_and_dpi(m.window.0);
                            emit(
                                &id,
                                json!({
                                    "Type": 0,
                                    "Hwnd": m.window.0.0 as i64,
                                    "Bounds": bounds,
                                    "Dpi": dpi,
                                }),
                            );
                            mirrors.insert(e.id.clone(), m);
                        }
                        Request::Visible { visible } => {
                            if players.contains_key(&e.id) {
                                players
                                    .get_mut(&e.id)
                                    .context("unknown instance")?
                                    .set_visible(visible)?;
                            } else if let Some(pending) = creating.get_mut(&e.id) {
                                pending.pending_visible = Some(visible);
                            } else if let Some(m) = mirrors.get_mut(&e.id) {
                                m.set_visible(visible)?;
                            } else {
                                return Err(anyhow!("unknown instance"));
                            }
                        }
                        Request::State { .. } => {
                            let p = players.get(&e.id).context("unknown instance")?;
                            emit(&id, json!({"state": p.state()?}));
                        }
                        Request::Create { create } => {
                            anyhow::ensure!(
                                !players.contains_key(&e.id) && !creating.contains_key(&e.id),
                                "duplicate instance id"
                            );
                            create.validate()?;
                            let key = (
                                create.wallpaper_user_data.clone(),
                                format!("{}|{}", create.flags(), create.wallpaper_color_scheme),
                            );
                            let env = if let Some(env) = environments.get(&key) {
                                env.clone()
                            } else {
                                let mut actual = create.clone();
                                if environments
                                    .keys()
                                    .any(|(root, _)| root == &create.wallpaper_user_data)
                                {
                                    let hash = lively_common::links::stable_host_name(
                                        &Path::new(&key.1).join("options"),
                                    );
                                    let root = create
                                        .wallpaper_user_data
                                        .as_ref()
                                        .map(std::path::PathBuf::from)
                                        .unwrap_or_else(|| {
                                            std::env::temp_dir()
                                                .join(format!("lively-web-{}", std::process::id()))
                                        });
                                    actual.wallpaper_user_data =
                                        Some(root.join(hash).to_string_lossy().into_owned());
                                }
                                let env = environment(&actual)?;
                                environments.insert(key, env.clone());
                                env
                            };
                            let (window, w, h) = Player::create_window(&create)?;
                            create_seq += 1;
                            let seq = create_seq;
                            let target_hwnd = window.0;
                            let wake_hwnd = hwnd;
                            let instance_id = e.id.clone();
                            let sink = created_controllers.clone();
                            let handler = CreateCoreWebView2ControllerCompletedHandler::create(
                                Box::new(move |hr, c| {
                                    let result = hr.and_then(|_| {
                                        c.ok_or_else(|| windows::core::Error::from(E_POINTER))
                                    });
                                    sink.borrow_mut().push((instance_id.clone(), seq, result));
                                    // SAFETY: posts only a wakeup to this thread's live message window.
                                    unsafe {
                                        let _ = PostMessageW(
                                            Some(HWND(wake_hwnd as _)),
                                            WM_APP,
                                            WPARAM(0),
                                            LPARAM(0),
                                        );
                                    }
                                    Ok(())
                                }),
                            );
                            // SAFETY: environment, window, and handler stay on this STA; concurrent
                            // controllers overlap WebView2 initialization across displays.
                            unsafe {
                                env.CreateCoreWebView2Controller(target_hwnd, &handler)?;
                            }
                            creating.insert(
                                e.id.clone(),
                                PendingCreate {
                                    seq,
                                    window,
                                    w,
                                    h,
                                    args: create,
                                    pending_messages: Vec::new(),
                                    pending_visible: None,
                                    cancelled: false,
                                },
                            );
                        }
                        Request::Message {
                            msg: IpcMessage::LivelyCloseCmd(_),
                        } => {
                            if players.contains_key(&e.id) {
                                // Unregister and close dependent mirrors before destroying the source HWND.
                                let dependents: Vec<String> = mirrors
                                    .iter()
                                    .filter(|(_, m)| m.source_id == e.id)
                                    .map(|(mid, _)| mid.clone())
                                    .collect();
                                for mid in dependents {
                                    mirrors.get_mut(&mid).context("missing mirror")?.close()?;
                                    mirrors.remove(&mid);
                                    if args.multi {
                                        emit_closed(&mid, false);
                                    }
                                }
                                players.get_mut(&e.id).context("missing player")?.close()?;
                                players.remove(&e.id);
                                if args.multi {
                                    emit_closed(&e.id, false);
                                }
                            } else if let Some(pending) = creating.get_mut(&e.id) {
                                // Keep the ID and HWND until WebView2 finishes creating the controller.
                                // Repeated closes share the same completion.
                                pending.cancelled = true;
                                pending.pending_messages.clear();
                            } else if let Some(mirror) = mirrors.get_mut(&e.id) {
                                mirror.close()?;
                                mirrors.remove(&e.id);
                                if args.multi {
                                    emit_closed(&e.id, false);
                                }
                            } else if args.multi {
                                emit_closed(&e.id, true);
                            }
                        }
                        Request::Message { msg } => {
                            anyhow::ensure!(
                                !mirrors.contains_key(&e.id),
                                "mirror instance does not support player messages"
                            );
                            if let Some(pending) = creating.get_mut(&e.id) {
                                if !pending.cancelled {
                                    pending.pending_messages.push(msg);
                                }
                            } else {
                                players
                                    .get_mut(&e.id)
                                    .context("unknown instance")?
                                    .message(msg, &id)?;
                            }
                        }
                        Request::Audio { audio } => {
                            anyhow::ensure!(
                                !mirrors.contains_key(&e.id),
                                "mirror instance does not support audio"
                            );
                            if creating.contains_key(&e.id) {
                                return Ok(());
                            }
                            let p = players.get(&e.id).context("unknown instance")?;
                            // Samples are not state: a hidden page is not woken for them.
                            if p.args.wallpaper_audio && p.loaded && !p.paused.get() && !p.hidden {
                                post(&p.web, &script("livelyAudioListener", &[json!(audio)]))?;
                            }
                        }
                    }
                    Ok(())
                })();
                if let Err(err) = result {
                    error(&id, err)
                }
                if !args.multi && players.is_empty() {
                    return Ok(());
                }
            }
            if !worked {
                break;
            }
        }
    }
    Ok(())
}

fn enable_dpi_awareness() {
    use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
    // SAFETY: user32.dll is resident in GUI processes; SetProcessDpiAwarenessContext takes a handle-sized constant (-4 = PER_MONITOR_AWARE_V2).
    unsafe {
        if let Ok(module) = GetModuleHandleW(w!("user32.dll"))
            && let Some(proc) =
                GetProcAddress(module, windows::core::s!("SetProcessDpiAwarenessContext"))
        {
            let func: unsafe extern "system" fn(isize) -> windows::core::BOOL =
                std::mem::transmute(proc);
            let _ = func(-4isize);
        }
    }
}
fn monitor_dpi(hmonitor: windows::Win32::Graphics::Gdi::HMONITOR) -> (u32, u32) {
    use windows::Win32::Graphics::Gdi::HMONITOR;
    use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
    // SAFETY: shcore.dll provides GetDpiForMonitor(HMONITOR, MDT_EFFECTIVE_DPI=0, *mut u32, *mut u32) on Windows 8.1+.
    unsafe {
        if let Ok(module) = LoadLibraryW(w!("shcore.dll"))
            && let Some(proc) = GetProcAddress(module, windows::core::s!("GetDpiForMonitor"))
        {
            let func: unsafe extern "system" fn(
                HMONITOR,
                i32,
                *mut u32,
                *mut u32,
            ) -> windows::core::HRESULT = std::mem::transmute(proc);
            let (mut dx, mut dy) = (0u32, 0u32);
            if func(hmonitor, 0, &mut dx, &mut dy).is_ok() && dx > 0 && dy > 0 {
                return (dx, dy);
            }
        }
    }
    (96, 96)
}
fn window_dpi(hwnd: HWND) -> (u32, u32) {
    use windows::Win32::Graphics::Gdi::{MONITOR_DEFAULTTONEAREST, MonitorFromWindow};
    use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
    // SAFETY: user32.dll GetDpiForWindow(HWND) -> u32 returns effective window DPI on Windows 10 1607+.
    unsafe {
        if let Ok(module) = GetModuleHandleW(w!("user32.dll"))
            && let Some(proc) = GetProcAddress(module, windows::core::s!("GetDpiForWindow"))
        {
            let func: unsafe extern "system" fn(HWND) -> u32 = std::mem::transmute(proc);
            let dpi = func(hwnd);
            if dpi > 0 {
                return (dpi, dpi);
            }
        }
        let hmonitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        monitor_dpi(hmonitor)
    }
}
fn window_bounds_and_dpi(hwnd: HWND) -> (Value, (u32, u32)) {
    let mut rect = RECT::default();
    // SAFETY: read-only rect query on an owned live HWND.
    let ok = unsafe { GetWindowRect(hwnd, &mut rect) }.is_ok();
    let bounds = if ok {
        json!({
            "X": rect.left,
            "Y": rect.top,
            "Width": rect.right - rect.left,
            "Height": rect.bottom - rect.top,
        })
    } else {
        Value::Null
    };
    (bounds, window_dpi(hwnd))
}
unsafe extern "system" fn collect_monitor(
    handle: windows::Win32::Graphics::Gdi::HMONITOR,
    _: windows::Win32::Graphics::Gdi::HDC,
    _: *mut RECT,
    data: LPARAM,
) -> windows::core::BOOL {
    use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITORINFOEXW};
    // SAFETY: discover_monitors passes an exclusive live Vec<MonitorInfo> for synchronous enumeration.
    let monitors = unsafe { &mut *(data.0 as *mut Vec<MonitorInfo>) };
    let mut info = MONITORINFOEXW::default();
    info.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
    // SAFETY: info begins with MONITORINFO and cbSize matches MONITORINFOEXW.
    if !unsafe { GetMonitorInfoW(handle, &mut info.monitorInfo) }.as_bool() {
        return windows::core::BOOL(1);
    }
    let len = info
        .szDevice
        .iter()
        .position(|&c| c == 0)
        .unwrap_or(info.szDevice.len());
    let device_name = String::from_utf16_lossy(&info.szDevice[..len]);
    let rc = info.monitorInfo.rcMonitor;
    let width = rc.right - rc.left;
    let height = rc.bottom - rc.top;
    if width > 0 && height > 0 {
        monitors.push(MonitorInfo {
            hmonitor: handle.0 as isize,
            device_name,
            left: rc.left,
            top: rc.top,
            width,
            height,
            dpi: monitor_dpi(handle),
            is_primary: (info.monitorInfo.dwFlags & 1) != 0,
        });
    }
    windows::core::BOOL(1)
}
pub fn discover_monitors() -> Result<Vec<MonitorInfo>> {
    use windows::Win32::Graphics::Gdi::EnumDisplayMonitors;
    let mut monitors = Vec::new();
    // SAFETY: monitors lives for the duration of the synchronous EnumDisplayMonitors call.
    unsafe {
        EnumDisplayMonitors(
            None,
            None,
            Some(collect_monitor),
            LPARAM(&mut monitors as *mut _ as isize),
        )
        .ok()?;
    }
    Ok(monitors)
}
struct Mirror {
    source_id: String,
    thumbnail: isize,
    window: Window,
    visible: bool,
}
impl Mirror {
    fn new(source_id: String, source: &Player, spec: &MirrorSpec) -> Result<Self> {
        use windows::Win32::Graphics::{
            Dwm::*,
            Gdi::{MONITOR_DEFAULTTONEAREST, MonitorFromWindow},
        };
        // SAFETY: DwmIsCompositionEnabled is a read-only system query.
        let dwm_enabled = unsafe { DwmIsCompositionEnabled() }?.as_bool();
        anyhow::ensure!(dwm_enabled, "DWM composition is disabled");
        let mut src_rect = RECT::default();
        // SAFETY: asks the source's controller on its own thread; src_rect is writable.
        let src_size = if unsafe { source.controller.Bounds(&mut src_rect) }.is_ok()
            && src_rect.right > src_rect.left
            && src_rect.bottom > src_rect.top
        {
            (
                src_rect.right - src_rect.left,
                src_rect.bottom - src_rect.top,
            )
        } else {
            source.args.size()?
        };
        // SAFETY: MonitorFromWindow queries the monitor nearest the owned source HWND.
        let src_monitor = unsafe { MonitorFromWindow(source.window.0, MONITOR_DEFAULTTONEAREST) };
        let monitors = discover_monitors()?;
        let placement = resolve_mirror_placement(
            spec,
            &monitors,
            (!src_monitor.is_invalid()).then_some(src_monitor.0 as isize),
            src_size,
            source.args.show,
        )?;
        // SAFETY: creates a normal, nonactivating top-level destination; source is another owned top-level window.
        unsafe {
            let window = Window(CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                w!("LivelyRustWeb"),
                w!("Lively Mirror"),
                WS_POPUP,
                placement.x,
                placement.y,
                placement.width,
                placement.height,
                None,
                None,
                None,
                None,
            )?);
            let bg = GetWindowLongPtrW(source.window.0, GWLP_USERDATA);
            SetWindowLongPtrW(window.0, GWLP_USERDATA, bg);
            let thumbnail = DwmRegisterThumbnail(window.0, source.window.0)?;
            let mirror = Self {
                source_id,
                thumbnail,
                window,
                visible: placement.show,
            };
            let mut client = RECT::default();
            let rc_dest = if GetClientRect(mirror.window.0, &mut client).is_ok()
                && client.right > client.left
                && client.bottom > client.top
            {
                client
            } else {
                RECT {
                    left: 0,
                    top: 0,
                    right: placement.width,
                    bottom: placement.height,
                }
            };
            DwmUpdateThumbnailProperties(
                thumbnail,
                &DWM_THUMBNAIL_PROPERTIES {
                    dwFlags: DWM_TNP_RECTDESTINATION
                        | DWM_TNP_VISIBLE
                        | DWM_TNP_OPACITY
                        | DWM_TNP_SOURCECLIENTAREAONLY,
                    rcDestination: rc_dest,
                    fVisible: placement.show.into(),
                    opacity: 255,
                    fSourceClientAreaOnly: true.into(),
                    ..Default::default()
                },
            )?;
            MIRRORS.with(|map| {
                map.borrow_mut()
                    .insert(mirror.window.0.0 as isize, thumbnail);
            });
            if placement.show {
                SetWindowPos(
                    mirror.window.0,
                    Some(HWND_BOTTOM),
                    placement.x,
                    placement.y,
                    placement.width,
                    placement.height,
                    SWP_NOACTIVATE | SWP_SHOWWINDOW,
                )?;
                let _ = DwmFlush();
            }
            Ok(mirror)
        }
    }
    fn set_visible(&mut self, visible: bool) -> Result<()> {
        use windows::Win32::Graphics::Dwm::*;
        // SAFETY: updates only this owned DWM thumbnail and nonactivating window on the UI thread.
        unsafe {
            DwmUpdateThumbnailProperties(
                self.thumbnail,
                &DWM_THUMBNAIL_PROPERTIES {
                    dwFlags: DWM_TNP_VISIBLE,
                    fVisible: visible.into(),
                    ..Default::default()
                },
            )?;
            let flag = if visible {
                SWP_SHOWWINDOW
            } else {
                SWP_HIDEWINDOW
            };
            SetWindowPos(
                self.window.0,
                None,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | flag,
            )?;
        }
        self.visible = visible;
        Ok(())
    }
}
impl Mirror {
    fn close(&mut self) -> Result<()> {
        MIRRORS.with(|map| {
            map.borrow_mut().remove(&(self.window.0.0 as isize));
        });
        if self.thumbnail != 0 {
            // SAFETY: unregister this owned thumbnail on the UI thread before destroying its window.
            unsafe {
                windows::Win32::Graphics::Dwm::DwmUnregisterThumbnail(self.thumbnail)?;
            }
            self.thumbnail = 0;
        }
        self.window.close()
    }
}
impl Drop for Mirror {
    fn drop(&mut self) {
        MIRRORS.with(|map| {
            map.borrow_mut().remove(&(self.window.0.0 as isize));
        });
        // SAFETY: unregisters the owned thumbnail before destroying its destination.
        unsafe {
            if self.thumbnail != 0 {
                let _ = windows::Win32::Graphics::Dwm::DwmUnregisterThumbnail(self.thumbnail);
            }
        }
    }
}
pub fn runtime_available() -> bool {
    let mut version = windows::core::PWSTR::null();
    // SAFETY: the loader writes a CoTaskMem-allocated version string; the guard frees it.
    unsafe {
        let result = GetAvailableCoreWebView2BrowserVersionString(PCWSTR::null(), &mut version);
        let version = CoTaskMemPWSTR::from(version);
        result.is_ok() && !version.to_string().is_empty()
    }
}
