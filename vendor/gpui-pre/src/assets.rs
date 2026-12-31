use crate::{DevicePixels, Pixels, Result, SharedString, Size, size};
use smallvec::SmallVec;

use image::{Delay, Frame};
use std::{
    borrow::Cow,
    fmt,
    hash::Hash,
    sync::atomic::{AtomicUsize, Ordering::SeqCst},
};

/// A source of assets for this app to use.
pub trait AssetSource: 'static + Send + Sync {
    /// Load the given asset from the source path.
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>>;

    /// List the assets at the given path.
    fn list(&self, path: &str) -> Result<Vec<SharedString>>;
}

impl AssetSource for () {
    fn load(&self, _path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        Ok(None)
    }

    fn list(&self, _path: &str) -> Result<Vec<SharedString>> {
        Ok(vec![])
    }
}

/// A unique identifier for the image cache
#[derive(Copy, Clone, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct ImageId(pub usize);

#[derive(PartialEq, Eq, Hash, Clone)]
#[expect(missing_docs)]
pub struct RenderImageParams {
    pub image_id: ImageId,
    pub frame_index: usize,
}

static NEXT_IMAGE_ID: AtomicUsize = AtomicUsize::new(0);

fn next_image_id() -> ImageId {
    ImageId(NEXT_IMAGE_ID.fetch_add(1, SeqCst))
}

struct ReleasableImage {
    size: Size<DevicePixels>,
    delay: Delay,
    bytes: parking_lot::Mutex<Option<Vec<u8>>>,
}

/// A cached and processed image, in BGRA format
pub struct RenderImage {
    /// The ID associated with this image
    pub id: ImageId,
    /// The scale factor of this image on render.
    pub(crate) scale_factor: f32,
    data: SmallVec<[Frame; 1]>,
    /// Stream Tube patch: when `Some`, a single-frame image whose CPU pixel
    /// buffer is moved out and freed after its first GPU atlas upload while
    /// preserving dimensions and frame metadata for layout and cache budgeting.
    releasable: Option<ReleasableImage>,
}

impl PartialEq for RenderImage {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

impl Eq for RenderImage {}

impl RenderImage {
    /// Create a new image from the given data.
    pub fn new(data: impl Into<SmallVec<[Frame; 1]>>) -> Self {
        Self {
            id: next_image_id(),
            scale_factor: 1.0,
            data: data.into(),
            releasable: None,
        }
    }

    /// Create a single-frame image whose CPU pixel buffer is released after its
    /// first GPU atlas upload. Dimensions and frame count stay available so
    /// layout and cache accounting remain accurate after upload.
    ///
    /// Intended for single-window caches (such as web thumbnails); images shared
    /// across multiple windows or atlases should use [`Self::new`].
    pub fn new_releasable(frame: Frame) -> Self {
        let (width, height) = frame.buffer().dimensions();
        let delay = frame.delay();
        let raw = frame.into_buffer().into_raw();
        Self {
            id: next_image_id(),
            scale_factor: 1.0,
            data: SmallVec::new(),
            releasable: Some(ReleasableImage {
                size: size(width.into(), height.into()),
                delay,
                bytes: parking_lot::Mutex::new(Some(raw)),
            }),
        }
    }

    pub(crate) fn is_releasable(&self) -> bool {
        self.releasable.is_some()
    }

    /// Returns a copy of the CPU pixel buffer for `frame_index` on a releasable image
    /// without clearing it, so a failed atlas upload keeps the buffer intact for retry.
    pub(crate) fn clone_releasable_bytes(&self, frame_index: usize) -> Option<(Size<DevicePixels>, Vec<u8>)> {
        if frame_index != 0 {
            return None;
        }
        let releasable = self.releasable.as_ref()?;
        let guard = releasable.bytes.lock();
        let bytes = guard.as_ref()?;
        (!bytes.is_empty()).then(|| (releasable.size, bytes.clone()))
    }

    /// Frees the CPU pixel buffer of a releasable image after a successful GPU atlas upload.
    pub fn release_cpu_pixels(&self) {
        if let Some(releasable) = &self.releasable {
            *releasable.bytes.lock() = None;
        }
    }

    /// Returns `true` if this image is releasable and its CPU pixels have already been freed.
    pub fn pixels_released(&self) -> bool {
        self.releasable
            .as_ref()
            .is_some_and(|r| r.bytes.lock().is_none())
    }

    /// Convert this image into a byte slice.
    pub fn as_bytes(&self, frame_index: usize) -> Option<&[u8]> {
        self.data
            .get(frame_index)
            .map(|frame| frame.buffer().as_raw().as_slice())
    }

    /// Get the size of this image, in pixels.
    pub fn size(&self, frame_index: usize) -> Size<DevicePixels> {
        if let Some(releasable) = &self.releasable {
            return if frame_index == 0 {
                releasable.size
            } else {
                Size::default()
            };
        }
        self.data
            .get(frame_index)
            .map(|frame| {
                let (width, height) = frame.buffer().dimensions();
                size(width.into(), height.into())
            })
            .unwrap_or_default()
    }

    /// Get the size of this image, in pixels for display, adjusted for the scale factor.
    pub(crate) fn render_size(&self, frame_index: usize) -> Size<Pixels> {
        self.size(frame_index)
            .map(|v| (v.0 as f32 / self.scale_factor).into())
    }

    /// Get the delay of this frame from the previous
    pub fn delay(&self, frame_index: usize) -> Delay {
        if let Some(releasable) = &self.releasable {
            return if frame_index == 0 {
                releasable.delay
            } else {
                Delay::from_numer_denom_ms(100, 1)
            };
        }
        self.data
            .get(frame_index)
            .map(|frame| frame.delay())
            .unwrap_or(Delay::from_numer_denom_ms(100, 1))
    }

    /// Get the number of frames for this image.
    pub fn frame_count(&self) -> usize {
        if self.releasable.is_some() {
            1
        } else {
            self.data.len()
        }
    }
}

impl fmt::Debug for RenderImage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let dims = if let Some(releasable) = &self.releasable {
            Some((
                releasable.size.width.0.max(0) as u32,
                releasable.size.height.0.max(0) as u32,
            ))
        } else {
            self.data.first().map(|f| f.buffer().dimensions())
        };
        f.debug_struct("ImageData")
            .field("id", &self.id)
            .field("size", &dims)
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use smallvec::SmallVec;

    #[test]
    fn empty_render_image_does_not_panic() {
        let image = RenderImage::new(SmallVec::new());
        assert_eq!(image.frame_count(), 0);
        assert_eq!(image.size(0), Size::default());
        assert_eq!(image.as_bytes(0), None);
        assert_eq!(image.render_size(0), Size::default());
        assert_eq!(image.delay(0), Delay::from_numer_denom_ms(100, 1));
        let _ = format!("{image:?}");
    }

    #[test]
    fn releasable_render_image_keeps_metadata_after_pixel_release() {
        let buf = image::RgbaImage::from_raw(2, 3, vec![42u8; 2 * 3 * 4]).unwrap();
        let image = RenderImage::new_releasable(Frame::new(buf));
        assert_eq!(image.frame_count(), 1);
        assert_eq!(image.size(0), size(2.into(), 3.into()));
        assert_eq!(image.size(1), Size::default());
        assert!(!image.pixels_released());
        assert_eq!(image.as_bytes(0), None);

        // Reading for an attempted upload must leave CPU pixels intact until explicitly released.
        let (sz, bytes) = image.clone_releasable_bytes(0).unwrap();
        assert_eq!(sz, size(2.into(), 3.into()));
        assert_eq!(bytes.len(), 2 * 3 * 4);
        assert!(!image.pixels_released());
        assert!(image.clone_releasable_bytes(0).is_some());

        // After a successful upload, release frees CPU memory while preserving metadata.
        image.release_cpu_pixels();
        assert!(image.pixels_released());
        assert_eq!(image.clone_releasable_bytes(0), None);
        assert_eq!(image.size(0), size(2.into(), 3.into()));
        assert_eq!(image.frame_count(), 1);
        let _ = format!("{image:?}");
    }
}
