//! Thumbnail/avatar memory: a bounded image cache.
//!
//! gpui keeps every image it has ever decoded unless an image cache is given, so
//! browsing for a while grows memory without limit. This cache keeps recently
//! shown images and frees the rest whenever the user moves to another page, and
//! while one long page is scrolled, the images that went off screen.
use gpui_kit::*;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet, VecDeque};
use std::rc::Rc;
use futures::channel::oneshot;
use std::sync::{Arc, OnceLock};

/// Default card/thumbnail decode cap (480x270 = 129,600 px, ~506 KB BGRA).
const CARD_MAX_PIXELS: u64 = 480 * 270;
/// Higher decode cap for wide channel banners (1280x360 = 460,800 px).
const BANNER_MAX_PIXELS: u64 = 1280 * 360;

fn is_banner_image(w: u32, h: u32, url: &str) -> bool {
    if h == 0 {
        return false;
    }
    let wide_aspect = (w as u64).saturating_mul(2) >= (h as u64).saturating_mul(5);
    let yt_banner_crop = url.contains("fcrop64")
        && (url.contains("yt3.googleusercontent.com") || url.contains("yt3.ggpht.com"))
        && w > h;
    wide_aspect || yt_banner_crop
}

fn target_dimensions(w: u32, h: u32, url: &str) -> (u32, u32) {
    let max_pixels = if is_banner_image(w, h, url) {
        BANNER_MAX_PIXELS
    } else {
        CARD_MAX_PIXELS
    };
    let pixels = (w as u64).saturating_mul(h as u64);
    if pixels <= max_pixels {
        return (w, h);
    }
    let k = (max_pixels as f64 / pixels as f64).sqrt() as f32;
    (
        ((w as f32 * k).round() as u32).max(1),
        ((h as f32 * k).round() as u32).max(1),
    )
}

type LoadResult = Result<Arc<RenderImage>, ImageCacheError>;

enum Own {
    Loading(HashSet<EntityId>),
    Done(LoadResult),
}

enum Slot {
    /// app assets (logo SVGs and such): gpui's own loader
    Gpui(ImageCacheItem),
    /// web images: fetched and downscaled here
    Web { state: Rc<RefCell<Own>>, _task: Task<()> },
    #[cfg(test)]
    Done(LoadResult),
}

impl Slot {
    fn get(&self) -> Option<LoadResult> {
        match self {
            Slot::Gpui(i) => i.get(),
            Slot::Web { state, .. } => match &*state.borrow() {
                Own::Done(r) => Some(r.clone()),
                Own::Loading(_) => None,
            },
            #[cfg(test)]
            Slot::Done(r) => Some(r.clone()),
        }
    }

    fn use_image(&self, window: &Window) -> Option<LoadResult> {
        match self {
            Slot::Gpui(i) => i.use_image(window),
            Slot::Web { state, .. } => match &mut *state.borrow_mut() {
                Own::Done(r) => Some(r.clone()),
                Own::Loading(views) => {
                    views.insert(window.current_view());
                    None
                }
            },
            #[cfg(test)]
            Slot::Done(r) => Some(r.clone()),
        }
    }

    fn new(resource: &Resource, cx: &mut App) -> Self {
        let url = match resource {
            Resource::Uri(u) if u.starts_with("http") => u.to_string(),
            _ => return Slot::Gpui(ImageCacheItem::new(resource, cx)),
        };
        let incog = crate::incognito::active();
        let state = Rc::new(RefCell::new(Own::Loading(HashSet::default())));
        let weak = Rc::downgrade(&state);
        let task = cx.spawn(async move |cx| {
            let result = fetch_in_background(url, incog).await.map_err(|e| ImageCacheError::Other(Arc::new(e)));
            let Some(state) = weak.upgrade() else { return };
            let prev = std::mem::replace(&mut *state.borrow_mut(), Own::Done(result));
            if let Own::Loading(views) = prev {
                cx.update(|cx| {
                    for v in views {
                        cx.notify(v);
                    }
                });
            }
        });
        Slot::Web { state, _task: task }
    }
}

type ImageRequest = (String, bool, oneshot::Sender<anyhow::Result<Arc<RenderImage>>>);

struct ImagePool {
    state: parking_lot::Mutex<ImagePoolState>,
    cv: parking_lot::Condvar,
}

struct ImagePoolState {
    queue: VecDeque<ImageRequest>,
    workers: usize,
    idle: usize,
}

fn image_pool() -> &'static ImagePool {
    static POOL: OnceLock<ImagePool> = OnceLock::new();
    POOL.get_or_init(|| ImagePool {
        state: parking_lot::Mutex::new(ImagePoolState {
            queue: VecDeque::new(),
            workers: 0,
            idle: 0,
        }),
        cv: parking_lot::Condvar::new(),
    })
}

/// Keep blocking HTTP + image decode off GPUI's workers, bounded to 6 workers
/// with 512 KB stacks that wind down after 15 s idle instead of staying parked forever.
async fn fetch_in_background(url: String, incog: bool) -> anyhow::Result<Arc<RenderImage>> {
    const MAX_WORKERS: usize = 6;
    const WORKER_STACK_SIZE: usize = 512 * 1024;
    const IDLE_TTL: std::time::Duration = std::time::Duration::from_secs(15);

    let (send, receive) = oneshot::channel();
    let pool = image_pool();
    let need_spawn = {
        let mut st = pool.state.lock();
        st.queue.push_back((url, incog, send));
        let spawn = st.idle == 0 && st.workers < MAX_WORKERS;
        if spawn {
            st.workers += 1;
        }
        pool.cv.notify_one();
        spawn
    };
    if need_spawn {
        let spawned = std::thread::Builder::new()
            .name("image-worker".into())
            .stack_size(WORKER_STACK_SIZE)
            .spawn(|| {
            let pool = image_pool();
            loop {
                let job = {
                    let mut st = pool.state.lock();
                    loop {
                        if let Some(j) = st.queue.pop_front() {
                            break Some(j);
                        }
                        st.idle += 1;
                        let timed_out = pool.cv.wait_for(&mut st, IDLE_TTL).timed_out();
                        st.idle -= 1;
                        if let Some(j) = st.queue.pop_front() {
                            break Some(j);
                        }
                        if timed_out {
                            st.workers = st.workers.saturating_sub(1);
                            break None;
                        }
                    }
                };
                let Some((url, incog, result)) = job else { break };
                if !result.is_canceled() {
                    let res = crate::incognito::with_scope(incog, || fetch_decode(&url));
                    let _ = result.send(res);
                }
            }
        });
        if spawned.is_err() {
            let mut st = pool.state.lock();
            st.workers = st.workers.saturating_sub(1);
        }
    }
    receive.await?
}

/// Maximum size of an already-sized static image cached verbatim without re-encoding.
const RAW_PASSTHROUGH_MAX_BYTES: usize = 48 * 1024;
/// JPEG quality used when persisting downscaled opaque thumbnails to disk.
const DISK_JPEG_QUALITY: u8 = 82;

/// Reads from the 64 MiB LRU disk cache first; on miss downloads over HTTP,
/// decodes (BGRA, like gpui), shrinks oversized images, and persists static
/// thumbnails to disk when not in Incognito mode.
fn fetch_decode(url: &str) -> anyhow::Result<Arc<RenderImage>> {
    if let Some(cached) = crate::ui::thumb_disk_cache::get(url) {
        if let Ok(img) = decode_image_bytes(&cached, url) {
            return Ok(img);
        }
        // Corrupt entry on disk: remove it and re-fetch cleanly from network.
        crate::ui::thumb_disk_cache::remove(url);
    }
    let bytes = crate::api::http::get_image_bytes(url)?;
    decode_image_bytes_inner(&bytes, url, !crate::incognito::active())
}

/// Decodes raw image bytes (still or animated) into BGRA `RenderImage` frames.
/// Still web images are marked releasable so their CPU pixel buffer is freed once
/// uploaded into the window's GPU sprite atlas.
fn decode_image_bytes(bytes: &[u8], url: &str) -> anyhow::Result<Arc<RenderImage>> {
    decode_image_bytes_inner(bytes, url, false)
}

fn decode_image_bytes_inner(
    bytes: &[u8],
    url: &str,
    persist_to_disk: bool,
) -> anyhow::Result<Arc<RenderImage>> {
    if let Some(frames) = animated(bytes) {
        return Ok(Arc::new(RenderImage::new(frames)));
    }
    let img = image::load_from_memory(bytes)?;
    let (w, h) = (img.width(), img.height());
    let src_has_alpha = img.color().has_alpha();
    let (nw, nh) = target_dimensions(w, h, url);
    let within_target = (nw, nh) == (w, h);
    let mut rgba = if !within_target {
        image::imageops::resize(&img.into_rgba8(), nw, nh, image::imageops::FilterType::Triangle)
    } else {
        img.into_rgba8()
    };
    if persist_to_disk
        && !crate::incognito::active()
        && let Some(encoded) = encode_for_disk_cache(bytes, within_target, src_has_alpha, &rgba)
    {
        crate::ui::thumb_disk_cache::put(url, &encoded);
    }
    for px in rgba.as_chunks_mut::<4>().0 {
        px.swap(0, 2);
    }
    Ok(Arc::new(RenderImage::new_releasable(image::Frame::new(rgba))))
}

/// Encodes a static thumbnail for the disk cache: passes small, already-sized
/// JPEG/WebP/PNG bytes straight through; otherwise encodes transparent images
/// as PNG and opaque images as compact JPEG (quality 82).
fn encode_for_disk_cache(
    original_bytes: &[u8],
    within_target: bool,
    src_has_alpha: bool,
    rgba: &image::RgbaImage,
) -> Option<Vec<u8>> {
    use image::ImageEncoder;
    if within_target
        && original_bytes.len() <= RAW_PASSTHROUGH_MAX_BYTES
        && matches!(
            image::guess_format(original_bytes).ok(),
            Some(image::ImageFormat::Jpeg | image::ImageFormat::WebP | image::ImageFormat::Png)
        )
    {
        return Some(original_bytes.to_vec());
    }
    let has_transparency = src_has_alpha && rgba.as_chunks::<4>().0.iter().any(|px| px[3] < 255);
    if has_transparency {
        let mut buf = Vec::new();
        image::codecs::png::PngEncoder::new(&mut buf)
            .write_image(
                rgba.as_raw(),
                rgba.width(),
                rgba.height(),
                image::ExtendedColorType::Rgba8,
            )
            .ok()?;
        Some(buf)
    } else {
        let pixel_count = (rgba.width() as usize).saturating_mul(rgba.height() as usize);
        let mut rgb = Vec::with_capacity(pixel_count.saturating_mul(3));
        for px in rgba.as_chunks::<4>().0 {
            rgb.extend_from_slice(&px[..3]);
        }
        let mut buf = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut buf, DISK_JPEG_QUALITY)
            .encode(&rgb, rgba.width(), rgba.height(), image::ExtendedColorType::Rgb8)
            .ok()?;
        Some(buf)
    }
}

/// Animated images are kept this small (they're drawn at most 240px wide), cut
/// off after this many frames, and shrunk further to fit a memory budget, so one
/// GIF can't take much memory.
const ANIM_MAX: u32 = 240;
const ANIM_FRAMES: usize = 150;
const ANIM_BUDGET: f32 = 6.0 * 1024.0 * 1024.0;

/// Every frame of an animated GIF or WebP (BGRA, scaled down), or None for a still image.
fn animated(bytes: &[u8]) -> Option<smallvec::SmallVec<[image::Frame; 1]>> {
    use image::AnimationDecoder;
    use std::io::Cursor;
    let frames: Vec<image::Frame> = match image::guess_format(bytes).ok()? {
        image::ImageFormat::Gif => image::codecs::gif::GifDecoder::new(Cursor::new(bytes)).ok()?.into_frames().take(ANIM_FRAMES).collect::<Result<_, _>>().ok()?,
        image::ImageFormat::WebP => {
            let d = image::codecs::webp::WebPDecoder::new(Cursor::new(bytes)).ok()?;
            if !d.has_animation() {
                return None;
            }
            d.into_frames().take(ANIM_FRAMES).collect::<Result<_, _>>().ok()?
        }
        _ => return None,
    };
    if frames.len() < 2 {
        return None;
    }
    // long animations keep every other frame, each shown twice as long
    let step = if frames.len() > 40 { 2 } else { 1 };
    let count = frames.len().div_ceil(step);
    let (fw, fh) = frames[0].buffer().dimensions();
    let fit = (ANIM_BUDGET / (count as f32 * 4.0 * fw.max(1) as f32 * fh.max(1) as f32)).sqrt();
    let k = (ANIM_MAX as f32 / fw.max(1) as f32).min(ANIM_MAX as f32 / fh.max(1) as f32).min(fit).min(1.0);
    Some(
        frames
            .into_iter()
            .step_by(step)
            .map(|f| {
                // a frame time of 0-10 ms means "default" in GIFs; browsers show those for 100 ms
                let (n, d) = f.delay().numer_denom_ms();
                let (n, d) = if d == 0 || n as f32 / (d as f32) <= 10.0 { (100, 1) } else { (n, d) };
                let delay = image::Delay::from_numer_denom_ms(n.saturating_mul(step as u32), d);
                let buf = f.into_buffer();
                let (w, h) = buf.dimensions();
                let mut buf = if k < 1.0 {
                    image::imageops::resize(&buf, ((w as f32 * k) as u32).max(1), ((h as f32 * k) as u32).max(1), image::imageops::FilterType::Triangle)
                } else {
                    buf
                };
                for px in buf.as_chunks_mut::<4>().0 {
                    px.swap(0, 2);
                }
                image::Frame::from_parts(buf, 0, 0, delay)
            })
            .collect(),
    )
}

/// Decoded images above this are freed, least recently shown first.
const BUDGET_BYTES: usize = 14 * 1024 * 1024;

/// On the current page, an image last drawn this long before the newest draw has
/// scrolled off screen (everything on screen is drawn in the same frame).
const OFF_SCREEN_AFTER: std::time::Duration = std::time::Duration::from_secs(1);

struct Entry {
    item: Slot,
    /// navigation generation in which it was last drawn
    used_gen: u64,
    /// render counter when it was last drawn (orders entries of the same generation)
    used_tick: u64,
    /// when it was last drawn
    used_at: std::time::Instant,
    bytes: usize,
}

pub struct LruImageCache {
    items: HashMap<Resource, Entry>,
    gen_: u64,
    tick: u64,
    /// sum of `bytes` over `items`
    total: usize,
    /// last seen `Window::atlas_generation()` so device resets evict released entries
    atlas_gen: u64,
    /// a trim of the current page is scheduled
    trim_pending: bool,
    /// handle to this cache entity so scheduled trims always target the owning window's cache
    self_weak: Option<WeakEntity<Self>>,
}

#[derive(Default)]
pub struct Images(Vec<WeakEntity<LruImageCache>>);
impl Global for Images {}

pub fn init(cx: &mut App) -> Entity<LruImageCache> {
    let e = cx.new(|cx| LruImageCache {
        items: HashMap::new(),
        gen_: 0,
        tick: 0,
        total: 0,
        atlas_gen: 0,
        trim_pending: false,
        self_weak: Some(cx.entity().downgrade()),
    });
    {
        let images = cx.default_global::<Images>();
        images.0.retain(|w| w.upgrade().is_some());
        images.0.push(e.downgrade());
    }
    // TINYTUBE_IMAGE_STATS=<file>: write what the cache holds every few seconds (diagnostics)
    if let Some(path) = std::env::var_os("TINYTUBE_IMAGE_STATS").or_else(|| std::env::var_os("STREAMTUBE_IMAGE_STATS")) {
        let e2 = e.clone();
        cx.spawn(async move |cx| loop {
            cx.background_executor().timer(std::time::Duration::from_secs(4)).await;
            let line = cx.update(|cx| {
                let c = e2.read(cx);
                let mut sizes: Vec<(usize, String)> = c
                    .items
                    .values()
                    .filter_map(|e| e.item.get().and_then(|r| r.ok()).map(|i| (size_of(&i), format!("{:?}", i.size(0)))))
                    .collect();
                sizes.sort_by_key(|a| std::cmp::Reverse(a.0));
                let total: usize = sizes.iter().map(|s| s.0).sum();
                format!("images={} decoded={}MB largest={:?}
", sizes.len(), total / 1048576, sizes.iter().take(5).map(|s| &s.1).collect::<Vec<_>>())
            });
            use std::io::Write;
            if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&path) {
                let _ = f.write_all(line.as_bytes());
            }
        })
        .detach();
    }
    e
}

fn size_of(img: &Arc<RenderImage>) -> usize {
    let s = img.size(0);
    (s.width.0.max(0) as usize)
        .saturating_mul(s.height.0.max(0) as usize)
        .saturating_mul(4)
        .saturating_mul(img.frame_count().max(1))
}

impl ImageCache for LruImageCache {
    fn load(&mut self, resource: &Resource, window: &mut Window, cx: &mut App) -> Option<Result<Arc<RenderImage>, ImageCacheError>> {
        for img in self.evict_released_on_atlas_reset(window.atlas_generation()) {
            cx.drop_image(img, None);
        }
        self.tick += 1;
        let (g, t, now) = (self.gen_, self.tick, std::time::Instant::now());
        let e = self.items.entry(resource.clone()).or_insert_with(|| Entry { item: Slot::new(resource, cx), used_gen: g, used_tick: t, used_at: now, bytes: 0 });
        e.used_gen = g;
        e.used_tick = t;
        e.used_at = now;
        let r = e.item.use_image(window);
        if e.bytes == 0
            && let Some(Ok(img)) = &r {
                e.bytes = size_of(img);
                self.total += e.bytes;
            }
        // Scrolling a long page draws new images without navigating, so nothing
        // else would bring the cache back within budget: free what went off screen
        // shortly after (once the scroll has settled into a frame).
        if self.total > BUDGET_BYTES && !self.trim_pending
            && let Some(weak) = self.self_weak.clone() {
                self.trim_pending = true;
                cx.spawn(async move |cx| {
                    cx.background_executor().timer(std::time::Duration::from_millis(500)).await;
                    cx.update(|cx| {
                        let Some(images) = weak.upgrade() else { return };
                        let freed = images.update(cx, |c, cx| {
                            c.trim_pending = false;
                            c.trim_off_screen(cx)
                        });
                        // a view that wasn't redrawn may still show a freed picture
                        if freed {
                            crate::ui::app::refresh_all_pages(cx);
                        }
                    });
                })
                .detach();
            }
        r
    }
}

impl LruImageCache {
    /// When the window's GPU atlas generation advances (e.g. D3D11 device reset),
    /// evicts entries whose CPU pixels were already released so they reload cleanly.
    fn evict_released_on_atlas_reset(&mut self, atlas_gen: u64) -> Vec<Arc<RenderImage>> {
        if atlas_gen == self.atlas_gen {
            return Vec::new();
        }
        self.atlas_gen = atlas_gen;
        let stale: Vec<Resource> = self
            .items
            .iter()
            .filter(|(_, e)| {
                e.item
                    .get()
                    .and_then(|r| r.ok())
                    .is_some_and(|img| img.pixels_released())
            })
            .map(|(k, _)| k.clone())
            .collect();
        let mut evicted = Vec::with_capacity(stale.len());
        for k in stale {
            if let Some(e) = self.items.remove(&k) {
                self.total = self.total.saturating_sub(e.bytes);
                if let Some(Ok(img)) = e.item.get() {
                    evicted.push(img);
                }
            }
        }
        evicted
    }

    /// Frees images not drawn on the current page until the cache is within budget.
    fn trim(&mut self, cx: &mut App) -> bool {
        let gen_ = self.gen_;
        self.trim_where(|e| e.used_gen < gen_, cx)
    }

    /// Like `trim`, and also frees images of the current page that were scrolled
    /// off screen (not drawn in the newest frame).
    fn trim_off_screen(&mut self, cx: &mut App) -> bool {
        let Some(newest) = self.items.values().map(|e| e.used_at).max() else { return false };
        let gen_ = self.gen_;
        self.trim_where(|e| e.used_gen < gen_ || e.used_at + OFF_SCREEN_AFTER < newest, cx)
    }

    /// Removes the images `may_free` allows, least recently shown first, until the
    /// cache is a quarter under budget. Nothing happens while it is within budget.
    fn take_evicted_where(&mut self, may_free: impl Fn(&Entry) -> bool) -> Vec<Arc<RenderImage>> {
        if self.total <= BUDGET_BYTES {
            return Vec::new();
        }
        let mut old: Vec<(u64, u64, Resource)> = self
            .items
            .iter()
            .filter(|(_, e)| may_free(e))
            .map(|(k, e)| (e.used_gen, e.used_tick, k.clone()))
            .collect();
        old.sort_unstable_by_key(|(g, t, _)| (*g, *t));
        let mut evicted = Vec::new();
        for (_, _, k) in old {
            if self.total <= BUDGET_BYTES * 3 / 4 {
                break;
            }
            if let Some(e) = self.items.remove(&k) {
                self.total = self.total.saturating_sub(e.bytes);
                if let Some(Ok(img)) = e.item.get() {
                    evicted.push(img);
                }
            }
        }
        evicted
    }

    /// Frees the images `may_free` allows, least recently shown first, until the
    /// cache is a quarter under budget. Nothing happens while it is within budget.
    fn trim_where(&mut self, may_free: impl Fn(&Entry) -> bool, cx: &mut App) -> bool {
        let evicted = self.take_evicted_where(may_free);
        let freed = !evicted.is_empty();
        for img in evicted {
            cx.drop_image(img, None);
        }
        freed
    }
}

/// Called when the user navigates: images drawn from now on belong to the new page.
/// A moment later (once the new page has drawn), images over budget are freed and
/// the pages kept for Back/Forward are told to redraw, so they reload what they need.
pub fn on_navigate(cx: &mut App) {
    if !cx.has_global::<Images>() {
        return;
    }
    let caches: Vec<Entity<LruImageCache>> = {
        let images = cx.global_mut::<Images>();
        images.0.retain(|w| w.upgrade().is_some());
        images.0.iter().filter_map(WeakEntity::upgrade).collect()
    };
    if caches.is_empty() {
        return;
    }
    for cache in &caches {
        cache.update(cx, |c, _| c.gen_ += 1);
    }
    let weaks: Vec<WeakEntity<LruImageCache>> = caches.iter().map(|c| c.downgrade()).collect();
    cx.spawn(async move |cx| {
        cx.background_executor().timer(std::time::Duration::from_millis(1500)).await;
        cx.update(|cx| {
            let mut freed = false;
            for weak in weaks {
                if let Some(images) = weak.upgrade() {
                    freed |= images.update(cx, |c, cx| c.trim(cx));
                }
            }
            if freed {
                crate::ui::app::refresh_all_pages(cx);
            }
        });
    })
    .detach();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn corrupt_and_truncated_images_return_err() {
        let cases: &[&[u8]] = &[
            b"",
            b"not an image at all",
            // Truncated PNG signature + partial IHDR
            b"\x89PNG\r\n\x1a\n\x00\x00\x00\x0dIHDR\x00\x00",
            // Truncated JPEG SOI + APP0
            b"\xff\xd8\xff\xe0\x00\x10JFIF",
            // Truncated GIF89a header
            b"GIF89a\x01\x00\x01\x00",
            // Truncated WebP RIFF header
            b"RIFF\x10\x00\x00\x00WEBP",
            // Malformed GIF header with large dimensions and truncated stream
            b"GIF89a\xff\xff\xff\xff\x80\x00\x00\x21\xf9\x04\x00\xff\xff\x00\x00\x2c",
        ];
        for (idx, bytes) in cases.iter().enumerate() {
            assert!(decode_image_bytes(bytes, "").is_err(), "case {idx} must return Err");
        }
    }

    #[::core::prelude::v1::test]
    fn animated_returns_none_for_corrupt_and_empty_inputs() {
        let cases: &[&[u8]] = &[
            b"",
            b"garbage",
            b"GIF89a\x01\x00\x01\x00\xf0\x00\x00",
            b"RIFF\x20\x00\x00\x00WEBPVP8X\x0a\x00\x00\x00\x02",
        ];
        for (idx, bytes) in cases.iter().enumerate() {
            assert!(animated(bytes).is_none(), "case {idx} must return None");
        }
    }

    #[::core::prelude::v1::test]
    fn target_dimensions_uses_card_and_banner_caps() {
        assert_eq!(CARD_MAX_PIXELS, 480 * 270);
        assert_eq!(BANNER_MAX_PIXELS, 1280 * 360);

        // 16:9 card thumbnail scales cleanly to 480x270.
        assert_eq!(
            target_dimensions(1280, 720, "https://i.ytimg.com/vi/abc/maxresdefault.jpg"),
            (480, 270)
        );
        // Already within card budget: untouched.
        assert_eq!(
            target_dimensions(320, 180, "https://i.ytimg.com/vi/abc/mqdefault.jpg"),
            (320, 180)
        );
        // Wide channel banner keeps BANNER_MAX_PIXELS (1280x360 untouched, 2120x351 stays crisp).
        assert_eq!(
            target_dimensions(1280, 360, "https://yt3.googleusercontent.com/banner=w1280-fcrop64=1,0000-rj"),
            (1280, 360)
        );
        let (bw, bh) = target_dimensions(2120, 351, "https://yt3.googleusercontent.com/banner=w2120-fcrop64=1,0000-rj");
        assert!(bw > 1500 && bh > 240, "expected crisp banner, got {bw}x{bh}");
        // Non-yt3 wide image (w >= 2.5 * h) also gets the banner budget.
        let (ww, wh) = target_dimensions(2500, 500, "https://example.com/wide.png");
        assert!((ww as u64) * (wh as u64) > CARD_MAX_PIXELS);
        // yt3 banner crop URL with moderate wide aspect still gets banner cap.
        let (yw, yh) = target_dimensions(1280, 640, "https://yt3.googleusercontent.com/x=w1280-fcrop64=1,0000-rj");
        assert!((yw as u64) * (yh as u64) > CARD_MAX_PIXELS);
    }

    #[::core::prelude::v1::test]
    fn decode_still_image_produces_releasable_render_image() {
        let mut png = Vec::new();
        image::RgbaImage::from_pixel(2, 2, image::Rgba([10, 20, 30, 255]))
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        let img = decode_image_bytes(&png, "https://i.ytimg.com/vi/abc/hqdefault.jpg").unwrap();
        assert_eq!(img.frame_count(), 1);
        assert_eq!(img.size(0), size(2.into(), 2.into()));
        assert!(!img.pixels_released());
    }

    #[::core::prelude::v1::test]
    fn lru_image_cache_enforces_14_mib_budget() {
        assert_eq!(BUDGET_BYTES, 14 * 1024 * 1024);
        let mut cache = LruImageCache {
            items: HashMap::new(),
            gen_: 1,
            tick: 0,
            total: 0,
            atlas_gen: 0,
            trim_pending: false,
            self_weak: None,
        };
        let entry_bytes = 4 * 1024 * 1024;
        let now = std::time::Instant::now();
        // 4 entries x 4 MiB = 16 MiB > 14 MiB budget.
        for i in 0..4u64 {
            let key = Resource::Uri(format!("https://i.ytimg.com/vi/{i}/hqdefault.jpg").into());
            let frame = image::Frame::new(image::RgbaImage::new(1, 1));
            let img = Arc::new(RenderImage::new_releasable(frame));
            cache.items.insert(
                key,
                Entry {
                    item: Slot::Done(Ok(img)),
                    used_gen: 0,
                    used_tick: i,
                    used_at: now,
                    bytes: entry_bytes,
                },
            );
            cache.total += entry_bytes;
        }
        assert_eq!(cache.total, 16 * 1024 * 1024);
        let cur_gen = cache.gen_;
        let evicted = cache.take_evicted_where(|e| e.used_gen < cur_gen);
        assert_eq!(evicted.len(), 2, "must evict oldest entries until <= 75% of 14 MiB (10.5 MiB)");
        assert!(cache.total <= BUDGET_BYTES * 3 / 4);
        assert!(cache.items.contains_key(&Resource::Uri("https://i.ytimg.com/vi/2/hqdefault.jpg".into())));
        assert!(cache.items.contains_key(&Resource::Uri("https://i.ytimg.com/vi/3/hqdefault.jpg".into())));
        assert!(!cache.items.contains_key(&Resource::Uri("https://i.ytimg.com/vi/0/hqdefault.jpg".into())));
        assert!(!cache.items.contains_key(&Resource::Uri("https://i.ytimg.com/vi/1/hqdefault.jpg".into())));
    }

    #[::core::prelude::v1::test]
    fn atlas_reset_evicts_only_released_entries() {
        let mut cache = LruImageCache {
            items: HashMap::new(),
            gen_: 0,
            tick: 0,
            total: 0,
            atlas_gen: 0,
            trim_pending: false,
            self_weak: None,
        };
        let now = std::time::Instant::now();
        let released_key = Resource::Uri("https://i.ytimg.com/vi/released/hqdefault.jpg".into());
        let intact_key = Resource::Uri("https://i.ytimg.com/vi/intact/hqdefault.jpg".into());
        let released_img = Arc::new(RenderImage::new_releasable(image::Frame::new(image::RgbaImage::new(2, 2))));
        released_img.release_cpu_pixels();
        let intact_img = Arc::new(RenderImage::new_releasable(image::Frame::new(image::RgbaImage::new(2, 2))));

        cache.items.insert(
            released_key.clone(),
            Entry { item: Slot::Done(Ok(released_img)), used_gen: 0, used_tick: 1, used_at: now, bytes: 1024 },
        );
        cache.items.insert(
            intact_key.clone(),
            Entry { item: Slot::Done(Ok(intact_img)), used_gen: 0, used_tick: 2, used_at: now, bytes: 2048 },
        );
        cache.total = 3072;

        // Same generation: nothing evicted.
        assert!(cache.evict_released_on_atlas_reset(0).is_empty());
        assert_eq!(cache.items.len(), 2);

        // Generation bumped (device reset): only released entry evicted.
        let evicted = cache.evict_released_on_atlas_reset(1);
        assert_eq!(evicted.len(), 1);
        assert_eq!(cache.atlas_gen, 1);
        assert_eq!(cache.total, 2048);
        assert!(!cache.items.contains_key(&released_key));
        assert!(cache.items.contains_key(&intact_key));
    }

    #[::core::prelude::v1::test]
    fn encode_for_disk_cache_preserves_alpha_and_compacts_opaque() {
        let opaque = image::RgbaImage::from_pixel(16, 16, image::Rgba([20, 40, 60, 255]));
        let jpeg = encode_for_disk_cache(b"oversized", false, true, &opaque).unwrap();
        assert_eq!(image::guess_format(&jpeg).unwrap(), image::ImageFormat::Jpeg);

        let transparent = image::RgbaImage::from_pixel(16, 16, image::Rgba([20, 40, 60, 128]));
        let png = encode_for_disk_cache(b"oversized", false, true, &transparent).unwrap();
        assert_eq!(image::guess_format(&png).unwrap(), image::ImageFormat::Png);

        // Already-sized small PNG passes through unchanged without re-encoding.
        let small_bytes = png.clone();
        let passthrough = encode_for_disk_cache(&small_bytes, true, true, &transparent).unwrap();
        assert_eq!(passthrough, small_bytes);
    }
}
