# Interpretation of the paired web comparison

The completed `web-session-20261216-190007-b8956ee8.json` contains twelve accepted
runs. The later `web-session-20261216-191459-1ef7ad9c.json` is a short smoke session,
not a completed longer covered-wallpaper comparison.

The paired measurement is useful context, but measuring upstream and the Rust
player concurrently does not guarantee that noise affects them equally. The
workloads can contend for CPU/GPU resources, and adding browser processes can
change the GPU-engine enumeration work performed by upstream. Their ratio is
therefore not an isolated replacement benchmark.

The measured Rust tree excludes the real core, hardware/audio acquisition and
watchdog. Absolute dwm.exe CPU includes unrelated desktop work and the installed
upstream wallpaper; it is not the incremental cost of the Rust mirror. Neither
ignoring DWM nor attributing all of it to the Rust app establishes whole-machine
savings.

A near-90% player-only ratio, optional reduced frame cadence, or hiding a covered
wallpaper is not proof of a greater-than-90% whole-app improvement at equivalent
visible behavior. Keep native cadence, capped cadence and hidden workloads
separate. A final replacement comparison needs matched complete workloads and
explicit user approval before temporarily stopping the installed Lively, as
previously promised. Until then the target remains unproven.
