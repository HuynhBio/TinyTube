<p align="center">
  <img src="assets/logo.png" alt="TinyTube" width="110">
</p>

<h1 align="center">TinyTube</h1>

<p align="center">
  A fast, ad-free, privacy-respecting native YouTube desktop client for <b>Windows</b> and <b>Linux</b>.<br>
  Built with Rust, <a href="https://www.gpui.rs">GPUI</a>, and <a href="https://mpv.io">libmpv</a> — forked from <b>Stream Tube Desktop v1.0.7</b>.
</p>

<p align="center">
  <img src="https://img.shields.io/badge/platform-Windows%20%7C%20Linux-0078D6" alt="Windows and Linux">
  <img src="https://img.shields.io/badge/built%20with-Rust-B7410E" alt="Rust">
  <img src="https://img.shields.io/badge/version-0.1.0-5B5FC7" alt="0.1.0">
  <img src="https://img.shields.io/badge/license-GPL--3.0--or--later-blue" alt="GPL-3.0-or-later license">
</p>

<p align="center">
  <a href="README.md">Tiếng Việt</a> · <b>English</b>
</p>

<p align="center">
  <img src="docs/screenshots/obsidian.png" alt="TinyTube — Obsidian UI Style" width="880">
</p>

---

## Table of Contents

- [5 UI Styles](#5-ui-styles)
- [Highlights](#highlights)
- [Installation](#installation)
  - [Windows](#windows)
  - [Linux](#linux)
  - [Portable Mode](#portable-mode)
  - [Browser Userscript](#browser-userscript)
- [User Guide](#user-guide)
  - [Sign-In, Local Mode & Privacy](#sign-in-local-mode--privacy)
  - [Tabs, Multi-Window & Incognito](#tabs-multi-window--incognito)
  - [On-Device Voice Search](#on-device-voice-search)
  - [Offline Viewing & Downloads](#offline-viewing--downloads)
  - [UI Customization & Themes](#ui-customization--themes)
  - [Data Locations & Backup](#data-locations--backup)
- [Default Keyboard Shortcuts](#default-keyboard-shortcuts)
- [Build from Source](#build-from-source)
- [License & Contributing](#license--contributing)

---

## 5 UI Styles

TinyTube ships with **5 distinct layout styles**, switchable instantly in **Settings → Appearance** with no restart required:

| Style | Description | Preview |
| :--- | :--- | :---: |
| **Obsidian** *(Default)* | Clean, sharp dark slate interface with a balanced 5-column grid and borderless video cards. | <img src="docs/screenshots/obsidian.png" alt="Obsidian style" width="460"> |
| **Cinema** | Theater-focused deep dark canvas with a compact icon sidebar rail and large 4-column thumbnails. | <img src="docs/screenshots/cinema.png" alt="Cinema style" width="460"> |
| **Bento** | Modern floating rounded containers with clear separation between the sidebar and content surface. | <img src="docs/screenshots/bento.png" alt="Bento style" width="460"> |
| **Tiling** | High-density 6-column grid paired with a bottom status bar displaying network status, free offline space, and quick shortcuts. | <img src="docs/screenshots/tiling.png" alt="Tiling style" width="460"> |
| **Editorial** | Warm dark magazine-inspired palette crafted for comfortable long browsing sessions. | <img src="docs/screenshots/editorial.png" alt="Editorial style" width="460"> |

---

## Highlights

### Ad-Free & Privacy-First
- **Zero ads & distractions**: No pre-roll, mid-roll, or promoted ads.
- **Built-in community enhancements**: **SponsorBlock** (auto-skip sponsors/intros/outros), **DeArrow** (anti-clickbait titles & thumbnails), **Return YouTube Dislike**, automatic **AI video labeling**, and granular content filters.
- **Strict privacy**: Works completely without a Google account; signing out automatically wipes all account data, synced subscriptions, watch history, and caches.

### Native libmpv Playback & Multi-Client Engine
- **Up to 4K with hardware decoding**: Codec preference (`AV1`, `VP9`, `H.264`) with smart **Enhanced bitrate** applied only when a genuine Premium stream is present.
- **Resilient multi-client resolution**: Supports `Auto`, `TV`, `visionOS`, `Android VR`, and `yt-dlp` with automatic fallback to `yt-dlp` and **parallel opening prefetch** for both HLS and Adaptive DASH EDL streams.
- **Power-user player controls**: YouTube-style top title & channel overlay, custom subtitle styling, chapters, ultrawide aspect ratios, video rotation, A-B repeat, frame stepping, **Audio-only / Music mode**, auto-detected external player picker (VLC, mpv, MPC-HC/BE, PotPlayer, Celluloid, Haruna, etc.), and **smart auto-pause** when minimized or covered by another window (split-screen & Music-mode aware on Windows and Linux).

### Picture-in-Picture (PiP), Miniplayer & Multi-Window
- **Multi-monitor PiP**: Resizable from all 4 edges & corners, always opening at the bottom-right corner of the active TinyTube window's monitor and restoring the exact Watch/Shorts state on expand.
- **Auto miniplayer on scroll**: Automatically docks a floating miniplayer when scrolling down to comments on watch pages (enabled by default, toggleable in Settings).
- **Browser-style tabs & multi-window**: Drag-and-drop tab tear-off and merge across windows, ordered background tabs (middle-click / `Ctrl+Click`), **Incognito tabs**, quick YouTube link opener (`Ctrl+O`), session restore on startup, and independent multi-tab playback.

### On-Device Voice Search (TinyASR)
- Private, **100% local speech-to-text** right in the search bar (no cloud speech API) with an 80 Hz high-pass filter, noise-gated Soft AGC, and two-tier decoding (`beam = 1` live preview → `beam = 4` full-context finalization).
- **Bilingual auto-detection** via `tinylid` (~4.4 MB), 1-click language switcher pills (`VI` / `EN`, etc.), live clickable **YouTube Suggest** chips while speaking, automatic playback muting while listening, and idle RAM eviction.

### Live Streams, Premieres & Shorts
- **Live & Premieres**: Always joins at the **live edge** with a prominent `LIVE` jump badge, HLS quality picker, live chat, upcoming waiting slates (local timezone), and **real-time concurrent viewer counts** across thumbnails, player, miniplayer, and PiP.
- **Shorts**: Vertical player with quick **Auto-scroll** toggle and optional upload date & view count display.

### Smart Channel Management
- Local or Google-synced subscriptions with pinned **Favorite channels**.
- Automatic categorization into dedicated tabs: **Live** (including active Premieres), **Scheduled live** (sorted by shortest wait time, hiding overdue events), **New videos**, **Inactive channels** (including Shorts), and **Deleted / Terminated channels** with bulk unsubscribe.

### Built-In Free Translation & Music Recognition
- **Free translation**: Google Translate & Microsoft/Bing (auto fallback) with customizable source language, quick top-bar language switcher (16 app languages + *Other languages*), **real-time video subtitle translation** (with bilingual mode), **live chat**, **comments**, **descriptions**, and **highlighted text**.
- **Keyless music recognition**: YouTube Content ID *Music in this video* plus pure-Rust **Shazam v2** acoustic fingerprinting right from the player bar.

### Offline Viewing, Downloads & Performance
- **Dedicated Offline videos library**: Enabled by default at 720p with automatic offline mode when disconnected, native folder pickers, and a **disk usage dashboard** (GB/% & Bar/Pie charts) with customizable warning and lock limits.
- **Multi-track downloads**: Download high-resolution video, audio tracks, and subtitles via `yt-dlp` and `FFmpeg`.
- **Native speed & smooth animations**: Deferred post-window background init, non-blocking cached SQLite reads, virtualized dynamic lists, `mimalloc`, and GPU-smooth cross-platform animations on Windows, Wayland & X11 (4 presets: **Standard**, **Fluid**, **Minimal**, **Off**).
- **16 synced languages**: Vietnamese (`vi`, default), `en`, `ar`, `az`, `de`, `es-419`, `fr`, `ja`, `kk`, `pl`, `pt`, `ru`, `tr`, `uk`, `zh-CN`, `zh-TW`.
- **Hardened security**: No background self-updater; pinned YouTube JS challenge solver (`yt-dlp/ejs 0.9+`) verified via SHA-256 and executed sandboxed (zero-permission Deno with automatic fallback to built-in QuickJS).

---

## Installation

Download the latest release from the **[GitHub Releases](https://github.com/HuynhBio/TinyTube/releases)** page.

### Windows

- **Archive (`.7z`)**: Extract anywhere (using 7-Zip, WinRAR, or Windows Explorer) and run `tinytube.exe` (`libmpv-2.dll` is bundled; no extra dependencies needed).

### Linux

- **Archive (`.7z`)**: Extract anywhere and run `./tinytube` directly (or run `./install.sh` if included to create a per-user desktop entry without root):
  ```sh
  7z x TinyTube-*-linux-*.7z
  cd TinyTube-*
  chmod +x tinytube
  ./tinytube
  ```
- **Runtime requirements**: `libmpv` is required for video playback, along with dynamically linked system libraries (`openssl`, `sqlite3` — pre-installed on most distros) and a Vulkan driver (such as `mesa-vulkan-drivers` if not already installed):
  - **Debian / Ubuntu**: `sudo apt install libmpv2 libsqlite3-0` *(Ubuntu 22.04: `libmpv1`)*
  - **Fedora / RHEL**: `sudo dnf install mpv-libs sqlite-libs`
  - **Arch Linux / Manjaro**: `sudo pacman -S mpv sqlite`
  - **openSUSE**: `sudo zypper install libmpv2 libsqlite3-0`

### Portable Mode

Create an empty file named `tinytube.portable` next to the executable (`tinytube.exe` or `tinytube`):

```powershell
# Windows (PowerShell)
New-Item -ItemType File -Path .\tinytube.portable
```
```sh
# Linux
touch ./tinytube.portable
```

All config/database files (`config/`), voice search models (`tinyasr/`), tools (`yt-dlp/`, `ffmpeg/`), and offline videos (`offline/`) stay self-contained inside the executable folder. Delete `tinytube.portable` to return to normal mode.

### Browser Userscript

TinyTube includes a companion userscript at [`userscript/tinytube.user.js`](userscript/tinytube.user.js) for Tampermonkey / Violentmonkey:

1. Install **Tampermonkey** or **Violentmonkey** in your browser.
2. Open [`tinytube.user.js`](https://raw.githubusercontent.com/HuynhBio/TinyTube/main/userscript/tinytube.user.js) to install it.
3. On any YouTube video, Short, channel, or playlist page, click **Open in TinyTube** to hand it off directly to the desktop app **at your current playback timestamp** (via `tinytube://`).

---

## User Guide

### Sign-In, Local Mode & Privacy
- TinyTube works **out of the box without signing in**: subscriptions, watch history, Watch Later, and playlists are stored locally in SQLite.
- To sync your YouTube subscriptions and history, click **Sign in** at the top-right corner.
- Signing out immediately wipes all account data, synced subscriptions, history, and caches for clean privacy.

### Tabs, Multi-Window & Incognito
- **Background tabs**: **Middle-click** or **`Ctrl+Click`** any video/channel to open it in a background tab in sequential order.
- **Tear-off & merge windows**: Drag any tab out to spawn a new window, or drop it onto another window's tab bar to merge.
- **Incognito tabs (`Ctrl+Shift+N`)**: Watch and search without recording anything to history.
- **Quick link opener (`Ctrl+O`)**: Paste any YouTube URL (video, Shorts, live stream, channel, playlist) into the dialog or directly into the search bar.

### On-Device Voice Search
1. Click the **microphone** icon in the search bar or press **`Ctrl+Shift+S`**.
2. On first use, TinyTube downloads the local speech model (~35 MB) and `tinylid` language detector (~4.4 MB).
3. Speak naturally in Vietnamese, English, or mixed bilingual phrases; active playback mutes automatically while listening.
4. Click live **YouTube Suggest** chips directly as they appear, or toggle the language pill (`VI` / `EN`) with one click.

### Offline Viewing & Downloads
- **Download tools**: For downloads above 360p (multi-track audio & subtitles), open **Settings → Downloads** to let TinyTube fetch `yt-dlp` and `FFmpeg` automatically (or use system-installed versions).
- **Offline videos**: Save videos to your **Offline videos** library (720p default). When your connection drops, TinyTube seamlessly enters offline mode.
- **Disk quota dashboard**: Monitor usage (GB/% & Bar/Pie charts) and configure warning/lock thresholds in **Settings → Downloads**.

### UI Customization & Themes
- Open **Settings → Appearance** to:
  - Switch between **5 UI styles** (`Obsidian`, `Cinema`, `Bento`, `Tiling`, `Editorial`).
  - Build **Custom themes** across 14 color slots (live HSLA sliders, `#RRGGBB`/`#RRGGBBAA` hex input, JSON import/export).
  - Fine-tune global **window background opacity** and independent **per-layer transparency**.
  - Choose animation presets (**Standard**, **Fluid**, **Minimal**, **Off**) and switch among **16 languages**.

### Data Locations & Backup

| Mode / OS | Data Directory (`settings.json`, `tinytube.db`, `offline/`, etc.) |
| :--- | :--- |
| **Windows** | `%APPDATA%\TinyTube` |
| **Linux** | `~/.local/share/TinyTube` *(or `$XDG_DATA_HOME/TinyTube`)* |
| **Portable** | Executable directory (`config/`, `offline/`, `tinyasr/`, `yt-dlp/`, `ffmpeg/`) |
| **Custom** | Set the `TINYTUBE_DATA_DIR` environment variable |

---

## Default Keyboard Shortcuts

All shortcuts can be searched and customized in **Settings → Shortcuts** (`Ctrl+,`).

<details>
<summary><b>Playback</b></summary>

| Shortcut | Action |
| :--- | :--- |
| `K` *(or `Space`)* | Play / pause |
| `←` / `→` | Seek backward / forward (short) |
| `J` / `L` | Seek backward / forward 10s |
| `↑` / `↓` | Volume up / down |
| `M` | Mute / Unmute |
| `C` | Toggle Subtitles/CC |
| `Shift+C` | Toggle real-time subtitle translation |
| `<` / `>` | Decrease / Increase playback speed |
| `Backspace` | Reset playback speed to 1x |
| `Ctrl+Shift+↑` / `↓` | Raise / Lower video quality |
| `Shift+L` | Toggle loop |
| `Shift+S` | Capture video screenshot |
| `Shift+E` | Jump to live edge |
| `,` / `.` | Previous / Next frame (while paused) |
| `Ctrl+←` / `Ctrl+→` | Previous / Next chapter |
| `Shift+P` / `Shift+N` | Previous / Next video |
| `A` | Toggle Audio-only mode |
| `Shift+A` / `Shift+B` / `Shift+X` | A-B repeat: mark A / mark B / clear |

</details>

<details>
<summary><b>Player View</b></summary>

| Shortcut | Action |
| :--- | :--- |
| `F` | Full screen |
| `T` | Theater mode |
| `'` | Fill window |
| `I` | Miniplayer |
| `Z` | Cycle aspect ratio |
| `R` | Rotate video |
| `Shift+I` | Stats for nerds |

</details>

<details>
<summary><b>Navigation & App</b></summary>

| Shortcut | Action |
| :--- | :--- |
| `/` | Focus search |
| `Ctrl+Shift+S` | Voice search |
| `Ctrl+B` | Toggle sidebar |
| `Ctrl+R` | Refresh |
| `Alt+←` / `Alt+→` | Back / Forward |
| `Ctrl+T` | New tab |
| `Ctrl+Shift+N` | New incognito tab |
| `Ctrl+W` | Close tab |
| `Ctrl+Tab` / `Ctrl+Shift+Tab` | Next / Previous tab |
| `Ctrl+N` | New window |
| `Ctrl+O` | Open YouTube link |
| `Ctrl+,` | Open settings |
| `Ctrl+=` / `Ctrl+-` / `Ctrl+0` | Zoom in / Zoom out / Reset zoom |

</details>

---

## Build from Source

General prerequisites: **Rust 1.92+** and **Git**.

### Option 1: Automated Build Scripts (Recommended)

Both scripts automatically verify the Rust version, compiler toolchain, system development libraries (`openssl`, `sqlite3`, Wayland/X11/Vulkan, etc.), `libmpv`, and `7-Zip`, printing exact install commands if anything is missing. Both pass `--locked` by default for reproducible builds against `Cargo.lock`:

* **Windows (PowerShell)**:
  ```powershell
  git clone https://github.com/HuynhBio/TinyTube.git
  cd TinyTube
  .\tools\build-windows.ps1                          # Check dependencies & build release (--locked)
  .\tools\build-windows.ps1 -MinSize                 # Build minimal-size binary (release-min + nightly build-std)
  .\tools\build-windows.ps1 -MinSize -Package        # Minimal-size build & package .7z into dist\
  .\tools\build-windows.ps1 -Target x86_64-pc-windows-msvc -Package
  .\tools\build-windows.ps1 -CheckOnly               # Check dependencies only (add -MinSize to verify nightly)
  .\tools\build-windows.ps1 -NoVoiceSearch           # Omit voice search (tinyasr/cpal)
  .\tools\build-windows.ps1 -Test -Package           # Build, test & package .7z into dist\
  .\tools\build-windows.ps1 -Package -Installer      # Also build setup.exe (if Inno Setup 6 is installed)
  ```

* **Linux (Ubuntu / Debian / Fedora / Arch / openSUSE)**:
  ```sh
  git clone https://github.com/HuynhBio/TinyTube.git
  cd TinyTube
  chmod +x tools/build-linux.sh
  ./tools/build-linux.sh                             # Check dependencies & build release (--locked)
  ./tools/build-linux.sh --min-size                  # Build minimal-size binary (release-min + nightly build-std)
  ./tools/build-linux.sh --min-size --package        # Minimal-size build & package .7z into dist/
  ./tools/build-linux.sh --target x86_64-unknown-linux-gnu --package
  ./tools/build-linux.sh --check-only                # Check dependencies only (add --min-size to verify nightly)
  ./tools/build-linux.sh --no-voice-search           # Omit voice search (tinyasr/cpal/ALSA)
  ./tools/build-linux.sh --test --package            # Build, test & package .7z into dist/
  ```
  > **`.7z` packaging note**: Both scripts invoke `7z` / `7zz` with maximum LZMA2 compression (`-mx=9 -mfb=64 -md=64m -ms=on`). If 7-Zip is not installed (`winget install 7zip.7zip` on Windows; `p7zip-full` / `7zip` on Linux), they automatically fall back to `.zip` (Windows) or `.tar.gz` (Linux).

---

### Option 2: Full Manual Build

#### Windows (Manual)

1. **Install required tools**:
   * **Rust 1.92+**: install from [rustup.rs](https://rustup.rs) or `winget install Rustlang.Rustup` *(or run `rustup update stable`)*.
   * **Visual Studio Build Tools (C++ x64) & Windows 10/11 SDK**: install the **Desktop development with C++** workload (provides `cl.exe`, `link.exe`, and `rc.exe` for `embed-resource`).
   * **Git**: `winget install Git.Git`.
   * **7-Zip *(optional, for `.7z` packaging)***: `winget install 7zip.7zip`.

2. **Clone & prepare `libmpv-2.dll`**:
   ```powershell
   git clone https://github.com/HuynhBio/TinyTube.git
   cd TinyTube
   ```
   * During build, `build.rs` automatically locates `libmpv-2.dll` in `third_party\mpv\` / `PATH`, or downloads a SHA-256-verified copy and places it next to the built `tinytube.exe`.
   * To supply your own `third_party\mpv\libmpv-2.dll` and disable auto-download, set `$env:TINYTUBE_SKIP_DLL_FETCH = "1"`.
   * To build the minimal standalone `libmpv-2.dll` (< 10 MB, no Vulkan/MinGW DLL deps) via MSYS2, run `bash tools/mpv-minimal/build-libmpv-windows.sh`.

3. **Compile, test & run**:
   * **Standard `release` build (Rust `stable`)**:
     ```powershell
     cargo build --release --locked
     cargo test --release --locked
     .\target\release\tinytube.exe
     ```
   * **Minimal-size build (`--profile release-min` + minimal `std`, pinned Rust nightly in [`tools/rust-nightly-toolchain.txt`](tools/rust-nightly-toolchain.txt))**:
     ```powershell
     # Install the pinned nightly toolchain with rust-src (one-time)
     rustup toolchain install nightly-2026-12-29 --component rust-src

     # Always specify --target and --locked explicitly
     $env:RUSTFLAGS = "-Zunstable-options -C panic=immediate-abort -Zlocation-detail=none"
     cargo +nightly-2026-12-29 build `
       --profile release-min `
       --target x86_64-pc-windows-msvc `
       --locked `
       -Z build-std=std,panic_abort `
       -Z build-std-features=optimize_for_size
     Remove-Item Env:RUSTFLAGS
     # Output binary: target\x86_64-pc-windows-msvc\release-min\tinytube.exe
     ```

4. **Manual `.7z` packaging *(optional)***:
   ```powershell
   # Place tinytube.exe, libmpv-2.dll, README.md, LICENSE, and assets\licenses\* in TinyTube-0.1.0-windows-x64, then run:
   7z a -t7z -m0=lzma2 -mx=9 -mfb=64 -md=64m -ms=on dist\TinyTube-0.1.0-windows-x64.7z TinyTube-0.1.0-windows-x64
   ```

#### Linux (Manual)

1. **Install Rust 1.92+**:
   ```sh
   curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
   # Or if rustup is already installed:
   rustup update stable
   ```

2. **Install build & runtime system packages for your distribution**:
   * **Ubuntu / Debian**:
     ```sh
     sudo apt-get update
     sudo apt-get install -y \
       build-essential pkg-config cmake clang git \
       libfontconfig1-dev libfreetype-dev libwayland-dev \
       libxkbcommon-dev libxkbcommon-x11-dev \
       libx11-dev libx11-xcb-dev libxcb1-dev libxcb-xkb-dev \
       libvulkan-dev libssl-dev libsqlite3-dev libzstd-dev libasound2-dev \
       libmpv2 mesa-vulkan-drivers p7zip-full
     # Note: on Ubuntu 22.04, replace `libmpv2` with `libmpv1`
     ```
   * **Fedora / RHEL**:
     ```sh
     sudo dnf install -y \
       gcc gcc-c++ make pkgconf-pkg-config cmake clang git \
       fontconfig-devel freetype-devel wayland-devel \
       libxkbcommon-devel libxkbcommon-x11-devel \
       libX11-devel libxcb-devel vulkan-loader-devel \
       openssl-devel sqlite-devel libzstd-devel alsa-lib-devel \
       mpv-libs mesa-vulkan-drivers p7zip-plugins
     ```
   * **Arch Linux / Manjaro**:
     ```sh
     sudo pacman -S --needed \
       base-devel pkgconf cmake clang git \
       fontconfig freetype2 wayland libxkbcommon libxkbcommon-x11 \
       libx11 libxcb vulkan-icd-loader openssl sqlite zstd alsa-lib \
       mpv mesa 7zip
     ```
   * **openSUSE**:
     ```sh
     sudo zypper install -y \
       gcc gcc-c++ make pkg-config cmake clang git \
       fontconfig-devel freetype2-devel wayland-devel \
       libxkbcommon-devel libxkbcommon-x11-devel \
       libX11-devel libxcb-devel vulkan-devel \
       libopenssl-devel sqlite3-devel libzstd-devel alsa-devel \
       libmpv2 7zip
     ```
   * **NixOS / Nix Flakes**: supported out of the box via [flake.nix](flake.nix):
     ```sh
     nix build        # Build the complete package
     nix develop      # Enter a dev shell with Rust and all libraries
     ```

3. **Compile, test & run**:
   * **Standard `release` build (Rust `stable`)**:
     ```sh
     git clone https://github.com/HuynhBio/TinyTube.git
     cd TinyTube
     cargo build --release --locked
     cargo test --release --locked
     ./target/release/tinytube
     ```
   * **Minimal-size build (`--profile release-min` + minimal `std`, pinned Rust nightly in [`tools/rust-nightly-toolchain.txt`](tools/rust-nightly-toolchain.txt))**:
     ```sh
     # Install the pinned nightly toolchain with rust-src (one-time)
     rustup toolchain install nightly-2026-12-29 --component rust-src

     # Always specify --target and --locked explicitly
     RUSTFLAGS="-Zunstable-options -C panic=immediate-abort -Zlocation-detail=none" \
       cargo +nightly-2026-12-29 build \
         --profile release-min \
         --target x86_64-unknown-linux-gnu \
         --locked \
         -Z build-std=std,panic_abort \
         -Z build-std-features=optimize_for_size
     # Output binary: target/x86_64-unknown-linux-gnu/release-min/tinytube
     ```
   * **Manual `.7z` packaging *(optional)***:
     ```sh
     # Place tinytube, tinytube.png (from assets/logo.png), packaging/linux/tinytube.desktop,
     # packaging/linux/install.sh, LICENSE, and README.md in TinyTube-0.1.0-linux-x86_64, then run:
     7z a -t7z -m0=lzma2 -mx=9 -mfb=64 -md=64m -ms=on dist/TinyTube-0.1.0-linux-x86_64.7z TinyTube-0.1.0-linux-x86_64
     ```
   > **Linux tips**: Force a specific display backend via `TINYTUBE_BACKEND=x11 ./target/release/tinytube` or `TINYTUBE_BACKEND=wayland ./target/release/tinytube`. To install a desktop entry for the current user, place `tinytube`, `tinytube.png`, `tinytube.desktop`, and `install.sh` in the same folder and run `./install.sh`.

#### Additional Build Options
* **`[profile.release]` vs `[profile.release-min]`**:
  - `[profile.release]`: default `stable` Rust release profile, balancing compile speed and binary size.
  - `[profile.release-min]`: dedicated minimal-size profile in `Cargo.toml` (`lto = "fat"`, `opt-level = "z"`, `strip = "symbols"`, `overflow-checks = false`, `debug-assertions = false`), designed to pair with the pinned nightly (`nightly-2026-12-29`) and `-Z build-std=std,panic_abort` for the smallest possible binary.
* **Build without On-Device Voice Search (`--no-default-features`)**: Omits `tinyasr` / `cpal` (saves an extra ~1–2 MB; on Linux `libasound2-dev` / `alsa-lib-devel` is not required):
  ```sh
  cargo build --release --locked --no-default-features
  ```
* **Optional runtime tools**: Install `yt-dlp` and `ffmpeg` (for downloads above 360p) or let TinyTube download them in **Settings → Downloads**. `deno` is optional (TinyTube includes a built-in QuickJS fallback for YouTube JS challenges).

---

## License & Contributing

- **TinyTube**: Forked from **Stream Tube Desktop v1.0.7**, licensed under the **[GNU General Public License v3.0 or later (GPL-3.0-or-later)](LICENSE)**.
- **Upstream & Third-Party Notices**: See the preserved upstream MIT notice and bundled component licenses (`tinyasr`, `libmpv`, `GPUI`, etc.) in [assets/licenses/THIRD_PARTY_LICENSES.md](assets/licenses/THIRD_PARTY_LICENSES.md).
- **Contributing**: Bug reports, feature requests, and Pull Requests are welcome — see [CONTRIBUTING.md](CONTRIBUTING.md).

*Independent project, not affiliated with YouTube or Google.*

