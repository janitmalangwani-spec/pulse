# PULSE

[![Website](https://img.shields.io/badge/website-live-b69cff)](https://janitmalangwani-spec.github.io/pulse/)

Source code: <https://github.com/janitmalangwani-spec/pulse>

A minimal, native system monitor built with Rust and `egui`/`eframe`. PULSE
shows live CPU, memory, storage and network telemetry on three focused screens,
plus a process manager and a system-information view. No Electron, no daemon,
no cloud service and no telemetry: every number is read from the local machine.

## Screens

- **Overview** — four glass metric cards with bounded live sparklines. Click a
  card for a detail sheet with larger plots and per-resource breakdowns.
- **Processes** — searchable, sortable process table with auto-refresh, an
  inspector and guarded graceful termination. Critical services, the display
  server, kernel threads, foreign processes and PULSE itself are protected.
- **System** — OS, kernel, processor, memory, GPU, storage, network, temperature
  and power details.
- **Settings** — theme, accent, sampling cadence, graph history, card
  visibility, scroll speed and display preferences. Everything is applied live
  and saved to TOML immediately.

## Platform support

| Platform | Metrics | Termination | Status |
| --- | --- | --- | --- |
| Linux | `/proc`, `/sys`, sysfs hwmon/DRM | `SIGTERM` | Fully supported and tested |
| Android | Linux interfaces that the sandbox exposes | `SIGTERM` where permitted | arm64-v8a APK built with the NDK; mobile layout with top navigation |
| Windows | Native APIs via `sysinfo` (CPU, memory, disks, network, thermal components) | `taskkill` (graceful, no `/F`) | x86_64 standalone `pulse.exe` published |

Unavailable data is shown as **N/A**, never invented. Windows battery state and
GPU utilisation are not exposed by `sysinfo`, so those fields read N/A. Disk I/O
throughput is available from `/proc/diskstats` on Linux only.

## Design

The interface uses a near-black/charcoal/white palette with one restrained
signal accent, large numerals, rounded translucent cards and subtle motion:

- eased page transitions between screens,
- hover lift and accent glow on metric cards,
- animated navigation selection,
- slide/fade toasts.

Below 640 px the header switches to two rows with pill navigation on top
(never a bottom bar), the overview cards stack into one column, modals clamp to
the viewport and the process table drops lower-priority columns so the
important data stays readable.

## Keyboard shortcuts

| Key | Action |
| --- | --- |
| `Ctrl+1` / `Ctrl+2` / `Ctrl+3` | Overview / Processes / System |
| `Ctrl+F` | Focus process search |
| `Ctrl+,` | Settings |
| `F5` | Refresh now |
| `Esc` | Close a modal |

## Building

See [BUILD.md](BUILD.md) for full, platform-specific instructions and the exact
toolchain requirements. At minimum:

```sh
cargo build --release
cargo test
cargo clippy --all-targets --all-features
cargo fmt --check
```

Configuration lives at `$XDG_CONFIG_HOME/pulse/pulse.toml` (default
`~/.config/pulse/pulse.toml`) on Linux; on Windows `dirs` selects the normal
user configuration directory (`%APPDATA%\pulse\pulse.toml`), and on Android
it uses app-private storage.

## Downloads and website

Prebuilt binaries live in [`website/downloads/`](website/downloads) and are
served by the dependency-free static site in [`website/`](website):

- Linux x86_64: `pulse-linux-x86_64.tar.gz`
- Windows x86_64: `pulse-windows-x86_64.zip`
- Android arm64-v8a: `pulse-android-arm64.apk`

Preview the site locally:

```sh
cd website
python3 -m http.server 8000
```

Checksums are listed in `website/downloads/SHA256SUMS.txt`.

GitHub Pages publishes the site from the `website/` folder at
<https://janitmalangwani-spec.github.io/pulse/>.

## Privacy

PULSE makes no outbound network requests. It reads process and hardware
counters locally and keeps bounded history in memory only.
