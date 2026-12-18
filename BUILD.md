# Building PULSE

PULSE is a native Rust application built with `egui`/`eframe`. The monitoring
core is shared; platform-specific sources are selected with `cfg(unix)` /
`cfg(target_os = ...)`. Where `/proc` and `/sys` are unavailable, collectors use
the native `sysinfo` backend instead.

## Linux (fully supported and tested)

Requirements:
- Rust toolchain 1.80+ (stable)
- A C toolchain and the usual X11/Wayland dev packages for `eframe`/`winit`
- (Optional) `nvidia-smi` on the PATH for NVIDIA GPU telemetry

Build and verify:

```sh
cd pulse
cargo build            # debug
cargo build --release  # release binary at target/release/pulse
cargo test             # 47 unit tests
cargo clippy --all-targets --all-features
cargo fmt --check
```

Run:

```sh
./target/release/pulse
```

## Windows (cross-built from Linux with MinGW-w64)

Native Windows build (recommended on a Windows host):

```sh
rustup target add x86_64-pc-windows-msvc
cargo build --target x86_64-pc-windows-msvc --release
```

Cross-build from Linux with the `gnu` target (this is how the published
`pulse.exe` was produced):

```sh
rustup target add x86_64-pc-windows-gnu
cargo build --release --target x86_64-pc-windows-gnu
```

The cross-link needs two pieces of MinGW tooling:

1. **Linker** — `x86_64-w64-mingw32-gcc`, pointed at by a local
   `.cargo/config.toml` (`[target.x86_64-pc-windows-gnu] linker = ...`;
   not committed because the path is host-specific) or the
   `CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER` environment variable. For the
   published build, a MinGW-w64 build (from
   niXman's mingw-builds-binaries) is extracted under
   `~/mingw-w64/mingw64` and driven through wine:
   `~/bin/x86_64-w64-mingw32-gcc` is a one-line wrapper that runs
   `wine ~/mingw-w64/mingw64/bin/x86_64-w64-mingw32-gcc.exe "$@"`.
2. **dlltool** — rustc calls it to generate import libraries for the
   `windows` crate. Zig ships a drop-in `llvm-dlltool`; put a shim named
   `x86_64-w64-mingw32-dlltool` on `PATH`:
   ```sh
   printf '#!/bin/sh\nexec /path/to/zig dlltool "$@"\n' \
     > /tmp/fakebin/x86_64-w64-mingw32-dlltool
   chmod +x /tmp/fakebin/x86_64-w64-mingw32-dlltool
   PATH=/tmp/fakebin:$PATH cargo build --release --target x86_64-pc-windows-gnu
   ```

Result: `target/x86_64-pc-windows-gnu/release/pulse.exe` — a 6.1 MB
standalone x86_64 PE that imports only system DLLs (`kernel32`, `user32`,
`gdi32`, `opengl32`, …) and does not need `pulse.dll`.

`libc` is now a unix-only dependency (it is used only by the `/proc`,
`statvfs(3)` and `kill(2)` paths), so the `x86_64-pc-windows-gnu` target
builds without it.

Windows implementation details:
- CPU: `sysinfo` performance counters (overall, per-core, frequency, model).
- Memory: `sysinfo` total/used/available and swap.
- Storage: `sysinfo::Disks` for volumes, filesystem types and device kinds.
- Network: `sysinfo::Networks` counters, interface names, MAC and Wi-Fi hint.
- Temperature: `sysinfo::Components` thermal sensors.
- System info: `sysinfo` OS/hostname/uptime; battery remains N/A.
- Termination: `taskkill /PID <pid>` without `/F` — a graceful close request,
  with the same PID re-validation, protected-process list and confirmation
  dialog as the Unix path.
- Unavailable values (battery, GPU utilisation, disk I/O throughput) are N/A.

## Android (arm64-v8a APK, sideload)

Requirements:
- Android SDK (platform 35/36, build-tools) and NDK r25+ (`ANDROID_HOME`,
  `ANDROID_NDK_HOME`)
- `cargo-ndk` and the `aarch64-linux-android` Rust target
- Gradle (or Android Studio) with a JDK 17+ for the tiny NativeActivity wrapper

Build the native library and APK (this is how the published APK is built):

```sh
rustup target add aarch64-linux-android
cargo install cargo-ndk
export ANDROID_HOME="$HOME/Android/Sdk"
export ANDROID_NDK_HOME="$HOME/Android/Sdk/ndk/29.0.14206865"
cargo ndk -t arm64-v8a -o android/app/src/main/jniLibs build --release --lib
cd android && gradle assembleRelease
```

The result is `android/app/build/outputs/apk/release/app-release.apk`
(debug-signed for sideloading; `adb install -r app-release.apk`).

The wrapper is a Java-free `android:hasCode="false"` `NativeActivity` that
loads `lib/arm64-v8a/libpulse.so`. The Rust `cdylib` exports `android_main`
and `ANativeActivity_onCreate`; `src/lib.rs` forwards the `AndroidApp` handle
to `eframe`'s `android-native-activity` backend. The same monitoring core uses
`/proc` and `/sys` where the Android sandbox permits access and reports N/A
otherwise.

Mobile layout below 640 px: a two-row top header (brand row plus pill-style
screen navigation — navigation is at the top, not the bottom), stacked cards,
a stacked search/action header and responsive dialogs. The previous bottom
navigation panel has been removed.

Process table refresh explicitly asks `sysinfo` for user and command-line
fields (`ProcessRefreshKind::with_user(Always).with_cmd(Always)`), so the USER
column shows real account names instead of `—`.

## UI and motion

The interface is a translucent "glass" design over a subtle ambient backdrop:
layered low-alpha circles stand in for real backdrop blur, which egui does not
provide. Motion is deliberately short and eased — page fades (240 ms), card
hover lift/glow, animated navigation state and toast slide/fade — so it stays
responsive on modest hardware. Phones (width < 640 px) keep navigation in the
top bar and never render a bottom panel.

## Verification performed for this revision

- `cargo build --release` (Linux): success.
- `cargo test` (Linux): 47 passed, 0 failed.
- `cargo clippy --all-targets --all-features`: clean.
- `cargo fmt --check`: clean.
- `cargo check --target x86_64-pc-windows-gnu`: success, no warnings.
- Windows `pulse.exe`: **produced** — cross-built with the MinGW-w64 linker +
  zig `dlltool` recipe above; validated as an x86_64 PE importing only system
  DLLs. Packaged as `pulse-windows-x86_64.zip` on the website.
- Android `arm64-v8a` APK: **produced** — `cargo ndk` + `gradle
  assembleRelease`; verified manifest (`dev.pulse.monitor`, minSdk 24,
  targetSdk 36), `lib/arm64-v8a/libpulse.so` exports `android_main` and
  `ANativeActivity_onCreate`, packaged in `downloads/pulse-android-arm64.apk`.
  No emulator system image or device was available, so runtime launch on
  Android was not exercised here.

## Notes

- Linux configuration is stored at `$XDG_CONFIG_HOME/pulse/pulse.toml`
  (default `~/.config/pulse/pulse.toml`); `dirs` selects the equivalent user
  config directory on other platforms.
- No telemetry or network access beyond local system interfaces.
- All history buffers are bounded (max 7,200 points per series).
