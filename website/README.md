# PULSE website

A dependency-free static site for downloading PULSE on Linux, Android and Windows.

Repository: <https://github.com/janitmalangwani-spec/pulse>

## Run locally

```bash
cd ~/Work/pulse-website
python3 -m http.server 8000
```

Then open <http://localhost:8000>.

Opening `index.html` directly also works, though `file://` may block the
copy-to-clipboard buttons; use the local server for a faithful preview.

## What is here

```
index.html                          Page structure and all copy
styles.css                          Design tokens, layout, states, responsive rules
app.js                              Copy buttons, reveals, active nav, screenshot lightbox
assets/pulse.svg                    Brand icon (from the app)
assets/pulse-icon.png               Raster icon
assets/pulse-overview.png           Hero / overview screenshot (copy)
assets/pulse-processes.png          Processes screenshot (copy)
assets/screen-overview.png          Overview screen for the screenshot gallery
assets/screen-processes.png         Processes screen for the screenshot gallery
assets/screen-system.png            System screen for the screenshot gallery
assets/screen-sensors.png           Sensors / power screen for the screenshot gallery
assets/screen-processor.png         Processor detail dialog
assets/screen-memory.png            Memory detail dialog
downloads/pulse-linux-x86_64.tar.gz   Linux release binary + icon + README
downloads/pulse-windows-x86_64.zip    Windows x86_64 exe + icon + README
downloads/pulse-android-arm64.apk     Android arm64 APK (debug-signed)
downloads/SHA256SUMS.txt              Checksums for all downloads
```

## Updating a binary

1. Build Linux: `cd ~/rust/pulse && cargo build --release`, then tar
   `target/release/pulse` with `pulse.svg` and `README.txt`.
2. Build Windows: `cargo build --release --target x86_64-pc-windows-gnu`,
   then zip `pulse.exe` with `pulse.svg` and `README.txt`.
3. Build Android: `cargo ndk -t arm64-v8a -o android/app/src/main/jniLibs build --release --lib`
   then `cd android && gradle assembleRelease` and copy
   `app/build/outputs/apk/release/app-release.apk` to
   `downloads/pulse-android-arm64.apk`.
4. Replace the files in `downloads/`, update the sizes in `index.html`, and
   regenerate `SHA256SUMS.txt` with `sha256sum ... > SHA256SUMS.txt`.

## Android

`downloads/pulse-android-arm64.apk` is built from the same crate as the desktop
app using NDK r29 and `cargo-ndk`. The manifest is a Java-free NativeActivity
(`android:hasCode="false"`) loading `lib/arm64-v8a/libpulse.so`. On phones the
PULSE app uses a two-row **top** header with pill navigation (no bottom bar),
stacked cards and a responsive process table. The APK is debug-signed for
sideloading (`adb install -r pulse-android-arm64.apk`).

## Windows

`downloads/pulse-windows-x86_64.zip` contains a standalone `pulse.exe` that runs
on Windows 10+ (x86_64). It was cross-built from Linux with the MinGW-w64
toolchain: rustc needs `x86_64-w64-mingw32-gcc` as the linker and a `dlltool`
(LLVM's `llvm-dlltool`, shipped with zig, works) for the `windows` crate's
import libraries. The exe imports only system DLLs and needs no installer.

## Screenshots and motion

The screenshot gallery uses native `<dialog>` with a small progressive
enhancement in `app.js` for click-to-zoom and arrow-key browsing.

Motion is deliberately restrained: staggered scroll reveals, a sliding active
nav pill, a scroll-progress line, header elevation, pointer-follow card glows,
button/card hover lifts and short lightbox transitions. All animated properties
are `transform` and `opacity`, UI transitions last 150–300 ms, and everything
is disabled under `prefers-reduced-motion: reduce`. Scroll-reveal hiding is
scoped to a `.js` class set in `<head>`, so the full page stays readable with
JavaScript disabled.

## Deploying

It is plain static HTML — copy the folder to any static host (GitHub Pages,
Cloudflare Pages, nginx, etc.). No build step is required.
