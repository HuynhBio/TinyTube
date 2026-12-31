# Third-Party Licenses & Notices

TinyTube is licensed under the **GNU General Public License v3.0 or later ([GPL-3.0-or-later](../../LICENSE))**.

## Upstream MIT Copyright Notice

Portions of TinyTube are derived from upstream source code originally licensed under the MIT License (full copy also kept at [UPSTREAM-MIT-LICENSE.txt](UPSTREAM-MIT-LICENSE.txt)):

```text
MIT License

Copyright (c) 2026 Avaneesh Inamdar

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

## Bundled & Third-Party Components

When built with default features (`voice-search`), the compiled binary statically links `tinyasr` (**GPL-3.0-or-later**), and Windows / AppImage releases also bundle `libmpv` (**GPLv3**). Building with `--no-default-features` omits `tinyasr` and `cpal`.

| Component | License | Upstream / Notice |
| --- | --- | --- |
| **tinyasr** & **tinylid** (`*.tzf`, `tinylid.bin`) | GPL-3.0-or-later | [dkaraush/tinyasr](https://github.com/dkaraush/tinyasr) · [tinyasr-LICENSE.txt](tinyasr-LICENSE.txt) |
| **Silero VAD** (`silero_vad.onnx`) | MIT | [snakers4/silero-vad](https://github.com/snakers4/silero-vad) |
| **libmpv** (`libmpv-2.dll`, FFmpeg) | GPLv2+ / LGPLv2.1+ (Windows/AppImage bundle: GPLv3) | [mpv-player/mpv](https://github.com/mpv-player/mpv) · [libmpv-LICENSE.txt](libmpv-LICENSE.txt) |
| **Vulkan Loader** (`vulkan-1.dll`) | Apache-2.0 | [KhronosGroup/Vulkan-Loader](https://github.com/KhronosGroup/Vulkan-Loader) · [vulkan-LICENSE.txt](vulkan-LICENSE.txt) |
| **GPUI** (`gpui-pre*` vendored) | Apache-2.0 | [zed-industries/zed](https://github.com/zed-industries/zed) |
| **cpal** | Apache-2.0 | [rustaudio/cpal](https://github.com/rustaudio/cpal) |
| **mimalloc** | MIT | [microsoft/mimalloc](https://github.com/microsoft/mimalloc) / [mimalloc_rust](https://github.com/purpleprotocol/mimalloc_rust) |
| **flate2** | MIT OR Apache-2.0 | [rust-lang/flate2-rs](https://github.com/rust-lang/flate2-rs) |
| **rquickjs / QuickJS** | MIT | [DelSkayn/rquickjs](https://github.com/DelSkayn/rquickjs) |
| **SmartTube / ExoPlayer subtitle parsers** | MIT / Apache-2.0 | `third_party/smarttube-subtitles/` |
| **xim-ctext** (vendored) | MIT | `vendor/xim-ctext/LICENSE` |
