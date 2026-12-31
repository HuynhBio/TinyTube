# Patches to `gpui-pre`

Copy of [gpui-pre 0.3.12](https://crates.io/crates/gpui-pre) (Zed's `gpui`
crate, Apache-2.0) with one fix in `src/gestures.rs`.

`TouchGestureRecognizer` picked a pan's axis from the first `touch_slop` (8px)
of movement and kept it for the whole pan. On a touchscreen the finger often
wobbles sideways as it lands, so a mostly vertical swipe could lock
horizontal and scroll nothing on a vertical page (seen on a laptop
touchscreen under Wayland).

A pan now switches axis when the finger's travel since the touch started is at
least 1.9 times (and at least 24px) further along the other axis, the same
ratio `OngoingScroll` uses to unlock trackpad scrolls. The content then catches
up with the finger's whole travel along the new axis. Test:
`pan_switches_axis_when_finger_turns`.

Right-to-left lines that wrap (`src/text_system/line_layout.rs`): the Windows and
WGPU text backends hand over right-to-left runs in visual order, so wrapping by glyph
position put the end of the text on the first line. When such a line is wider than its
wrap width, `layout_wrapped_line` now wraps it in logical order (UAX #14 break
opportunities, honouring `max_lines`), shapes every line on its own and joins them with
wrap boundaries. Test: `right_to_left_lines_wrap_in_logical_order`.

Line-break segmentation (`src/text_system/line_wrapper.rs`, `Cargo.toml`):
replaced `icu_segmenter::LineSegmenter::new_for_non_complex_scripts` (its sole
call site, pulling `icu_segmenter_data` ~9.3 MB `.rlib` plus `icu_*`/`zerovec`)
with `std::iter::once(0).chain(unicode_linebreak::linebreaks(text).map(|(ix, _)| ix))`
to preserve leading `0` and trailing `text.len()` UAX #14 offset semantics.

Vector-only SVG rendering (`src/svg_renderer.rs`, `Cargo.toml`): stripped
`resvg` features (`text`, `system-fonts`, `memmap-fonts`, `raster-images`) and
removed the otherwise-unused `regex` and `ttf-parser` dependencies, simplifying
`SvgRenderer::new` to `usvg::Options::default()`. No bundled icons contain
`<text>` or `<image>` elements. Fontdb-only unit tests were removed; the vector
rasterization tests remain.

Optional `backtrace` (`Cargo.toml`): gated `backtrace` behind the
`leak-detection` feature (`leak-detection = ["dep:backtrace"]`) since every
`backtrace::` reference in `src/` is behind `#[cfg(any(test, gpui_leak_detection))]`,
and added `backtrace` to `[dev-dependencies]` so `gpui-pre`'s own unit tests
continue to compile. (Note: setting `GPUI_LEAK_DETECTION=1` outside tests must
also enable `--features leak-detection`.)

Trimmed `image` and `taffy` features (`Cargo.toml`): dropped unused `image`
decoders (including `ico`; keeping `bmp`, `gif`, `jpeg`, `png`, `webp`) and
removed the unused `taffy` `float_layout` feature. `image::ImageFormat::Ico`
remains available as an enum variant in `src/platform.rs`.

Zero-copy external shared textures (`src/platform.rs`, `src/window.rs`,
`src/app.rs`): added default `PlatformAtlas::get_or_insert_external_texture`,
`AtlasState::get_or_insert_tile_with`, `Window::paint_external_texture` (sharing
`paint_image_tile` with `paint_image`), `Window::drop_external_texture`, and
`App::drop_external_texture` so Windows can paint DXGI shared `ID3D11Texture2D`
video frames directly through `DirectXAtlas` with zero CPU pixel copies.
Non-Windows backends return `Ok(None)`.

Releasable single-frame images (`src/assets.rs`, `src/window.rs`, `src/platform.rs`):
added `RenderImage::new_releasable(frame)` (sharing the monotonic `NEXT_IMAGE_ID`
counter with `RenderImage::new`) plus `is_releasable`, `clone_releasable_bytes`,
`release_cpu_pixels`, and `pixels_released`, along with `PlatformAtlas::generation`
and `Window::atlas_generation` (bumped by `DirectXAtlas::handle_device_lost`).
In `Window::paint_image`, releasable images clone their BGRA buffer into the
atlas upload callback and call `release_cpu_pixels()` only after
`AtlasState::get_or_insert_with` returns `Ok(Some(_))`, so a failed upload never
drops CPU pixels. Dimensions and `frame_count() == 1` remain intact after release;
an atlas miss after release returns `Ok(())` without panicking, and
`LruImageCache` evicts released entries on `atlas_generation` change so they reload.
