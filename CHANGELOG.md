# Changelog

## [0.1.0] - 2026-12-31

### Added
- Initial release of **TinyTube** — fast, lightweight (< 20 MB runtime package) native YouTube desktop client built with Rust, GPUI, and minimal standalone `libmpv`.
- Zero-copy DXGI/D3D11 shared texture video rendering on Windows with automatic software fallback (`"sw"`).
- Isolated `VideoSurface` and `AmbientGlow` rendering (0 Hz idle UI thread while watching video with controls hidden).
- Instant startup with Frame-1 home snapshot and 64 MiB LRU on-disk thumbnail cache (disabled in Incognito mode).
- Fast video loading with pre-warmed engine/TLS, parallel opening prefetch, hedged multi-client fallback, and HTTP/1.1 Keep-Alive local proxy.
- Full feature set: ad-free playback up to 4K, SponsorBlock, DeArrow, Return YouTube Dislike, PiP & Miniplayer, multi-window tabs, 5 UI styles & custom themes, on-device Voice Search (TinyASR), bilingual subtitle translation, Shazam v2 music recognition, offline library, and 16 languages.
