# Changelog

[Tiếng Việt](CHANGELOG.md) · **English**

All notable changes to **TinyTube** are documented in this file.
Format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and [Semantic Versioning](https://semver.org/).

## [0.1.0] - 2026-12-31

### Added
- **Initial release of TinyTube** — a fast, lightweight native YouTube desktop client for Windows and Linux, forked from **Stream Tube Desktop v1.0.7** and built with Rust, GPUI, and `libmpv`.
- **Identity & Localization**:
  - Redesigned geometric TinyTube logo and matching accent app icons.
  - Set **Vietnamese (`vi`)** as the default app, YouTube, and caption language (16 languages included).
  - Vietnamese-primary [README.md](README.md) and English [README.en.md](README.en.md) with updated screenshots for all 5 UI styles (*Obsidian*, *Cinema*, *Bento*, *Tiling*, *Editorial*) and complete script + manual build guides.
- **Performance & Rendering**:
  - Zero-copy DXGI/D3D11 shared texture video rendering on Windows with automatic software fallback (`"sw"`).
  - Isolated `VideoSurface` and `AmbientGlow` rendering (0 Hz idle UI thread while watching video with controls hidden).
  - Instant startup with Frame-1 home snapshot and 64 MiB LRU on-disk thumbnail cache (disabled in Incognito mode).
  - Fast playback startup with pre-warmed engine/TLS, parallel opening prefetch for live & VOD HLS/DASH streams, hedged multi-client fallback, and HTTP/1.1 Keep-Alive local proxy.
- **Desktop & Playback Features**:
  - Ad-free playback up to 4K, SponsorBlock, DeArrow, Return YouTube Dislike, PiP & auto Miniplayer, multi-window tabs, 5 UI styles & custom themes, on-device Voice Search (TinyASR), real-time bilingual subtitle translation, Shazam v2 music recognition, offline video library, and browser userscript (`tinytube://`).
  - Linux XWayland idle-inhibit support via non-blocking D-Bus fallback (`org.freedesktop.ScreenSaver` → `org.freedesktop.portal.Inhibit`) so screens remain awake during video playback even when X11 `MIT-SCREEN-SAVER` is unavailable.
- **Build, Packaging & Size Optimization**:
  - Automated dependency-checking build & `.7z` packaging scripts for Windows (`tools/build-windows.ps1`) and Linux (`tools/build-linux.sh`).
  - Dedicated `[profile.release-min]` Cargo profile with pinned Rust nightly (`tools/rust-nightly-toolchain.txt`, `nightly-2026-12-29`) and minimal `-Z build-std` support (`--min-size`, explicit `--target` and `--locked`).

### Changed
- **License**: Switched project license to **GNU General Public License v3.0 or later (`GPL-3.0-or-later`)** while preserving the original upstream MIT copyright notice (`assets/licenses/UPSTREAM-MIT-LICENSE.txt` and `assets/licenses/THIRD_PARTY_LICENSES.md`).
- **Smaller Linux binary**:
  - Deduplicated `zbus` across the Linux dependency tree by pinning `notify-rust <4.19` onto `zbus 5`.
  - Switched `ureq` on Linux to system OpenSSL (`native-tls-no-default`) instead of bundling `rustls`, `ring`, and `webpki-roots`.
  - Trimmed unused `metal` and `webgpu` backends from Linux `wgpu` builds (retaining Vulkan and OpenGL ES).
  - Dynamically linked system `libsqlite3` on Linux instead of bundling SQLite.
- **Distribution format**: Standardized pre-built releases on `.7z` archives for both Windows and Linux.

### Fixed
- **Live stream audio dropout & slow startup**: Removed FFmpeg `reconnect_streamed=1` that caused chunked YouTube HLS segments to loop on EOF and overflow the audio demuxer queue; added HTTP `416` range guards, live HLS opening prefetch, and live master playlist caching.
- **Linux headless startup bug**: Enabled `wayland` and `x11` features on `gpui-platform` so Linux builds open visible windows instead of starting in headless mode.
- **Linux CI**: Upgraded Linux GitHub Actions runner to `ubuntu-24.04` with `libasound2-dev`, `libsqlite3-dev`, and apt `meson`.

### Security
- **Sign-out data wipe**: Signing out of a Google account now completely wipes all stored account tokens, synced subscriptions, watch history, and related caches.
