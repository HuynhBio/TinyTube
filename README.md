<p align="center">
  <img src="assets/logo.png" alt="TinyTube" width="110">
</p>

<h1 align="center">TinyTube</h1>

<p align="center">
  A fast, ad-free native YouTube desktop client for <b>Windows</b> and <b>Linux</b>.<br>
  Built with Rust, <a href="https://www.gpui.rs">GPUI</a>, and <a href="https://mpv.io">libmpv</a>.
</p>

<p align="center">
  <img src="https://img.shields.io/badge/platform-Windows%20%7C%20Linux-0078D6" alt="Windows and Linux">
  <img src="https://img.shields.io/badge/built%20with-Rust-B7410E" alt="Rust">
  <img src="https://img.shields.io/badge/version-0.1.0-5B5FC7" alt="0.1.0">
  <img src="https://img.shields.io/badge/license-MIT-green" alt="MIT license">
</p>

<p align="center">
  <b>English</b> · <a href="README.vi.md">Tiếng Việt</a>
</p>

<p align="center">
  <img src="docs/screenshots/home.png" alt="TinyTube" width="880">
</p>

## Highlights

- **Ad-free & distraction-free**: No pre-roll/mid-roll/promoted ads; built-in **SponsorBlock**, **DeArrow**, **Return YouTube Dislike**, automatic **AI video detection**, and granular content filters.
- **Native libmpv playback & fast multi-client engine**: Up to 4K with hardware decoding, AV1/VP9/H.264 codec preference (with smart **Enhanced bitrate** for genuine Premium streams), resilient multi-client resolution (`Auto`, `TV`, `visionOS`, `Android VR`, `yt-dlp`) with automatic fallback to `yt-dlp` and **parallel opening prefetch** for both HLS and Adaptive DASH EDL streams, YouTube-style top title & channel overlay, custom subtitle styling, chapters, ultrawide aspect ratios, video rotation, A-B repeat, frame stepping, Music mode, **auto-detected external player** picker (VLC, mpv, MPC-HC/BE, PotPlayer, Celluloid, Haruna, etc.), and **smart auto-pause** when minimized or covered by another window (split-screen & Music-mode aware on Windows and Linux).
- **Multi-monitor Picture-in-Picture & Miniplayer**: Resizable PiP from all 4 edges & corners, opening consistently at the bottom-right corner of the active TinyTube window's monitor and seamlessly restoring back to the exact Watch/Shorts state on expand; automatic **mini player while scrolling** past the video to comments on watch pages (enabled by default, toggleable in Settings).
- **Browser-style tabs, adaptive top bar & multi-window**: Multi-window drag-and-drop tab tear-off/merge (new windows inherit the active window's size and stay clamped inside screen work-area bounds), responsive top bar with compact layout & overflow menu so quick-access icons never disappear in narrow windows, ordered background tabs (middle-click / `Ctrl+Click` line up in open order), **Incognito tabs**, quick `Ctrl+O` YouTube link opener, session restore on startup, and independent multi-tab playback.
- **5 UI styles, custom themes & layered transparency**: Switch between **Obsidian**, **Cinema**, **Bento**, **Tiling**, and **Editorial** layouts; build and share **Custom themes** across 14 color slots (live HSLA sliders, `#RRGGBB`/`#RRGGBBAA` hex input, curated swatches, JSON import/export); fine-tune global window **background opacity** and independent **per-layer transparency**.
- **On-device Voice Search (TinyASR + Bilingual Auto-LID)**: Private, local speech-to-text right in the search bar (no cloud speech API) with an 80 Hz high-pass filter, noise-gated Soft AGC, two-tier decoding (`beam = 1` live preview → `beam = 4` full-context finalization), **bilingual auto-detection** via `tinylid` (~4.4 MB), 1-click language switcher pills (`VI` / `EN`, etc.), live clickable **YouTube Suggest** chips & smart mixed-language refinement, automatic playback muting while listening, and on-demand model packs (~35 MB) auto-evicted from RAM when idle.
- **Fast startup & low-overhead GPUI performance**: Deferred post-window background initialization, non-blocking cached SQLite reads, virtualized dynamic lists (`uniform_list`/`list`), zero-copy `Arc`/`SharedString` hot paths, scoped view notifications, and `mimalloc` global allocator.
- **GPU-smooth cross-platform UI animations**: Smooth YouTube-style slide-over sidebar drawer and GPU-driven transitions across menus, dialogs, and pages on both Windows and Linux (Wayland & X11) without mid-animation grid reflows, selectable across 4 presets (**Standard**, **Fluid**, **Minimal**, **Off**).
- **Live streams, Premieres & Shorts**: Always joins live streams at the **live edge** with an easy-to-hit `LIVE` jump badge, HLS quality picker, live chat, upcoming waiting slates (background thumbnail + local timezone), real-time concurrent viewer counts (thumbnail, player, miniplayer, PiP), Shorts vertical player with quick **Auto-scroll** toggle, and optional Shorts date & view count.
- **Smart channel management**: Local or Google-synced subscriptions, **Favorite channels**, automatic status tracking & dedicated channel tabs for **Live** (including active Premieres), **Scheduled live** (including upcoming Premieres, sorted by shortest wait time and hiding overdue events), **New videos**, **Inactive channels** (including Shorts), and **Deleted / Terminated channels** with bulk unsubscribe.
- **Built-in free translation**: Google Translate & Microsoft/Bing (auto fallback) with **customizable source language** (auto-detect or manual), quick top-bar language switcher (16 app languages + *Other languages* submenu), **real-time video subtitles** matching native caption size (with bilingual mode), **on-demand live chat**, **comments**, **descriptions**, and **highlighted text**.
- **Free music recognition**: YouTube Content ID *Music in this video* plus pure-Rust **Shazam v2** acoustic fingerprinting right from the player bar (no API key).
- **Offline viewing & downloads**: Dedicated **Offline videos** library (enabled by default at 720p) with automatic offline mode, native folder pickers for download & offline directories, disk usage dashboard (GB/% & Bar/Pie charts), customizable warning/lock limits, and multi-track/subtitle downloads via `yt-dlp` & `FFmpeg`.
- **Clean 8-section Settings & 16 synced languages**: Organized into 8 logical sections with grouped sub-cards, unclipped auto-scrolling dropdowns that keep the active selection in view, customizable keyboard shortcuts, and live search across all settings; fully localized in **16 languages** (`en`, `vi`, `ar`, `az`, `de`, `es-419`, `fr`, `ja`, `kk`, `pl`, `pt`, `ru`, `tr`, `uk`, `zh-CN`, `zh-TW`).
- **Hardened security & Portable mode**: No background self-updater; pinned YouTube JS challenge solver (`yt-dlp/ejs 0.9+`) verified via SHA-256 and executed sandboxed (zero-permission Deno with automatic fallback to built-in QuickJS) with manual/on-failure-only updates; strict `http`/`https` link validation and safe archive extraction. Drop an empty `tinytube.portable` file next to the executable to keep `config/`, `offline/`, `tinyasr/`, `yt-dlp/`, and `ffmpeg/` self-contained.

## Install

Download the latest release for Windows (`.exe` / `.zip`) or Linux (`.deb`, `.rpm`, `.AppImage`, `.tar.gz`) from the [Releases page](https://github.com/HuynhBio/TinyTube/releases), or build from source below.

### Portable mode

Create an empty file named `tinytube.portable` next to the executable:

```powershell
# Windows (PowerShell)
New-Item -ItemType File -Path .\tinytube.portable
```
```sh
# Linux
touch ./tinytube.portable
```

All config/database files (`config/`), voice search models (`tinyasr/`), tools (`yt-dlp/`, `ffmpeg/`), and offline videos (`offline/`) stay inside the executable folder. Delete the file to return to normal mode.

## Build from source

Requires **Rust 1.92+**. On Windows, `build.rs` automatically locates or downloads `libmpv-2.dll` (see `assets/licenses/` and `tools/mpv-minimal/build-libmpv-windows.sh` for building the minimal standalone DLL under 10 MB).

```powershell
git clone https://github.com/HuynhBio/TinyTube.git
cd TinyTube
cargo build --release
```

To compile without on-device voice search (`tinyasr` / `cpal`), pass `--no-default-features`:

```powershell
cargo build --release --no-default-features
```

On Linux, install the dependencies listed in [`.github/workflows/linux.yml`](.github/workflows/linux.yml) before running `cargo build --release`.

## License

- **Source code**: [MIT](LICENSE)
- **Default prebuilt binaries**: Subject to **GNU GPL v3.0 or later** due to statically linked [tinyasr](assets/licenses/tinyasr-LICENSE.txt) (`GPL-3.0-or-later`, omit with `--no-default-features`) and bundled [libmpv](assets/licenses/libmpv-LICENSE.txt) (`GPLv3` on Windows).
- **Third-party notices**: See [assets/licenses/THIRD_PARTY_LICENSES.md](assets/licenses/THIRD_PARTY_LICENSES.md).

Independent project, not affiliated with YouTube or Google.
