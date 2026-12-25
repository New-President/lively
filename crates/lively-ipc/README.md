# lively-ipc

The gRPC services between the core, the interface and the command line, over a named pipe of Windows.

- `proto/` has upstream's five schemas, unchanged. `build.rs` compiles them with `protox`, so no `protoc` is needed.
- `runtime()` makes the Tokio runtime for the thread that uses the pipe. The crate starts no thread by itself.
- `default_pipe_name()` contains the user and the session. Tests pass a full path of their own.

**One instance.** `become_or_forward(name, args, timeout)` returns `Instance::Primary(listener)` to exactly one process.
Give that listener to `ServerBuilder::serve` and keep it during the start, or a second process could come in between. All
others wait for the core and send it their arguments; none means `--showApp true`. Only a core that cannot be reached is an
error. A program that must never start the core uses `connect` instead.

**Server.** `ServerBuilder { commands, display, settings, update, desktop }` takes one implementation per service.
`serve(listener, shutdown)` runs until the future `shutdown` ends; drop clients and streams so that it can. A new pipe is
ready before each connection is handed on. Every pipe refuses other computers and other users.

**Client.** `connect(name, timeout)` returns a channel; clone it into the clients of the services. Dropping a call or a
stream cancels it. The channel connects again by itself, but a broken stream must be opened again, and its missed events are
lost. Do not repeat a changing call automatically when its answer was lost.

The crate only transports. It does not read settings or messages, and hides no errors.
