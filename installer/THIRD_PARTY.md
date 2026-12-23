# Third-party distribution inventory

The application is GPL-3.0-only (root LICENSE and Cargo.toml). Distribute the exact corresponding source, build scripts and modifications with binary releases, or use a compliant GPL source offer. This inventory is not a completed redistribution clearance.

## Native payload and assets

| Component | Licence / evidence | Distribution material |
|---|---|---|
| Rust app and upstream installer icons, wizard artwork, translations | Repository GPL-3.0-only; third-party translation headers retained by reference | GPL text and corresponding source; separate artwork provenance not confirmed |
| WebView2 loader / Evergreen Runtime | Microsoft proprietary SDK/runtime redistribution terms; webview2-com crate is separately licensed below | Preserve SDK notices; distribute official signed offline runtime under its redistribution terms; exact release terms unconfirmed |
| App-local Visual C++ x64 runtime DLLs | Microsoft proprietary [redistributable terms](https://learn.microsoft.com/en-us/cpp/windows/redistributing-visual-cpp-files) | Release staging selects required DLLs from the licensed Visual Studio x64 redist directory. Preserve Microsoft notices for the toolset supplying those DLLs. |
| libVLC / libvlccore | Usually LGPL-2.1-or-later, but selected plugins and codecs can impose GPL terms | Include exact binary notices, LGPL/GPL texts and matching source/offer as applicable; exact supplied build and plugin closure MUST be audited |
| VLC executable and plugins | GPL-2.0-or-later for VLC; plugin/codec licences vary | Exact source, build scripts, notices and licence texts; unconfirmed until payload selected |
| mpv executable | GPL-2.0-or-later | Not distributed. The app downloads the mpv project's own release (`mpv-download.json`) when a wallpaper needs it. `package.ps1 -IncludeMpv` packages it: then add its licence texts and matching source |
| FFmpeg n8.0 in lively-ffmpeg.dll | LGPL-2.1-or-later [FFmpeg licence](https://ffmpeg.org/doxygen/8.0/md_LICENSE.html). The bridge build disables GPL, version 3 and nonfree components. | Include the LGPL text, exact corresponding source and build configuration for this DLL, including the bridge. Keep the DLL replaceable beside the media player. |
| dav1d 1.5.1 in lively-ffmpeg.dll | [BSD-2-Clause](https://github.com/videolan/dav1d/blob/1.5.1/COPYING) | Include the dav1d copyright notice, conditions and disclaimer. |
| zlib 1.3.1 in lively-ffmpeg.dll | [Zlib](https://github.com/madler/zlib/blob/v1.3.1/LICENSE) | Preserve the zlib licence and copyright notice. |
| libmpv | Not used: Rust media uses mpv.exe JSON IPC, no libmpv import/link | Do not bundle an unused libmpv DLL |
| Depth model weights | Separate model licences | Not automatically bundled; obtain and audit exact model licence before redistribution |
| Wallpapers/themes | Release staging requires `bundle/wallpapers` and `bundle/themes` in the runtime payload. `scripts/build-wallpaper-packs.py` splits upstream's wallpapers into the shipped `0.zip` and the downloaded packs | Each wallpaper keeps its licence file. Matrix Rain has none in upstream either; its source is in its `LivelyInfo.json` |

Release staging requires THIRD_PARTY_NOTICES.txt in the caller-supplied runtime tree. Its existence is checked, its legal completeness is not. Native libraries are not downloaded by the packager.

The FFmpeg bridge build in [scripts/ffmpeg/build.sh](../scripts/ffmpeg/build.sh) copies the pinned licence files into its `out/licenses` directory. Include those files with the DLL when staging it.

## Locked Rust dependency candidates

This conservative inventory includes every registry package in Cargo.lock, including build-only and other-target dependencies; it is not a claim that every package is linked. Licence expressions below were read from locally cached Cargo.toml files, without Cargo execution. Select a compatible licence for dual-licensed packages. MIT/BSD/ISC/Zlib/Apache notices and any NOTICE files must accompany distribution where required; copyleft dependencies need corresponding source and applicable notices. Exact linked closure, embedded fonts/artwork and generated notices remain release blockers. An unconfirmed row needs upstream metadata review.

| Package | Cached licence expression | Notice / source action |
|---|---|---|
| ab_glyph 0.2.33 | Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| ab_glyph_rasterizer 0.1.10 | Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| accesskit 0.25.2 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| accesskit_atspi_common 0.21.2 | unconfirmed | Preserve licence/copyright and NOTICE if present; verify selected terms |
| accesskit_consumer 0.39.3 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| accesskit_ios 0.3.0 | unconfirmed | Preserve licence/copyright and NOTICE if present; verify selected terms |
| accesskit_macos 0.27.3 | unconfirmed | Preserve licence/copyright and NOTICE if present; verify selected terms |
| accesskit_unix 0.24.2 | unconfirmed | Preserve licence/copyright and NOTICE if present; verify selected terms |
| accesskit_windows 0.35.3 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| accesskit_winit 0.34.3 | Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| adler2 2.0.1 | 0BSD OR MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| ahash 0.8.17 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| aho-corasick 1.1.5 | Unlicense OR MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| allocator-api2 0.2.22 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| android-activity 0.6.1 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| android-properties 0.2.2 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| android_system_properties 0.1.7 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| annotate-snippets 0.12.18 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| anstream 1.0.1 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| anstyle 1.0.15 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| anstyle-parse 1.0.1 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| anstyle-query 1.1.6 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| anstyle-wincon 3.0.12 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| anyhow 1.0.105 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| arbitrary 1.5.0 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| arboard 3.7.0 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| arrayref 0.3.9 | BSD-2-Clause | Preserve licence/copyright and NOTICE if present; verify selected terms |
| arrayvec 0.7.9 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| as-raw-xcb-connection 1.0.1 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| ash 0.38.0+1.3.281 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| async-broadcast 0.7.2 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| async-channel 2.5.0 | Apache-2.0 OR MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| async-executor 1.14.1 | Apache-2.0 OR MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| async-io 2.6.0 | Apache-2.0 OR MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| async-lock 3.5.0 | Apache-2.0 OR MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| async-process 2.6.0 | Apache-2.0 OR MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| async-recursion 1.2.0 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| async-signal 0.2.15 | Apache-2.0 OR MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| async-stream 0.3.6 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| async-stream-impl 0.3.6 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| async-task 4.8.0 | Apache-2.0 OR MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| async-trait 0.1.92 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| atomic-waker 1.1.2 | Apache-2.0 OR MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| atspi 0.29.0 | unconfirmed | Preserve licence/copyright and NOTICE if present; verify selected terms |
| atspi-common 0.13.0 | unconfirmed | Preserve licence/copyright and NOTICE if present; verify selected terms |
| atspi-proxies 0.13.0 | unconfirmed | Preserve licence/copyright and NOTICE if present; verify selected terms |
| autocfg 1.5.2 | Apache-2.0 OR MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| axum 0.8.9 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| axum-core 0.5.6 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| base64 0.22.1 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| base64 0.23.1 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| base64ct 1.8.3 | Apache-2.0 OR MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| beef 0.5.2 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| bincode 2.0.1 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| bindgen 0.73.2 | BSD-3-Clause | Preserve licence/copyright and NOTICE if present; verify selected terms |
| bit-set 0.10.0 | Apache-2.0 OR MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| bit-vec 0.9.1 | Apache-2.0 OR MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| bitflags 1.3.2 | MIT/Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| bitflags 2.13.2 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| block-buffer 0.10.4 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| block2 0.5.1 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| block2 0.6.2 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| blocking 1.7.0 | Apache-2.0 OR MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| borsh 1.9.0 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| bumpalo 3.20.4 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| by_address 1.2.1 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| bytemuck 1.25.2 | Zlib OR Apache-2.0 OR MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| bytemuck_derive 1.12.1 | Zlib OR Apache-2.0 OR MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| byteorder-lite 0.1.0 | Unlicense OR MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| bytes 1.12.2 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| calloop 0.13.0 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| calloop 0.14.5 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| calloop-wayland-source 0.3.0 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| calloop-wayland-source 0.4.2 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| cc 1.14.0 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| cexpr 0.6.0 | Apache-2.0/MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| cfg-if 1.0.5 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| cfg_aliases 0.2.2 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| cgl 0.3.2 | MIT / Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| chrono 0.4.46 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| clang-sys 1.9.1 | Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| clap 4.6.10 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| clap_builder 4.6.10 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| clap_derive 4.6.9 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| clap_lex 1.1.2 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| clipboard-win 5.5.0 | BSL-1.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| clru 0.6.3 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| codespan-reporting 0.13.1 | Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| color_quant 1.1.0 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| colorchoice 1.0.6 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| concurrent-queue 2.5.0 | Apache-2.0 OR MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| const-field-offset 0.2.1 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| const-field-offset-macro 0.2.1 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| convert_case 0.10.0 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| core-foundation 0.10.1 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| core-foundation 0.9.4 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| core-foundation-sys 0.8.7 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| core-graphics 0.23.2 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| core-graphics-types 0.1.3 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| core_detect 1.0.0 | MIT/Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| countme 3.0.1 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| cpufeatures 0.2.17 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| crc32fast 1.5.6 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| critical-section 1.2.0 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| crossbeam-channel 0.5.17 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| crossbeam-deque 0.8.8 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| crossbeam-epoch 0.9.21 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| crossbeam-utils 0.8.23 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| crunchy 0.2.4 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| crypto-common 0.1.7 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| ctor 0.10.1 | Apache-2.0 OR MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| cursor-icon 1.2.0 | MIT OR Apache-2.0 OR Zlib | Preserve licence/copyright and NOTICE if present; verify selected terms |
| data-url 0.3.2 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| der 0.8.3 | Apache-2.0 OR MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| derive_arbitrary 1.5.0 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| derive_more 2.1.1 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| derive_more-impl 2.1.1 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| digest 0.10.7 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| dispatch 0.2.0 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| dispatch2 0.3.1 | Zlib OR Apache-2.0 OR MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| displaydoc 0.2.7 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| dlib 0.5.3 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| document-features 0.2.12 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| downcast-rs 1.2.1 | MIT/Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| dpi 0.1.2 | Apache-2.0 AND MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| drm 0.14.1 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| drm-ffi 0.9.1 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| drm-fourcc 2.2.0 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| drm-sys 0.8.1 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| dtor 0.8.1 | Apache-2.0 OR MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| either 1.19.0 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| encoding_rs 0.8.44 | (Apache-2.0 OR MIT) AND BSD-3-Clause | Preserve licence/copyright and NOTICE if present; verify selected terms |
| endi 1.1.1 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| enumflags2 0.7.12 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| enumflags2_derive 0.7.12 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| equivalent 1.0.3 | Apache-2.0 OR MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| errno 0.3.15 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| error-code 3.4.0 | BSL-1.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| euclid 0.22.14 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| event-listener 5.4.2 | Apache-2.0 OR MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| event-listener-strategy 0.5.4 | Apache-2.0 OR MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| fastrand 2.5.0 | Apache-2.0 OR MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| fax 0.2.7 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| fdeflate 0.3.7 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| field-offset 0.3.6 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| filetime 0.2.30 | MIT/Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| find-msvc-tools 0.1.18 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| fixed_decimal 0.7.3 | Unicode-3.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| fixedbitset 0.5.9 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| flate2 1.1.11 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| float-cmp 0.9.0 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| fnv 1.0.7 | Apache-2.0 / MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| foldhash 0.1.5 | Zlib | Preserve licence/copyright and NOTICE if present; verify selected terms |
| foldhash 0.2.0 | Zlib | Preserve licence/copyright and NOTICE if present; verify selected terms |
| font-types 0.12.7 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| fontdb 0.24.0 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| fontique 0.12.0 | Apache-2.0 OR MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| foreign-types 0.3.2 | MIT/Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| foreign-types 0.5.0 | MIT/Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| foreign-types-macros 0.2.4 | MIT/Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| foreign-types-shared 0.1.1 | MIT/Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| foreign-types-shared 0.3.1 | MIT/Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| form_urlencoded 1.2.3 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| futures 0.3.34 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| futures-channel 0.3.34 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| futures-core 0.3.34 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| futures-executor 0.3.34 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| futures-io 0.3.34 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| futures-lite 2.7.0 | Apache-2.0 OR MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| futures-macro 0.3.34 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| futures-sink 0.3.34 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| futures-task 0.3.34 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| futures-util 0.3.34 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| generic-array 0.14.7 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| gethostname 1.1.0 | Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| getrandom 0.2.17 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| getrandom 0.4.4 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| gif 0.14.2 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| gl_generator 0.14.0 | Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| glob 0.3.4 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| glow 0.18.0 | MIT OR Apache-2.0 OR Zlib | Preserve licence/copyright and NOTICE if present; verify selected terms |
| glutin 0.32.3 | Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| glutin-winit 0.5.0 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| glutin_egl_sys 0.7.1 | Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| glutin_glx_sys 0.6.1 | Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| glutin_wgl_sys 0.6.1 | Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| gpu-allocator 0.28.0 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| h2 0.4.21 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| half 2.7.1 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| harfrust 0.12.0 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| hashbrown 0.14.5 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| hashbrown 0.15.5 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| hashbrown 0.16.1 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| hashbrown 0.17.2 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| heck 0.5.0 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| hermit-abi 0.3.9 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| hermit-abi 0.5.3 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| hex 0.4.3 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| htmlparser 0.2.1 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| http 1.6.0 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| http-body 1.1.0 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| http-body-util 0.1.5 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| httparse 1.10.1 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| httpdate 1.0.4 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| hyper 1.13.1 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| hyper-rustls 0.27.11 | Apache-2.0 OR ISC OR MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| hyper-timeout 0.5.2 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| hyper-tls 0.6.0 | MIT/Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| hyper-util 0.1.22 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| i-slint-backend-linuxkms 1.19.1 | GPL-3.0-only OR LicenseRef-Slint-Royalty-free-2.0 OR LicenseRef-Slint-Software-3.0 | Review copyleft source obligations and preserve notices; exact linked use unconfirmed |
| i-slint-backend-selector 1.19.1 | GPL-3.0-only OR LicenseRef-Slint-Royalty-free-2.0 OR LicenseRef-Slint-Software-3.0 | Review copyleft source obligations and preserve notices; exact linked use unconfirmed |
| i-slint-backend-testing 1.19.1 | GPL-3.0-only OR LicenseRef-Slint-Royalty-free-2.0 OR LicenseRef-Slint-Software-3.0 | Review copyleft source obligations and preserve notices; exact linked use unconfirmed |
| i-slint-backend-winit 1.19.1 | GPL-3.0-only OR LicenseRef-Slint-Royalty-free-2.0 OR LicenseRef-Slint-Software-3.0 | Review copyleft source obligations and preserve notices; exact linked use unconfirmed |
| i-slint-common 1.19.1 | GPL-3.0-only OR LicenseRef-Slint-Royalty-free-2.0 OR LicenseRef-Slint-Software-3.0 | Review copyleft source obligations and preserve notices; exact linked use unconfirmed |
| i-slint-compiler 1.19.1 | GPL-3.0-only OR LicenseRef-Slint-Royalty-free-2.0 OR LicenseRef-Slint-Software-3.0 | Review copyleft source obligations and preserve notices; exact linked use unconfirmed |
| i-slint-core 1.19.1 | GPL-3.0-only OR LicenseRef-Slint-Royalty-free-2.0 OR LicenseRef-Slint-Software-3.0 | Review copyleft source obligations and preserve notices; exact linked use unconfirmed |
| i-slint-core-macros 1.19.1 | GPL-3.0-only OR LicenseRef-Slint-Royalty-free-2.0 OR LicenseRef-Slint-Software-3.0 | Review copyleft source obligations and preserve notices; exact linked use unconfirmed |
| i-slint-renderer-skia 1.19.1 | GPL-3.0-only OR LicenseRef-Slint-Royalty-free-2.0 OR LicenseRef-Slint-Software-3.0 | Review copyleft source obligations and preserve notices; exact linked use unconfirmed |
| i-slint-renderer-software 1.19.1 | GPL-3.0-only OR LicenseRef-Slint-Royalty-free-2.0 OR LicenseRef-Slint-Software-3.0 | Review copyleft source obligations and preserve notices; exact linked use unconfirmed |
| iana-time-zone 0.1.65 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| iana-time-zone-haiku 0.1.2 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| icu_collections 2.4.0 | Unicode-3.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| icu_decimal 2.4.0 | Unicode-3.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| icu_decimal_data 2.4.0 | Unicode-3.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| icu_locale_core 2.4.0 | Unicode-3.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| icu_locale_fallback 2.4.0 | Unicode-3.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| icu_locale_fallback_data 2.4.0 | Unicode-3.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| icu_normalizer 2.4.0 | Unicode-3.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| icu_normalizer_data 2.4.0 | Unicode-3.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| icu_plurals 2.4.0 | Unicode-3.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| icu_plurals_data 2.4.0 | Unicode-3.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| icu_properties 2.4.0 | Unicode-3.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| icu_properties_data 2.4.0 | Unicode-3.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| icu_provider 2.4.0 | Unicode-3.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| icu_segmenter 2.4.0 | Unicode-3.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| icu_segmenter_data 2.4.0 | Unicode-3.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| idna 1.1.0 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| idna_adapter 1.2.2 | Apache-2.0 OR MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| image 0.25.10 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| image-webp 0.2.5 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| imagesize 0.15.0 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| imgref 1.12.3 | CC0-1.0 OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| indexmap 2.15.0 | Apache-2.0 OR MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| input 0.10.0 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| input-sys 1.19.0 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| io-lifetimes 1.0.11 | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| ipnet 2.12.3 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| is_terminal_polyfill 1.70.2 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| itertools 0.15.0 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| itoa 1.0.19 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| jni 0.22.5 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| jni-macros 0.22.5 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| jni-sys 0.3.1 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| jni-sys 0.4.1 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| jni-sys-macros 0.4.1 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| jobserver 0.1.36 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| jpeg-encoder 0.6.1 | (MIT OR Apache-2.0) AND IJG | Preserve licence/copyright and NOTICE if present; verify selected terms |
| js-sys 0.3.107 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| keyboard-types 0.8.3 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| khronos_api 3.1.0 | Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| kurbo 0.13.1 | Apache-2.0 OR MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| lazy_static 1.5.1 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| libc 0.2.191 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| libloading 0.8.9 | ISC | Preserve licence/copyright and NOTICE if present; verify selected terms |
| libm 0.2.16 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| libredox 0.1.25 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| libseat 0.2.4 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| libseat-sys 0.2.0 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| libudev-sys 0.1.4 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| linebender_resource_handle 0.1.1 | Apache-2.0 OR MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| linux-raw-sys 0.12.1 | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| linux-raw-sys 0.4.15 | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| linux-raw-sys 0.9.4 | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| litemap 0.8.3 | Unicode-3.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| litrs 1.1.0 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| lock_api 0.4.14 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| log 0.4.35 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| logos 0.15.1 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| logos 0.16.2 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| logos-codegen 0.15.1 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| logos-codegen 0.16.2 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| logos-derive 0.15.1 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| logos-derive 0.16.2 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| lyon_algorithms 1.0.22 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| lyon_extra 1.1.0 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| lyon_geom 1.0.20 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| lyon_path 1.0.19 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| matchit 0.8.4 | MIT AND BSD-3-Clause | Preserve licence/copyright and NOTICE if present; verify selected terms |
| memchr 2.8.4 | Unlicense OR MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| memmap2 0.9.12 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| memoffset 0.9.1 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| miette 7.6.0 | Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| miette-derive 7.6.0 | Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| mime 0.3.18 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| mime_guess 2.0.5 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| minimal-lexical 0.2.1 | MIT/Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| miniz_oxide 0.8.9 | MIT OR Zlib OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| miniz_oxide 0.9.1 | MIT OR Zlib OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| mio 1.2.6 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| moxcms 0.8.2 | BSD-3-Clause OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| muda 0.21.2 | Apache-2.0 OR MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| multimap 0.10.1 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| multiversion_no_op 1.0.0 | Apache-2.0 OR MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| naga 30.0.2 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| naga-types 30.0.2 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| native-tls 0.2.18 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| natord 1.0.9 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| ndk 0.9.0 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| ndk-context 0.1.1 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| ndk-sys 0.6.0+11769913 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| nix 0.31.4 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| nom 7.1.3 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| nu-ansi-term 0.50.3 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| num-complex 0.4.6 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| num-integer 0.1.47 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| num-traits 0.2.19 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| num_cpus 1.17.0 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| num_enum 0.7.6 | BSD-3-Clause OR MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| num_enum_derive 0.7.6 | BSD-3-Clause OR MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| objc-sys 0.3.5 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| objc2 0.5.3 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| objc2 0.6.5 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| objc2-app-kit 0.2.2 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| objc2-app-kit 0.3.2 | Zlib OR Apache-2.0 OR MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| objc2-cloud-kit 0.2.2 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| objc2-contacts 0.2.2 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| objc2-core-data 0.2.2 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| objc2-core-foundation 0.3.2 | Zlib OR Apache-2.0 OR MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| objc2-core-graphics 0.3.2 | Zlib OR Apache-2.0 OR MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| objc2-core-image 0.2.2 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| objc2-core-location 0.2.2 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| objc2-core-text 0.3.2 | Zlib OR Apache-2.0 OR MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| objc2-encode 4.1.0 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| objc2-foundation 0.2.2 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| objc2-foundation 0.3.2 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| objc2-io-surface 0.3.2 | Zlib OR Apache-2.0 OR MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| objc2-link-presentation 0.2.2 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| objc2-metal 0.2.2 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| objc2-metal 0.3.2 | Zlib OR Apache-2.0 OR MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| objc2-quartz-core 0.2.2 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| objc2-quartz-core 0.3.2 | Zlib OR Apache-2.0 OR MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| objc2-symbols 0.2.2 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| objc2-ui-kit 0.2.2 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| objc2-ui-kit 0.3.2 | Zlib OR Apache-2.0 OR MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| objc2-uniform-type-identifiers 0.2.2 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| objc2-user-notifications 0.2.2 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| once_cell 1.21.4 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| once_cell_polyfill 1.70.2 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| openssl 0.10.82 | Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| openssl-macros 0.1.2 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| openssl-probe 0.2.2 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| openssl-sys 0.9.118 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| orbclient 0.3.55 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| ordered-float 5.5.1 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| ordered-stream 0.2.0 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| owned_ttf_parser 0.25.3 | Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| parking 2.2.1 | Apache-2.0 OR MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| parking_lot 0.12.5 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| parking_lot_core 0.9.12 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| parlance 0.1.2 | Apache-2.0 OR MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| parley 0.12.0 | Apache-2.0 OR MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| parley_data 0.12.0 | Apache-2.0 OR MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| parley_emoji 0.12.0 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| parley_engine 0.12.0 | Apache-2.0 OR MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| pem-rfc7468 1.0.0 | Apache-2.0 OR MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| percent-encoding 2.3.2 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| petgraph 0.8.3 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| phf 0.14.0 | unconfirmed | Preserve licence/copyright and NOTICE if present; verify selected terms |
| phf_generator 0.14.0 | unconfirmed | Preserve licence/copyright and NOTICE if present; verify selected terms |
| phf_macros 0.14.0 | unconfirmed | Preserve licence/copyright and NOTICE if present; verify selected terms |
| phf_shared 0.14.0 | unconfirmed | Preserve licence/copyright and NOTICE if present; verify selected terms |
| pico-args 0.5.0 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| pin-project 1.2.0 | Apache-2.0 OR MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| pin-project-internal 1.2.0 | Apache-2.0 OR MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| pin-project-lite 0.2.19 | Apache-2.0 OR MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| pin-utils 0.1.1 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| pin-weak 1.1.0 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| piper 0.2.5 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| pkg-config 0.3.34 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| plain 0.2.3 | MIT/Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| png 0.18.1 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| polling 3.12.0 | Apache-2.0 OR MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| polycool 0.4.0 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| portable-atomic 1.15.0 | Apache-2.0 OR MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| portable-atomic-util 0.2.8 | Apache-2.0 OR MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| potential_utf 0.1.6 | Unicode-3.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| presser 0.3.1 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| prettyplease 0.2.37 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| prettyplease 0.3.0 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| primal-check 0.3.4 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| proc-macro-crate 3.5.0 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| proc-macro2 1.0.107 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| profiling 1.0.18 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| prost 0.14.6 | Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| prost-build 0.14.6 | Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| prost-derive 0.14.6 | Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| prost-reflect 0.16.5 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| prost-types 0.14.6 | Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| protox 0.9.1 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| protox-parse 0.9.0 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| pulldown-cmark 0.13.6 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| pulldown-cmark-to-cmark 22.0.3 | Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| pxfm 0.2.2 | BSD-3-Clause OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| quick-error 2.0.1 | MIT/Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| quick-xml 0.41.0 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| quote 1.0.47 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| r-efi 7.2.0 | MIT OR Apache-2.0 OR LGPL-2.1-or-later | Review copyleft source obligations and preserve notices; exact linked use unconfirmed |
| range-alloc 0.1.5 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| raw-window-handle 0.6.2 | MIT OR Apache-2.0 OR Zlib | Preserve licence/copyright and NOTICE if present; verify selected terms |
| raw-window-metal 1.1.0 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| rayon 1.12.0 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| rayon-core 1.13.0 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| read-fonts 0.41.0 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| read-fonts 0.47.0 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| redox_syscall 0.4.1 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| redox_syscall 0.5.18 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| redox_syscall 0.9.5 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| regex 1.13.2 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| regex-automata 0.4.19 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| regex-syntax 0.8.12 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| renderdoc-sys 1.1.0 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| reqwest 0.12.28 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| resvg 0.49.0 | Apache-2.0 OR MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| rgb 0.8.53 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| ring 0.17.14 | Apache-2.0 AND ISC | Preserve licence/copyright and NOTICE if present; verify selected terms |
| rowan 0.17.0 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| roxmltree 0.21.3 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| rspolib 0.1.2 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| rten 0.28.0 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| rten-base 0.28.0 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| rten-gemm 0.28.0 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| rten-onnx 0.28.0 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| rten-parallel 0.28.0 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| rten-shape-inference 0.28.0 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| rten-simd 0.28.0 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| rten-tensor 0.28.0 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| rten-vecmath 0.28.0 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| rustc-hash 1.1.0 | Apache-2.0/MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| rustc-hash 2.1.5 | Apache-2.0 OR MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| rustc_version 0.4.1 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| rustfft 6.4.1 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| rustix 0.38.44 | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| rustix 1.1.6 | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| rustls 0.23.49 | Apache-2.0 OR ISC OR MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| rustls-pki-types 1.16.0 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| rustls-webpki 0.103.17 | ISC | Preserve licence/copyright and NOTICE if present; verify selected terms |
| rustversion 1.0.23 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| ryu 1.0.23 | Apache-2.0 OR BSL-1.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| schannel 0.1.31 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| scoped-tls 1.0.1 | MIT/Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| scoped-tls-hkt 0.1.5 | MIT/Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| scopeguard 1.2.0 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| sctk-adwaita 0.10.1 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| security-framework 3.7.0 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| security-framework-sys 2.17.0 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| semver 1.0.28 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| serde 1.0.230 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| serde_core 1.0.230 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| serde_derive 1.0.230 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| serde_json 1.0.157 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| serde_repr 0.1.21 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| serde_spanned 1.1.3 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| serde_urlencoded 0.7.1 | MIT/Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| sha1 0.10.7 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| sha2 0.10.9 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| sharded-slab 0.1.7 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| shlex 2.0.1 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| signal-hook-registry 1.4.9 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| simd-adler32 0.3.10 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| simd_cesu8 1.2.1 | Apache-2.0 OR MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| simdutf8 0.1.5 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| simplecss 0.2.2 | Apache-2.0 OR MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| siphasher 1.0.5 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| skia-bindings 0.157.0 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| skia-safe 0.157.0 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| skrifa 0.44.0 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| skrifa 0.50.0 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| slab 0.4.12 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| slint 1.19.1 | GPL-3.0-only OR LicenseRef-Slint-Royalty-free-2.0 OR LicenseRef-Slint-Software-3.0 | Review copyleft source obligations and preserve notices; exact linked use unconfirmed |
| slint-build 1.19.1 | GPL-3.0-only OR LicenseRef-Slint-Royalty-free-2.0 OR LicenseRef-Slint-Software-3.0 | Review copyleft source obligations and preserve notices; exact linked use unconfirmed |
| slint-macros 1.19.1 | GPL-3.0-only OR LicenseRef-Slint-Royalty-free-2.0 OR LicenseRef-Slint-Software-3.0 | Review copyleft source obligations and preserve notices; exact linked use unconfirmed |
| slotmap 1.1.1 | Zlib | Preserve licence/copyright and NOTICE if present; verify selected terms |
| smallvec 1.16.6 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| smithay-client-toolkit 0.19.2 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| smithay-client-toolkit 0.20.0 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| smithay-clipboard 0.7.3 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| smol_str 0.2.2 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| smol_str 0.3.7 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| snafu 0.8.9 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| snafu-derive 0.8.9 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| socket2 0.6.7 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| softbuffer 0.4.8 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| spin_on 0.1.1 | Apache-2.0 OR MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| spirv 0.4.0+sdk-1.4.341.0 | Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| stable_deref_trait 1.2.1 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| static_assertions 1.1.0 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| strength_reduce 0.2.4 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| strict-num 0.1.1 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| strsim 0.11.1 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| strum 0.28.0 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| strum_macros 0.28.0 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| subtle 2.6.1 | BSD-3-Clause | Preserve licence/copyright and NOTICE if present; verify selected terms |
| svgtypes 0.16.2 | Apache-2.0 OR MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| swash 0.2.11 | Apache-2.0 OR MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| syn 2.0.119 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| syn 3.0.10 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| sync_wrapper 1.0.3 | Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| synstructure 0.14.0 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| sys-locale 0.3.2 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| taffy 0.15.1 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| tar 0.4.47 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| tempfile 3.27.0 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| text-size 1.1.1 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| thiserror 1.0.69 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| thiserror 2.0.21 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| thiserror-impl 1.0.69 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| thiserror-impl 2.0.21 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| thread_local 1.1.10 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| tiff 0.11.3 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| tiny-skia 0.11.4 | BSD-3-Clause | Preserve licence/copyright and NOTICE if present; verify selected terms |
| tiny-skia 0.12.0 | BSD-3-Clause | Preserve licence/copyright and NOTICE if present; verify selected terms |
| tiny-skia-path 0.11.4 | BSD-3-Clause | Preserve licence/copyright and NOTICE if present; verify selected terms |
| tiny-skia-path 0.12.0 | BSD-3-Clause | Preserve licence/copyright and NOTICE if present; verify selected terms |
| tiny-xlib 0.2.5 | MIT OR Apache-2.0 OR Zlib | Preserve licence/copyright and NOTICE if present; verify selected terms |
| tinystr 0.8.5 | Unicode-3.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| tinyvec 1.13.3 | Zlib OR Apache-2.0 OR MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| tokio 1.54.2 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| tokio-macros 2.7.2 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| tokio-native-tls 0.3.1 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| tokio-rustls 0.26.6 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| tokio-stream 0.1.19 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| tokio-util 0.7.20 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| toml 1.2.3+spec-1.1.0 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| toml_datetime 1.1.3+spec-1.1.0 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| toml_edit 0.25.21+spec-1.1.0 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| toml_parser 1.1.7+spec-1.1.0 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| toml_writer 1.2.0+spec-1.1.0 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| tonic 0.14.11 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| tonic-build 0.14.11 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| tonic-prost 0.14.11 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| tonic-prost-build 0.14.11 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| tower 0.5.3 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| tower-http 0.6.11 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| tower-layer 0.3.3 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| tower-service 0.3.3 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| tracing 0.1.45 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| tracing-attributes 0.1.32 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| tracing-core 0.1.37 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| tracing-log 0.2.0 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| tracing-subscriber 0.3.24 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| transpose 0.2.3 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| try-lock 0.2.5 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| ttf-parser 0.25.1 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| typed-index-collections 3.5.0 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| typeid 1.0.3 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| typenum 1.20.1 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| udev 0.9.3 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| uds_windows 1.2.1 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| unicase 2.10.0 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| unicode-bidi 0.3.18 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| unicode-ident 1.0.27 | (MIT OR Apache-2.0) AND Unicode-3.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| unicode-linebreak 0.1.5 | Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| unicode-script 0.5.9 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| unicode-segmentation 1.14.0 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| unicode-vo 0.1.0 | MIT/Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| unicode-width 0.1.14 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| unicode-width 0.2.3 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| unicode-xid 0.2.6 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| untrusted 0.9.0 | ISC | Preserve licence/copyright and NOTICE if present; verify selected terms |
| unty 0.0.4 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| ureq 3.6.0 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| ureq-proto 0.7.2 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| url 2.5.9 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| usvg 0.49.0 | Apache-2.0 OR MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| utf8-zero 0.8.1 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| utf8_iter 1.1.0 | Apache-2.0 OR MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| utf8parse 0.2.2 | Apache-2.0 OR MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| utf_types 1.0.0 | Apache-2.0 OR MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| uuid 1.29.3 | Apache-2.0 OR MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| valuable 0.1.1 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| vcpkg 0.2.15 | MIT/Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| version_check 0.9.5 | MIT/Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| vtable 0.5.1 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| vtable-macro 0.5.1 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| want 0.3.2 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| wasi 0.11.1+wasi-snapshot-preview1 | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| wasm-bindgen 0.2.130 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| wasm-bindgen-futures 0.4.80 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| wasm-bindgen-macro 0.2.130 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| wasm-bindgen-macro-support 0.2.130 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| wasm-bindgen-shared 0.2.130 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| wasm-streams 0.4.2 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| wayland-backend 0.3.17 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| wayland-client 0.31.15 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| wayland-csd-frame 0.3.0 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| wayland-cursor 0.31.14 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| wayland-protocols 0.32.13 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| wayland-protocols-experimental 20250721.0.1 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| wayland-protocols-misc 0.3.12 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| wayland-protocols-plasma 0.3.12 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| wayland-protocols-wlr 0.3.12 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| wayland-scanner 0.31.11 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| wayland-sys 0.31.11 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| web-sys 0.3.107 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| web-time 1.1.0 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| webbrowser 1.2.8 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| webpki-root-certs 1.0.12 | CDLA-Permissive-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| webview2-com 0.39.1 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| webview2-com-macros 0.8.1 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| webview2-com-sys 0.39.1 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| weezl 0.1.12 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| wgpu 30.0.2 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| wgpu-core 30.0.2 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| wgpu-core-deps-apple 30.0.2 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| wgpu-core-deps-windows-linux-android 30.0.2 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| wgpu-hal 30.0.2 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| wgpu-naga-bridge 30.0.2 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| wgpu-types 30.0.2 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| windows 0.62.2 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| windows-collections 0.3.2 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| windows-core 0.62.2 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| windows-future 0.3.2 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| windows-implement 0.60.2 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| windows-interface 0.59.3 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| windows-link 0.100.0 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| windows-link 0.101.0 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| windows-link 0.2.1 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| windows-numerics 0.3.1 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| windows-result 0.4.1 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| windows-strings 0.5.1 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| windows-sys 0.101.0 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| windows-sys 0.48.0 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| windows-sys 0.52.0 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| windows-sys 0.61.2 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| windows-targets 0.48.5 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| windows-targets 0.52.6 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| windows-threading 0.2.1 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| windows_aarch64_gnullvm 0.48.5 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| windows_aarch64_gnullvm 0.52.6 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| windows_aarch64_msvc 0.48.5 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| windows_aarch64_msvc 0.52.6 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| windows_i686_gnu 0.48.5 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| windows_i686_gnu 0.52.6 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| windows_i686_gnullvm 0.52.6 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| windows_i686_msvc 0.48.5 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| windows_i686_msvc 0.52.6 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| windows_x86_64_gnu 0.48.5 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| windows_x86_64_gnu 0.52.6 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| windows_x86_64_gnullvm 0.48.5 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| windows_x86_64_gnullvm 0.52.6 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| windows_x86_64_msvc 0.48.5 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| windows_x86_64_msvc 0.52.6 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| winit 0.30.13 | Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| winresource 0.1.34 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| winnow 1.0.5 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| write-fonts 0.50.0 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| writeable 0.6.4 | Unicode-3.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| x11-dl 2.21.0 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| x11rb 0.13.2 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| x11rb-protocol 0.13.2 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| xattr 1.7.0 | MIT OR Apache-2.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| xcursor 0.3.12 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| xkbcommon 0.9.0 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| xkbcommon-dl 0.4.2 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| xkeysym 0.2.1 | MIT OR Apache-2.0 OR Zlib | Preserve licence/copyright and NOTICE if present; verify selected terms |
| xml-rs 0.8.29 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| xmlwriter 0.1.0 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| yazi 0.2.2 | Apache-2.0 OR MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| yeslogic-fontconfig-sys 6.0.2 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| yoke 0.8.4 | Unicode-3.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| yoke-derive 0.8.4 | Unicode-3.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| zbus 5.19.0 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| zbus-lockstep 0.5.2 | unconfirmed | Preserve licence/copyright and NOTICE if present; verify selected terms |
| zbus-lockstep-macros 0.5.2 | unconfirmed | Preserve licence/copyright and NOTICE if present; verify selected terms |
| zbus_macros 5.19.0 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| zbus_names 4.3.5 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| zbus_xml 5.2.1 | unconfirmed | Preserve licence/copyright and NOTICE if present; verify selected terms |
| zcheapstr 1.4.0 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| zeno 0.3.3 | Apache-2.0 OR MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| zerocopy 0.8.66 | BSD-2-Clause OR Apache-2.0 OR MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| zerocopy-derive 0.8.66 | BSD-2-Clause OR Apache-2.0 OR MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| zerofrom 0.1.8 | Unicode-3.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| zerofrom-derive 0.1.8 | Unicode-3.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| zeroize 1.9.2 | Apache-2.0 OR MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| zerotrie 0.2.5 | Unicode-3.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| zerovec 0.11.9 | Unicode-3.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| zerovec-derive 0.11.7 | Unicode-3.0 | Preserve licence/copyright and NOTICE if present; verify selected terms |
| zip 4.6.1 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| zlib-rs 0.6.10 | Zlib | Preserve licence/copyright and NOTICE if present; verify selected terms |
| zmij 1.0.23 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| zune-core 0.5.5 | MIT OR Apache-2.0 OR Zlib | Preserve licence/copyright and NOTICE if present; verify selected terms |
| zune-jpeg 0.5.17 | MIT OR Apache-2.0 OR Zlib | Preserve licence/copyright and NOTICE if present; verify selected terms |
| zvariant 5.15.1 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| zvariant_derive 5.15.1 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
| zvariant_utils 4.2.0 | MIT | Preserve licence/copyright and NOTICE if present; verify selected terms |
