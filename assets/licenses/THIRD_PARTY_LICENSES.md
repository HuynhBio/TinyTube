# Third-Party Licenses & Notices

TinyTube's own source code is licensed under the [MIT License](../../LICENSE).

When built with default features (`voice-search`), the compiled binary statically links `tinyasr` (**GPL-3.0-or-later**), and Windows releases also bundle `libmpv-2.dll` (**GPLv3**). Accordingly, distributed default binaries are subject to the **GNU General Public License v3.0 or later (GPL-3.0-or-later)**. Building with `--no-default-features` omits `tinyasr` and `cpal`.

| Component | License | Upstream / Notice |
| --- | --- | --- |
| **tinyasr** & **tinylid** (`*.tzf`, `tinylid.bin`) | GPL-3.0-or-later | [dkaraush/tinyasr](https://github.com/dkaraush/tinyasr) · [tinyasr-LICENSE.txt](tinyasr-LICENSE.txt) |
| **Silero VAD** (`silero_vad.onnx`) | MIT | [snakers4/silero-vad](https://github.com/snakers4/silero-vad) |
| **libmpv** (`libmpv-2.dll`, FFmpeg) | GPLv2+ / LGPLv2.1+ (Windows bundle: GPLv3) | [mpv-player/mpv](https://github.com/mpv-player/mpv) · [libmpv-LICENSE.txt](libmpv-LICENSE.txt) |
| **Vulkan Loader** (`vulkan-1.dll`) | Apache-2.0 | [KhronosGroup/Vulkan-Loader](https://github.com/KhronosGroup/Vulkan-Loader) · [vulkan-LICENSE.txt](vulkan-LICENSE.txt) |
| **GPUI** (`gpui-pre*` vendored) | Apache-2.0 | [zed-industries/zed](https://github.com/zed-industries/zed) |
| **cpal** | Apache-2.0 | [rustaudio/cpal](https://github.com/rustaudio/cpal) |
| **mimalloc** | MIT | [microsoft/mimalloc](https://github.com/microsoft/mimalloc) / [mimalloc_rust](https://github.com/purpleprotocol/mimalloc_rust) |
| **flate2** | MIT OR Apache-2.0 | [rust-lang/flate2-rs](https://github.com/rust-lang/flate2-rs) |
| **rquickjs / QuickJS** | MIT | [DelSkayn/rquickjs](https://github.com/DelSkayn/rquickjs) |
| **SmartTube / ExoPlayer subtitle parsers** | MIT / Apache-2.0 | `third_party/smarttube-subtitles/` |
| **xim-ctext** (vendored) | MIT | `vendor/xim-ctext/LICENSE` |

