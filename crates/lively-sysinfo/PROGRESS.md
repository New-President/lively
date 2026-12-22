# lively-sysinfo notes

Sources for hardware usage, system audio and the current media track. The core creates each source
once and shares its handle; a source works only while someone is subscribed.

- **Subscriptions** (`source.rs`): callbacks run on the source's worker thread and must return
  quickly. Dropping the last subscription stops the worker and frees its native resources. Dropping
  from another thread waits for a running callback.
- **Hardware** (`hardware.rs`, `hardware/metadata.rs`): `GetSystemTimes`, `GlobalMemoryStatusEx` and
  one persistent PDH query, sampled once a second. GPU load is the sum of all `engtype_3D` engines,
  as upstream. The CPU and GPU names are the first WMI objects, as upstream. A source that fails
  gives an empty name or zero and does not stop the other readings.
- **Network card**: the hardware card with the best default route (IPv4, then IPv6), else the first
  hardware card. Upstream takes the first name of a .NET list whose order changes at every start, so
  it often shows an unused card. The card is chosen again when the source restarts.
- **Audio** (`audio.rs`): WASAPI loopback of the default or a chosen output, 128 bands, same maths as
  upstream's NAudio code (no window function, N = bytes / 8, average of two frames).
- **Media track** (`now_playing.rs`): system media sessions with events. No session gives `null`.

Checks that need real hardware are ignored tests; run them with
`cargo test -p lively-sysinfo --test hardware -- --ignored --nocapture`.
