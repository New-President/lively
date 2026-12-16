# Rust web-player comparison

Synthetic inputs; excludes core/acquisition/watchdog. Separate means the Rust player with two browser environments. Installed upstream Lively remained active; this does not prove the whole-app 90% goal.

Medians and observed ranges across repetitions. CPU is percent of the whole machine. GPU sums all process engines; private memory is end-of-run private working set.

| Variant | Runs | CPU % (range) | Private MiB | GPU % |
|---|---:|---:|---:|---:|
| Separate browser environments, native FPS | 3 | 3.190 (3.089–3.214) | 325.7 | 1.116 |
| Shared browser environment, native FPS | 3 | 2.904 (2.855–3.421) | 255.1 | 1.082 |
| Shared browser environment, 30 FPS cap | 3 | 3.164 (2.629–3.377) | 254.9 | 1.074 |
| Shared browser environment, 15 FPS cap | 3 | 1.779 (1.686–1.854) | 257.3 | 0.559 |
| Shared browser environment, 10 FPS cap | 3 | 1.565 (1.383–1.767) | 148.6 | 0.362 |

Source manifest: `D:\lively-rs\bench\results\web-session-20261216-170127-0c84c0f2-recovered.json`

Binary SHA-256: `bde5b15a9fef90915ac4e69aefb936aa58268e334486960b75e33c576d6935e9`
