# lively-ipc

GPL-3.0-only. `proto/` contains byte-for-byte copies of the five upstream
schemas. `build.rs` compiles them with protox (pure Rust) and tonic/prost 0.14;
no protoc executable is used. Package boundaries preserve distinct ScreenData
and Rectangle definitions. Generated service traits and messages are public.

On Windows, call `runtime()` on the IPC background thread. It creates a Tokio
current-thread runtime with I/O and time enabled. No thread or runtime is created
implicitly. Call `default_pipe_name()` for the current process user SID/session,
or pass a unique full pipe path to isolate tests.

`become_or_forward(name, args, timeout)` returns `Instance::Primary(listener)`
to exactly one contender. Pass that listener to `ServerBuilder::serve`; retaining
it across startup closes the election/startup race. Other contenders await the
core for the bounded timeout and send AutomationCommand. Only a core that cannot be
reached is an error; a command that fails or is not answered in time is not, as in
upstream. Empty arguments become `--showApp true`, matching App.xaml.cs. Command line clients that must never start
the core use `connect` and `CommandsClient::automation_command` directly.

Construct `ServerBuilder { commands, display, settings, update, desktop }` with
implementations of all five generated traits. `serve(listener, shutdown)` awaits
an explicit shutdown future. Stop accepting new requests then drop clients and
streams to allow graceful shutdown to finish. The listener creates a spare pipe
before yielding each accepted connection. Every instance rejects remote clients
and uses a protected DACL granting generic-all only to the process user's SID.
First-instance protection is enabled for election and disabled for spare pipes.

`connect(name, timeout)` establishes HTTP/2 over the pipe and produces a tonic
Channel. Clone it into CommandsClient, DisplayManagerClient, UserSettingsClient,
AppUpdaterClient and WinDesktopCoreClient. These public aliases expose **every**
generated method, with typed requests/responses; no model dependency exists.
Use `()` for google.protobuf.Empty. All methods are async; use Tokio timeout or
a tonic Request timeout for bounded individual RPCs. Dropping a pending RPC
future cancels it. Dropping tonic::Streaming cancels that subscription. No
subscription is opened automatically. tonic retains the connector for later
reconnection; callers resubscribe after an interrupted stream (events are not
replayed). Avoid automatically retrying mutating RPCs after ambiguous failures.

Upstream coverage:

- CommandsClient.cs / CommandsServer.cs -> CommandsClient, commands module:
  UI show/close/restart/debugger/save rectangle, restart arguments, all four
  screensaver actions (state, preview_hwnd, fade_in), shutdown, argument forwarding.
- DisplayManagerClient.cs / DisplayManagerServer.cs -> DisplayManagerClient,
  display module: screens, virtual bounds, display changes.
- UserSettingsClient.cs / UserSettingsServer.cs -> UserSettingsClient, settings
  module: all 74 settings fields and complete app rule list get/set. Persistence,
  cached model state and conversion belong to core/UI, not transport.
- AppUpdaterClient.cs / AppUpdateServer.cs -> AppUpdaterClient, update module:
  check/status/start/latest release/channel switch and update notification.
- WinDesktopCoreClient.cs / WinDesktopCoreServer.cs -> WinDesktopCoreClient,
  desktop module: set/list/preview/edit/create, close all/by monitor/library/type,
  wallpaper changes/errors, deprecated update subscription, JSON message payload,
  core stats, screenshot. Errors remain typed wire responses/statuses.
- App.xaml.cs / Utility.Commandline/Program.cs -> become_or_forward and connect.

Intentional differences: generated async methods replace blocking wrappers and
implicit caches/background subscription tasks. IPC does not interpret settings,
execute desktop actions, deserialize wallpaper JSON or hide RPC failures. Those
are the responsibilities of implementations supplied by core/UI. The deprecated
SubscribeUpdateWallpaper endpoint is retained despite lacking an upstream server
override. Instance ownership uses the first pipe handle instead of a thread-owned
Windows mutex, permitting async startup without thread-affinity hazards.
