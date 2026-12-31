use etagere::BucketedAtlasAllocator;
use parking_lot::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use windows::Win32::Graphics::{
    Direct3D11::{
        D3D11_BIND_SHADER_RESOURCE, D3D11_BOX, D3D11_TEXTURE2D_DESC, D3D11_USAGE_DEFAULT,
        ID3D11Device, ID3D11DeviceContext, ID3D11ShaderResourceView, ID3D11Texture2D,
    },
    Dxgi::Common::*,
};

use gpui::{
    AtlasBackend, AtlasKey, AtlasState, AtlasTextureId, AtlasTextureKind, AtlasTextureList,
    AtlasTile, Bounds, DevicePixels, PlatformAtlas, Point, Size,
};

pub(crate) struct DirectXAtlas(Mutex<AtlasState<DirectXAtlasTextures>>, AtomicU64);

struct DirectXAtlasTextures {
    device: ID3D11Device,
    device_context: ID3D11DeviceContext,
    monochrome_textures: AtlasTextureList<DirectXAtlasTexture>,
    polychrome_textures: AtlasTextureList<DirectXAtlasTexture>,
    subpixel_textures: AtlasTextureList<DirectXAtlasTexture>,
    /// Stream Tube patch: an emptied polychrome texture kept for the next image
    /// instead of released (see `remove`).
    spare_polychrome: Option<usize>,
}

struct DirectXAtlasTexture {
    id: AtlasTextureId,
    bytes_per_pixel: u32,
    allocator: BucketedAtlasAllocator,
    texture: ID3D11Texture2D,
    view: [Option<ID3D11ShaderResourceView>; 1],
    live_atlas_keys: u32,
    /// Stream Tube patch: true when backed by an external shared DXGI texture
    /// (never packed with regular atlas tiles and never saved as `spare_polychrome`).
    external: bool,
}

impl DirectXAtlas {
    pub(crate) fn new(device: &ID3D11Device, device_context: &ID3D11DeviceContext) -> Self {
        DirectXAtlas(
            Mutex::new(AtlasState::new(DirectXAtlasTextures {
                device: device.clone(),
                device_context: device_context.clone(),
                monochrome_textures: Default::default(),
                polychrome_textures: Default::default(),
                subpixel_textures: Default::default(),
                spare_polychrome: None,
            })),
            AtomicU64::new(0),
        )
    }

    /// Returns the view backing `id`, or `None` once every tile in it has been
    /// removed. A scene can still reference such a texture when a cached view
    /// replays a paint from before the image was dropped, so callers must skip
    /// those sprites rather than assume the texture exists.
    pub(crate) fn get_texture_view(
        &self,
        id: AtlasTextureId,
    ) -> Option<[Option<ID3D11ShaderResourceView>; 1]> {
        let lock = self.0.lock();
        let texture = lock.backend.texture(id)?;
        Some(texture.view.clone())
    }

    pub(crate) fn handle_device_lost(
        &self,
        device: &ID3D11Device,
        device_context: &ID3D11DeviceContext,
    ) {
        let mut lock = self.0.lock();
        lock.clear(|textures| {
            textures.device = device.clone();
            textures.device_context = device_context.clone();
            textures.monochrome_textures = AtlasTextureList::default();
            textures.polychrome_textures = AtlasTextureList::default();
            textures.subpixel_textures = AtlasTextureList::default();
            textures.spare_polychrome = None;
        });
        self.1.fetch_add(1, Ordering::Release);
    }
}

impl PlatformAtlas for DirectXAtlas {
    fn get_or_insert_with<'a>(
        &self,
        key: AtlasKey,
        build: &mut dyn FnMut() -> anyhow::Result<
            Option<(Size<DevicePixels>, std::borrow::Cow<'a, [u8]>)>,
        >,
    ) -> anyhow::Result<Option<AtlasTile>> {
        self.0.lock().get_or_insert_with(key, build)
    }

    fn remove(&self, key: &AtlasKey) {
        self.0.lock().remove(key);
    }

    fn generation(&self) -> u64 {
        self.1.load(Ordering::Acquire)
    }

    fn get_or_insert_external_texture(
        &self,
        key: AtlasKey,
        shared_handle: usize,
        size: Size<DevicePixels>,
    ) -> anyhow::Result<Option<AtlasTile>> {
        if key.texture_kind() != AtlasTextureKind::Polychrome {
            anyhow::bail!("external shared textures require a polychrome atlas key");
        }
        if shared_handle == 0 || size.width.0 <= 0 || size.height.0 <= 0 {
            anyhow::bail!("invalid external shared texture handle or dimensions");
        }
        self.0.lock().get_or_insert_tile_with(key, |backend| {
            backend.insert_external(shared_handle, size).map(Some)
        })
    }
}

impl AtlasBackend for DirectXAtlasTextures {
    fn insert(
        &mut self,
        kind: AtlasTextureKind,
        size: Size<DevicePixels>,
        bytes: &[u8],
    ) -> anyhow::Result<AtlasTile> {
        let tile = self
            .allocate(size, kind)
            .ok_or_else(|| anyhow::anyhow!("failed to allocate"))?;
        let texture = self
            .texture(tile.texture_id)
            .ok_or_else(|| anyhow::anyhow!("allocated tile refers to a missing texture"))?;
        texture.upload(&self.device_context, tile.bounds, bytes);
        Ok(tile)
    }

    fn remove(&mut self, tile: AtlasTile) {
        let id = tile.texture_id;
        let index = id.index as usize;

        let textures = match id.kind {
            AtlasTextureKind::Monochrome => &mut self.monochrome_textures,
            AtlasTextureKind::Polychrome => &mut self.polychrome_textures,
            AtlasTextureKind::Subpixel => &mut self.subpixel_textures,
        };

        let Some(texture_slot) = textures.textures.get_mut(index) else {
            return;
        };

        let Some(mut texture) = texture_slot.take() else { return };
        if !texture.external {
            texture.allocator.deallocate(tile.tile_id.into());
        }
        texture.decrement_ref_count();
        if !texture.is_unreferenced() {
            *texture_slot = Some(texture);
            return;
        }
        // Stream Tube patch: external shared video textures are owned outside the
        // atlas and must release their slot immediately instead of becoming a spare.
        if id.kind != AtlasTextureKind::Polychrome || texture.external {
            textures.free_list.push(index);
            return;
        }
        // Stream Tube patch: a playing video is a new image every frame, too big to
        // share a texture with the one before it, so every frame created a texture
        // and released the previous one: driver work and GPU memory churn 25-60
        // times a second. The emptied texture stays as a spare instead (one at a
        // time), and the next frame is drawn into it.
        *texture_slot = Some(texture);
        if let Some(previous) = self.spare_polychrome.replace(index).filter(|p| *p != index) {
            let list = &mut self.polychrome_textures;
            if let Some(slot) = list.textures.get_mut(previous) {
                if slot.as_mut().is_some_and(|t| t.is_unreferenced()) {
                    *slot = None;
                    list.free_list.push(previous);
                }
            }
        }
    }
}

impl DirectXAtlasTextures {
    fn allocate(
        &mut self,
        size: Size<DevicePixels>,
        texture_kind: AtlasTextureKind,
    ) -> Option<AtlasTile> {
        {
            let textures = match texture_kind {
                AtlasTextureKind::Monochrome => &mut self.monochrome_textures,
                AtlasTextureKind::Polychrome => &mut self.polychrome_textures,
                AtlasTextureKind::Subpixel => &mut self.subpixel_textures,
            };

            if let Some(tile) = textures
                .iter_mut()
                .rev()
                .filter(|texture| !texture.external)
                .find_map(|texture| texture.allocate(size))
            {
                return Some(tile);
            }
        }

        let texture = self.push_texture(size, texture_kind)?;
        texture.allocate(size)
    }

    fn insert_external(
        &mut self,
        shared_handle: usize,
        size: Size<DevicePixels>,
    ) -> anyhow::Result<AtlasTile> {
        use windows::Win32::Foundation::HANDLE;
        let handle = HANDLE(shared_handle as *mut std::ffi::c_void);
        let mut texture: Option<ID3D11Texture2D> = None;
        // SAFETY: The caller passes a legacy DXGI shared handle created with
        // D3D11_RESOURCE_MISC_SHARED on the same adapter; `OpenSharedResource`
        // validates the handle and returns a COM error if invalid or from another adapter.
        unsafe {
            self.device.OpenSharedResource(handle, &mut texture)?;
        }
        let texture =
            texture.ok_or_else(|| anyhow::anyhow!("OpenSharedResource returned null texture"))?;
        let mut view: Option<ID3D11ShaderResourceView> = None;
        // SAFETY: `texture` is a valid ID3D11Texture2D opened above with SRV bind flag.
        unsafe {
            self.device
                .CreateShaderResourceView(&texture, None, Some(&mut view))?;
        }
        let texture_list = &mut self.polychrome_textures;
        let index = texture_list.free_list.pop();
        let id = AtlasTextureId {
            index: index.unwrap_or(texture_list.textures.len()) as u32,
            kind: AtlasTextureKind::Polychrome,
        };
        let atlas_texture = DirectXAtlasTexture {
            id,
            bytes_per_pixel: 4,
            // External textures are never packed into; use a minimal placeholder allocator.
            allocator: etagere::BucketedAtlasAllocator::new(etagere::Size::new(1, 1)),
            texture,
            view: [view],
            live_atlas_keys: 1,
            external: true,
        };
        if let Some(ix) = index {
            texture_list.textures[ix] = Some(atlas_texture);
        } else {
            texture_list.textures.push(Some(atlas_texture));
        }
        Ok(AtlasTile {
            texture_id: id,
            tile_id: gpui::TileId(0),
            bounds: Bounds {
                origin: Point::default(),
                size,
            },
            padding: 0,
        })
    }

    fn push_texture(
        &mut self,
        min_size: Size<DevicePixels>,
        kind: AtlasTextureKind,
    ) -> Option<&mut DirectXAtlasTexture> {
        const DEFAULT_ATLAS_SIZE: Size<DevicePixels> = Size {
            width: DevicePixels(1024),
            height: DevicePixels(1024),
        };
        // Max texture size for DirectX. See:
        // https://learn.microsoft.com/en-us/windows/win32/direct3d11/overviews-direct3d-11-resources-limits
        const MAX_ATLAS_SIZE: Size<DevicePixels> = Size {
            width: DevicePixels(16384),
            height: DevicePixels(16384),
        };
        let size = min_size.min(&MAX_ATLAS_SIZE).max(&DEFAULT_ATLAS_SIZE);
        let pixel_format;
        let bind_flag;
        let bytes_per_pixel;
        match kind {
            AtlasTextureKind::Monochrome => {
                pixel_format = DXGI_FORMAT_R8_UNORM;
                bind_flag = D3D11_BIND_SHADER_RESOURCE;
                bytes_per_pixel = 1;
            }
            AtlasTextureKind::Polychrome => {
                pixel_format = DXGI_FORMAT_B8G8R8A8_UNORM;
                bind_flag = D3D11_BIND_SHADER_RESOURCE;
                bytes_per_pixel = 4;
            }
            AtlasTextureKind::Subpixel => {
                pixel_format = DXGI_FORMAT_R8G8B8A8_UNORM;
                bind_flag = D3D11_BIND_SHADER_RESOURCE;
                bytes_per_pixel = 4;
            }
        }
        let texture_desc = D3D11_TEXTURE2D_DESC {
            Width: size.width.0 as u32,
            Height: size.height.0 as u32,
            MipLevels: 1,
            ArraySize: 1,
            Format: pixel_format,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: bind_flag.0 as u32,
            CPUAccessFlags: 0,
            MiscFlags: 0,
        };
        let mut texture: Option<ID3D11Texture2D> = None;
        unsafe {
            // This only returns None if the device is lost, which we will recreate later.
            // So it's ok to return None here.
            self.device
                .CreateTexture2D(&texture_desc, None, Some(&mut texture))
                .ok()?;
        }
        let texture = texture.unwrap();

        let texture_list = match kind {
            AtlasTextureKind::Monochrome => &mut self.monochrome_textures,
            AtlasTextureKind::Polychrome => &mut self.polychrome_textures,
            AtlasTextureKind::Subpixel => &mut self.subpixel_textures,
        };
        let index = texture_list.free_list.pop();
        let view = unsafe {
            let mut view = None;
            self.device
                .CreateShaderResourceView(&texture, None, Some(&mut view))
                .ok()?;
            [view]
        };
        let atlas_texture = DirectXAtlasTexture {
            id: AtlasTextureId {
                index: index.unwrap_or(texture_list.textures.len()) as u32,
                kind,
            },
            bytes_per_pixel,
            allocator: etagere::BucketedAtlasAllocator::new(device_size_to_etagere(size)),
            texture,
            view,
            live_atlas_keys: 0,
            external: false,
        };
        if let Some(ix) = index {
            texture_list.textures[ix] = Some(atlas_texture);
            texture_list.textures.get_mut(ix).unwrap().as_mut()
        } else {
            texture_list.textures.push(Some(atlas_texture));
            texture_list.textures.last_mut().unwrap().as_mut()
        }
    }

    fn texture(&self, id: AtlasTextureId) -> Option<&DirectXAtlasTexture> {
        let textures = match id.kind {
            AtlasTextureKind::Monochrome => &self.monochrome_textures,
            AtlasTextureKind::Polychrome => &self.polychrome_textures,
            AtlasTextureKind::Subpixel => &self.subpixel_textures,
        };
        textures.textures.get(id.index as usize)?.as_ref()
    }
}

impl DirectXAtlasTexture {
    fn allocate(&mut self, size: Size<DevicePixels>) -> Option<AtlasTile> {
        let allocation = self.allocator.allocate(device_size_to_etagere(size))?;
        let tile = AtlasTile {
            texture_id: self.id,
            tile_id: allocation.id.into(),
            bounds: Bounds {
                origin: etagere_point_to_device(allocation.rectangle.min),
                size,
            },
            padding: 0,
        };
        self.live_atlas_keys += 1;
        Some(tile)
    }

    fn upload(
        &self,
        device_context: &ID3D11DeviceContext,
        bounds: Bounds<DevicePixels>,
        bytes: &[u8],
    ) {
        // `UpdateSubresource` reads `row_pitch * height` bytes from `bytes` based on the
        // `D3D11_BOX` below. If the caller hands us a slice shorter than that, the driver would
        // over-read past the end of the source buffer (potentially by multiple megabytes), so bail
        // out instead. This is a first-insert path rather than a per-frame one, so the check is
        // effectively free.
        let row_bytes = bounds.size.width.to_bytes(self.bytes_per_pixel as u8) as usize;
        let expected = row_bytes * bounds.size.height.0.max(0) as usize;
        if bytes.len() < expected {
            log::error!(
                "DirectXAtlasTexture::upload: source slice is {} bytes but the {}x{} region \
                 requires {} bytes; skipping upload to avoid a driver over-read",
                bytes.len(),
                bounds.size.width.0,
                bounds.size.height.0,
                expected,
            );
            return;
        }
        unsafe {
            device_context.UpdateSubresource(
                &self.texture,
                0,
                Some(&D3D11_BOX {
                    left: bounds.left().0 as u32,
                    top: bounds.top().0 as u32,
                    front: 0,
                    right: bounds.right().0 as u32,
                    bottom: bounds.bottom().0 as u32,
                    back: 1,
                }),
                bytes.as_ptr() as _,
                bounds.size.width.to_bytes(self.bytes_per_pixel as u8),
                0,
            );
        }
    }

    fn decrement_ref_count(&mut self) {
        self.live_atlas_keys -= 1;
    }

    fn is_unreferenced(&mut self) -> bool {
        self.live_atlas_keys == 0
    }
}

fn device_size_to_etagere(size: Size<DevicePixels>) -> etagere::Size {
    etagere::Size::new(size.width.into(), size.height.into())
}

fn etagere_point_to_device(value: etagere::Point) -> Point<DevicePixels> {
    Point {
        x: DevicePixels::from(value.x),
        y: DevicePixels::from(value.y),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{ImageId, RenderImageParams};
    use std::borrow::Cow;
    use windows::Win32::{
        Foundation::HMODULE,
        Graphics::{
            Direct3D::D3D_DRIVER_TYPE_WARP,
            Direct3D11::{D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_SDK_VERSION, D3D11CreateDevice},
        },
    };

    fn create_atlas() -> Option<DirectXAtlas> {
        let mut device: Option<ID3D11Device> = None;
        let mut device_context: Option<ID3D11DeviceContext> = None;
        unsafe {
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_WARP,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut device_context),
            )
        }
        .ok()?;
        Some(DirectXAtlas::new(&device?, &device_context?))
    }

    fn make_image_key(image_id: usize) -> AtlasKey {
        AtlasKey::Image(RenderImageParams {
            image_id: ImageId(image_id),
            frame_index: 0,
        })
    }

    fn insert_tile(atlas: &DirectXAtlas, key: AtlasKey, size: Size<DevicePixels>) -> AtlasTile {
        atlas
            .get_or_insert_with(key, &mut || {
                let byte_count = (size.width.0 as usize) * (size.height.0 as usize) * 4;
                Ok(Some((size, Cow::Owned(vec![0u8; byte_count]))))
            })
            .expect("allocation should succeed")
            .expect("callback returns Some")
    }

    #[test]
    fn test_remove_deallocates_tile_space_for_reuse() {
        let Some(atlas) = create_atlas() else {
            return;
        };

        let small = Size {
            width: DevicePixels(64),
            height: DevicePixels(64),
        };
        let big = Size {
            width: DevicePixels(700),
            height: DevicePixels(700),
        };

        let keeper_key = make_image_key(1);
        let big_key_a = make_image_key(2);
        let big_key_b = make_image_key(3);

        let keeper_tile = insert_tile(&atlas, keeper_key, small);
        let tile_a = insert_tile(&atlas, big_key_a.clone(), big);
        assert_eq!(keeper_tile.texture_id, tile_a.texture_id);

        atlas.remove(&big_key_a);

        let tile_b = insert_tile(&atlas, big_key_b, big);
        assert_eq!(tile_b.texture_id, keeper_tile.texture_id);
    }

    #[test]
    fn test_external_shared_texture_lifecycle_and_isolation() {
        use windows::Win32::Graphics::{
            Direct3D::D3D_DRIVER_TYPE_WARP,
            Direct3D11::{
                D3D11_BIND_RENDER_TARGET, D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                D3D11_RESOURCE_MISC_SHARED, D3D11_SDK_VERSION, D3D11CreateDevice,
            },
            Dxgi::IDXGIResource,
        };
        use windows::core::Interface;

        let Some(atlas) = create_atlas() else {
            return;
        };

        let tex_size = Size {
            width: DevicePixels(64),
            height: DevicePixels(64),
        };
        let invalid_key = make_image_key(9001);
        assert!(
            atlas
                .get_or_insert_external_texture(invalid_key, 0, tex_size)
                .is_err(),
            "handle 0 must be rejected"
        );

        let mut producer_device: Option<ID3D11Device> = None;
        let mut producer_ctx: Option<ID3D11DeviceContext> = None;
        // SAFETY: Output pointers point to valid stack Options; WARP device creation is safe.
        let created = unsafe {
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_WARP,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut producer_device),
                None,
                Some(&mut producer_ctx),
            )
        };
        if created.is_err() {
            return;
        }
        let Some(producer_device) = producer_device else {
            return;
        };
        let desc = D3D11_TEXTURE2D_DESC {
            Width: 64,
            Height: 64,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32,
            CPUAccessFlags: 0,
            MiscFlags: D3D11_RESOURCE_MISC_SHARED.0 as u32,
        };
        let mut shared_tex: Option<ID3D11Texture2D> = None;
        // SAFETY: `desc` is valid and `shared_tex` is a stack Option output pointer.
        if unsafe { producer_device.CreateTexture2D(&desc, None, Some(&mut shared_tex)) }.is_err() {
            return;
        }
        let Some(shared_tex) = shared_tex else {
            return;
        };
        let Ok(dxgi_res) = shared_tex.cast::<IDXGIResource>() else {
            return;
        };
        // SAFETY: `dxgi_res` wraps a D3D11_RESOURCE_MISC_SHARED texture.
        let Ok(shared_handle) = (unsafe { dxgi_res.GetSharedHandle() }) else {
            return;
        };
        let handle_usize = shared_handle.0 as usize;
        assert_ne!(handle_usize, 0);

        let ext_key = make_image_key(9002);
        let tile_first = atlas
            .get_or_insert_external_texture(ext_key.clone(), handle_usize, tex_size)
            .expect("OpenSharedResource should succeed on WARP")
            .expect("DirectXAtlas returns Some(tile)");
        let tile_cached = atlas
            .get_or_insert_external_texture(ext_key.clone(), handle_usize, tex_size)
            .expect("cached lookup should succeed")
            .expect("cached lookup returns Some(tile)");
        assert_eq!(tile_first, tile_cached);

        // Regular image tiles must never pack into an external shared video texture.
        let regular_key = make_image_key(9003);
        let regular_tile = insert_tile(&atlas, regular_key, tex_size);
        assert_ne!(regular_tile.texture_id, tile_first.texture_id);

        // Removing an external texture must drop its slot immediately (not save as spare).
        atlas.remove(&ext_key);
        assert!(atlas.get_texture_view(tile_first.texture_id).is_none());
    }
}
