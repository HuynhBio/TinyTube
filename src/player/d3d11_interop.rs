//! Zero-copy OpenGL <-> D3D11 interop bridge (`WGL_NV_DX_interop2` + legacy
//! `DXGI_SHARED_HANDLE`) for rendering `libmpv` frames directly into GPUI's
//! `DirectXAtlas` on Windows.
//!
//! Every failure returns `Err` so `Mpv` can fall back cleanly to `"sw"` without
//! panicking (release builds use `panic = "abort"`).
#![cfg(windows)]

use anyhow::{Result, anyhow};
use gpui_kit::ImageId;
use std::collections::VecDeque;
use std::ffi::{c_char, c_void};
use std::sync::Once;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{HINSTANCE, HMODULE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_HARDWARE;
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_RENDER_TARGET, D3D11_BIND_SHADER_RESOURCE, D3D11_CREATE_DEVICE_BGRA_SUPPORT,
    D3D11_RESOURCE_MISC_SHARED, D3D11_SDK_VERSION, D3D11_TEXTURE2D_DESC, D3D11_USAGE_DEFAULT,
    D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext, ID3D11Multithread, ID3D11Texture2D,
};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};
use windows::Win32::Graphics::Dxgi::IDXGIResource;
use windows::Win32::Graphics::Gdi::{GetDC, HDC, ReleaseDC};
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows::Win32::UI::WindowsAndMessaging::{
    CS_OWNDC, CreateWindowExW, DefWindowProcW, DestroyWindow, HWND_MESSAGE, RegisterClassW,
    WINDOW_EX_STYLE, WNDCLASSW, WS_POPUP,
};
use windows::core::{Interface, PCSTR, w};

/// Width of the downsampled BGRA sample used for Ambient Mode and Auto-crop.
pub const SAMPLE_W: u32 = 64;
/// Height of the downsampled BGRA sample used for Ambient Mode and Auto-crop.
pub const SAMPLE_H: u32 = 36;
/// Byte count of one `64x36` BGRA sample (`9,216` bytes).
pub const SAMPLE_BYTES: usize = (SAMPLE_W * SAMPLE_H * 4) as usize;
/// Minimum spacing between GPU sample readbacks when Ambient Mode or Auto-crop is active.
pub const SAMPLE_INTERVAL: Duration = Duration::from_millis(900);

/// Number of shared textures in the interop ring (front displayed, queued, back write).
const SLOT_COUNT: usize = 3;
/// Minimum number of frames a replaced `ID3D11Texture2D` stays alive after retirement.
const RETIRE_AFTER_FRAMES: u64 = 4;

// Upper half of `usize` so external interop `ImageId`s never collide with `RenderImage::new`'s counter.
static NEXT_EXT_IMAGE_ID: AtomicUsize = AtomicUsize::new(usize::MAX / 2);

fn next_external_image_id() -> ImageId {
    ImageId(NEXT_EXT_IMAGE_ID.fetch_add(1, Ordering::Relaxed))
}

/// Returns true when `TINYTUBE_FORCE_SW_RENDER` (or legacy `STREAMTUBE_FORCE_SW_RENDER`) forces software video rendering.
pub fn force_sw_render() -> bool {
    let val = std::env::var("TINYTUBE_FORCE_SW_RENDER")
        .or_else(|_| std::env::var("STREAMTUBE_FORCE_SW_RENDER"))
        .ok();
    force_sw_render_value(val.as_deref())
}

pub(crate) fn force_sw_render_value(val: Option<&str>) -> bool {
    val.is_some_and(|v| v == "1" || v.eq_ignore_ascii_case("true"))
}

/// Clamps render target dimensions to valid D3D11/mpv bounds.
pub(crate) fn normalize_render_size(w: u32, h: u32) -> (u32, u32) {
    (w.clamp(16, 3840), h.clamp(16, 2160))
}

/// Checked BGRA byte size for a shared slot.
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) fn slot_buffer_bytes(w: u32, h: u32) -> Option<usize> {
    let row = (w as usize).checked_mul(4)?;
    row.checked_mul(h as usize)
}

/// Row stride (in bytes) of the `64x36` BGRA sample buffer.
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) const fn sample_stride_bytes() -> usize {
    (SAMPLE_W * 4) as usize
}

/// Picks the next ring slot in round-robin order starting at `start`, skipping
/// slots whose `ImageId` is currently displayed by GPUI or queued in `RenderShared::frame`.
pub(crate) fn pick_slot_index(
    slot_ids: [usize; SLOT_COUNT],
    start: usize,
    displayed_id: usize,
    queued_id: usize,
) -> usize {
    let base = start % SLOT_COUNT;
    (0..SLOT_COUNT)
        .map(|offset| (base + offset) % SLOT_COUNT)
        .find(|&idx| {
            let id = slot_ids[idx];
            id == 0 || (id != displayed_id && id != queued_id)
        })
        .unwrap_or(base)
}

/// Simple interval gate for the `64x36` Ambient/Auto-crop GPU readback.
pub(crate) struct SampleThrottle {
    last: Option<Instant>,
    interval: Duration,
}

impl SampleThrottle {
    pub(crate) fn new(interval: Duration) -> Self {
        Self { last: None, interval }
    }

    pub(crate) fn due(&self, now: Instant) -> bool {
        self.last
            .is_none_or(|prev| now.saturating_duration_since(prev) >= self.interval)
    }

    pub(crate) fn mark(&mut self, now: Instant) {
        self.last = Some(now);
    }
}

/// Checks `wglGetProcAddress` return value against documented Win32 failure sentinels.
pub(crate) fn is_valid_gl_proc(ptr: *mut c_void) -> bool {
    let addr = ptr as usize;
    addr != 0 && addr != 1 && addr != 2 && addr != 3 && addr != usize::MAX
}

#[repr(C)]
struct PixelFormatDescriptor {
    n_size: u16,
    n_version: u16,
    dw_flags: u32,
    i_pixel_type: u8,
    c_color_bits: u8,
    c_red_bits: u8,
    c_red_shift: u8,
    c_green_bits: u8,
    c_green_shift: u8,
    c_blue_bits: u8,
    c_blue_shift: u8,
    c_alpha_bits: u8,
    c_alpha_shift: u8,
    c_accum_bits: u8,
    c_accum_red_bits: u8,
    c_accum_green_bits: u8,
    c_accum_blue_bits: u8,
    c_accum_alpha_bits: u8,
    c_depth_bits: u8,
    c_stencil_bits: u8,
    c_aux_buffers: u8,
    i_layer_type: u8,
    b_reserved: u8,
    dw_layer_mask: u32,
    dw_visible_mask: u32,
    dw_damage_mask: u32,
}

const PFD_DOUBLEBUFFER: u32 = 0x0000_0001;
const PFD_DRAW_TO_WINDOW: u32 = 0x0000_0004;
const PFD_SUPPORT_OPENGL: u32 = 0x0000_0020;
const PFD_TYPE_RGBA: u8 = 0;
const PFD_MAIN_PLANE: u8 = 0;

const GL_SCISSOR_TEST: u32 = 0x0C11;
const GL_PACK_ROW_LENGTH: u32 = 0x0D02;
const GL_PACK_SKIP_ROWS: u32 = 0x0D03;
const GL_PACK_SKIP_PIXELS: u32 = 0x0D04;
const GL_PACK_ALIGNMENT: u32 = 0x0D05;
const GL_TEXTURE_2D: u32 = 0x0DE1;
const GL_RGBA: u32 = 0x1908;
const GL_RGBA8: i32 = 0x8058;
const GL_BGRA: u32 = 0x80E1;
const GL_UNSIGNED_BYTE: u32 = 0x1401;
const GL_LINEAR: i32 = 0x2601;
const GL_TEXTURE_MAG_FILTER: u32 = 0x2800;
const GL_TEXTURE_MIN_FILTER: u32 = 0x2801;
const GL_COLOR_BUFFER_BIT: u32 = 0x0000_4000;
const GL_PIXEL_PACK_BUFFER: u32 = 0x88EB;
const GL_FRAMEBUFFER_SRGB: u32 = 0x8DB9;
const GL_FRAMEBUFFER: u32 = 0x8D40;
const GL_READ_FRAMEBUFFER: u32 = 0x8CA8;
const GL_DRAW_FRAMEBUFFER: u32 = 0x8CA9;
const GL_COLOR_ATTACHMENT0: u32 = 0x8CE0;
const GL_FRAMEBUFFER_COMPLETE: u32 = 0x8CD5;

// `WGL_ACCESS_READ_WRITE_NV` permits FBO rendering, alpha clear, and `glBlitFramebuffer` readback.
const WGL_ACCESS_READ_WRITE_NV: u32 = 0x0001;

#[link(name = "gdi32")]
unsafe extern "system" {
    fn ChoosePixelFormat(hdc: *mut c_void, ppfd: *const PixelFormatDescriptor) -> i32;
    fn SetPixelFormat(hdc: *mut c_void, format: i32, ppfd: *const PixelFormatDescriptor) -> i32;
}

#[link(name = "opengl32")]
unsafe extern "system" {
    fn wglCreateContext(hdc: *mut c_void) -> *mut c_void;
    fn wglDeleteContext(hglrc: *mut c_void) -> i32;
    fn wglMakeCurrent(hdc: *mut c_void, hglrc: *mut c_void) -> i32;
    fn wglGetProcAddress(lpsz_proc: *const c_char) -> *mut c_void;
}

type WglDXOpenDeviceNV = unsafe extern "system" fn(*mut c_void) -> *mut c_void;
type WglDXCloseDeviceNV = unsafe extern "system" fn(*mut c_void) -> i32;
type WglDXRegisterObjectNV =
    unsafe extern "system" fn(*mut c_void, *mut c_void, u32, u32, u32) -> *mut c_void;
type WglDXUnregisterObjectNV = unsafe extern "system" fn(*mut c_void, *mut c_void) -> i32;
type WglDXLockObjectsNV = unsafe extern "system" fn(*mut c_void, i32, *mut *mut c_void) -> i32;
type WglDXUnlockObjectsNV = unsafe extern "system" fn(*mut c_void, i32, *mut *mut c_void) -> i32;

type GlGenFramebuffers = unsafe extern "system" fn(i32, *mut u32);
type GlDeleteFramebuffers = unsafe extern "system" fn(i32, *const u32);
type GlBindFramebuffer = unsafe extern "system" fn(u32, u32);
type GlFramebufferTexture2D = unsafe extern "system" fn(u32, u32, u32, u32, i32);
type GlCheckFramebufferStatus = unsafe extern "system" fn(u32) -> u32;
type GlBlitFramebuffer =
    unsafe extern "system" fn(i32, i32, i32, i32, i32, i32, i32, i32, u32, u32);
type GlGenTextures = unsafe extern "system" fn(i32, *mut u32);
type GlDeleteTextures = unsafe extern "system" fn(i32, *const u32);
type GlBindTexture = unsafe extern "system" fn(u32, u32);
type GlTexImage2D = unsafe extern "system" fn(u32, i32, i32, i32, i32, i32, u32, u32, *const c_void);
type GlTexParameteri = unsafe extern "system" fn(u32, u32, i32);
type GlReadPixels = unsafe extern "system" fn(i32, i32, i32, i32, u32, u32, *mut c_void);
type GlPixelStorei = unsafe extern "system" fn(u32, i32);
type GlBindBuffer = unsafe extern "system" fn(u32, u32);
type GlFinish = unsafe extern "system" fn();
type GlColorMask = unsafe extern "system" fn(u8, u8, u8, u8);
type GlClearColor = unsafe extern "system" fn(f32, f32, f32, f32);
type GlClear = unsafe extern "system" fn(u32);
type GlDisable = unsafe extern "system" fn(u32);

struct GlFns {
    wgl_dx_open_device_nv: WglDXOpenDeviceNV,
    wgl_dx_close_device_nv: WglDXCloseDeviceNV,
    wgl_dx_register_object_nv: WglDXRegisterObjectNV,
    wgl_dx_unregister_object_nv: WglDXUnregisterObjectNV,
    wgl_dx_lock_objects_nv: WglDXLockObjectsNV,
    wgl_dx_unlock_objects_nv: WglDXUnlockObjectsNV,
    gen_framebuffers: GlGenFramebuffers,
    delete_framebuffers: GlDeleteFramebuffers,
    bind_framebuffer: GlBindFramebuffer,
    framebuffer_texture_2d: GlFramebufferTexture2D,
    check_framebuffer_status: GlCheckFramebufferStatus,
    blit_framebuffer: GlBlitFramebuffer,
    gen_textures: GlGenTextures,
    delete_textures: GlDeleteTextures,
    bind_texture: GlBindTexture,
    tex_image_2d: GlTexImage2D,
    tex_parameteri: GlTexParameteri,
    read_pixels: GlReadPixels,
    pixel_store_i: GlPixelStorei,
    bind_buffer: Option<GlBindBuffer>,
    finish: GlFinish,
    color_mask: GlColorMask,
    clear_color: GlClearColor,
    clear: GlClear,
    disable: GlDisable,
}

/// Resolves an OpenGL or WGL symbol using the active thread-local WGL context,
/// falling back to `opengl32.dll` for core OpenGL 1.1 exports.
///
/// # Safety
/// `name` must be a valid NUL-terminated ASCII C string, and if non-null, `ctx`
/// must be the `HMODULE` value of `opengl32.dll`.
pub(crate) unsafe extern "C" fn gl_get_proc_address(
    ctx: *mut c_void,
    name: *const c_char,
) -> *mut c_void {
    if name.is_null() {
        return std::ptr::null_mut();
    }
    // SAFETY: Caller guarantees `name` is a valid NUL-terminated C string.
    let ptr = unsafe { wglGetProcAddress(name) };
    if is_valid_gl_proc(ptr) {
        return ptr;
    }
    if ctx.is_null() {
        return std::ptr::null_mut();
    }
    // SAFETY: `ctx` is `opengl32.dll`'s HMODULE and `name` is a valid NUL-terminated C string.
    unsafe {
        GetProcAddress(HMODULE(ctx), PCSTR(name.cast()))
            .map(|f| f as *mut c_void)
            .unwrap_or(std::ptr::null_mut())
    }
}

impl GlFns {
    fn load(opengl32: HMODULE) -> Result<Self> {
        // SAFETY: Each literal is NUL-terminated and matches the exact Win32/GL ABI signature.
        macro_rules! load {
            ($name:literal, $ty:ty) => {{
                let ptr = unsafe { gl_get_proc_address(opengl32.0, $name.as_ptr().cast()) };
                if !is_valid_gl_proc(ptr) {
                    return Err(anyhow!(concat!("missing GL/WGL symbol: ", stringify!($name))));
                }
                // SAFETY: `ptr` is non-null and validated via `is_valid_gl_proc` for the requested GL/WGL export.
                unsafe { std::mem::transmute::<*mut c_void, $ty>(ptr) }
            }};
        }
        macro_rules! load_opt {
            ($name:literal, $ty:ty) => {{
                let ptr = unsafe { gl_get_proc_address(opengl32.0, $name.as_ptr().cast()) };
                if is_valid_gl_proc(ptr) {
                    // SAFETY: `ptr` is non-null and validated via `is_valid_gl_proc` for the requested GL export.
                    Some(unsafe { std::mem::transmute::<*mut c_void, $ty>(ptr) })
                } else {
                    None
                }
            }};
        }
        Ok(Self {
            wgl_dx_open_device_nv: load!(b"wglDXOpenDeviceNV\0", WglDXOpenDeviceNV),
            wgl_dx_close_device_nv: load!(b"wglDXCloseDeviceNV\0", WglDXCloseDeviceNV),
            wgl_dx_register_object_nv: load!(b"wglDXRegisterObjectNV\0", WglDXRegisterObjectNV),
            wgl_dx_unregister_object_nv: load!(b"wglDXUnregisterObjectNV\0", WglDXUnregisterObjectNV),
            wgl_dx_lock_objects_nv: load!(b"wglDXLockObjectsNV\0", WglDXLockObjectsNV),
            wgl_dx_unlock_objects_nv: load!(b"wglDXUnlockObjectsNV\0", WglDXUnlockObjectsNV),
            gen_framebuffers: load!(b"glGenFramebuffers\0", GlGenFramebuffers),
            delete_framebuffers: load!(b"glDeleteFramebuffers\0", GlDeleteFramebuffers),
            bind_framebuffer: load!(b"glBindFramebuffer\0", GlBindFramebuffer),
            framebuffer_texture_2d: load!(b"glFramebufferTexture2D\0", GlFramebufferTexture2D),
            check_framebuffer_status: load!(b"glCheckFramebufferStatus\0", GlCheckFramebufferStatus),
            blit_framebuffer: load!(b"glBlitFramebuffer\0", GlBlitFramebuffer),
            gen_textures: load!(b"glGenTextures\0", GlGenTextures),
            delete_textures: load!(b"glDeleteTextures\0", GlDeleteTextures),
            bind_texture: load!(b"glBindTexture\0", GlBindTexture),
            tex_image_2d: load!(b"glTexImage2D\0", GlTexImage2D),
            tex_parameteri: load!(b"glTexParameteri\0", GlTexParameteri),
            read_pixels: load!(b"glReadPixels\0", GlReadPixels),
            pixel_store_i: load!(b"glPixelStorei\0", GlPixelStorei),
            bind_buffer: load_opt!(b"glBindBuffer\0", GlBindBuffer),
            finish: load!(b"glFinish\0", GlFinish),
            color_mask: load!(b"glColorMask\0", GlColorMask),
            clear_color: load!(b"glClearColor\0", GlClearColor),
            clear: load!(b"glClear\0", GlClear),
            disable: load!(b"glDisable\0", GlDisable),
        })
    }
}

unsafe extern "system" fn interop_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // SAFETY: Standard forwarding of unhandled messages for our hidden message-only window.
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

/// Hidden message-only window and its thread-affine WGL context.
struct HiddenGlWindow {
    hwnd: HWND,
    hdc: HDC,
    hglrc: *mut c_void,
}

impl HiddenGlWindow {
    fn new() -> Result<Self> {
        // SAFETY: Retrieving the current executable module handle has no aliasing requirements.
        let module = unsafe { GetModuleHandleW(None)? };
        let hinstance = HINSTANCE(module.0);
        let class_name = w!("TinyTube::MpvInterop");

        static REGISTER: Once = Once::new();
        REGISTER.call_once(|| {
            let wc = WNDCLASSW {
                style: CS_OWNDC,
                lpfnWndProc: Some(interop_wnd_proc),
                hInstance: hinstance,
                lpszClassName: class_name,
                ..Default::default()
            };
            // SAFETY: `class_name` is a `'static` wide string literal and `interop_wnd_proc` is valid.
            unsafe {
                let _ = RegisterClassW(&wc);
            }
        });

        // SAFETY: Creates a hidden message-only window owned by the current render thread.
        let hwnd = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                class_name,
                None,
                WS_POPUP,
                0,
                0,
                0,
                0,
                Some(HWND_MESSAGE),
                None,
                Some(hinstance),
                None,
            )?
        };
        // SAFETY: `hwnd` is a valid CS_OWNDC window created immediately above.
        let hdc = unsafe { GetDC(Some(hwnd)) };
        if hdc.0.is_null() {
            // SAFETY: `hwnd` is valid and has no live DC to release.
            unsafe {
                let _ = DestroyWindow(hwnd);
            }
            return Err(anyhow!("GetDC failed for interop window"));
        }

        let pfd = PixelFormatDescriptor {
            n_size: std::mem::size_of::<PixelFormatDescriptor>() as u16,
            n_version: 1,
            dw_flags: PFD_DRAW_TO_WINDOW | PFD_SUPPORT_OPENGL | PFD_DOUBLEBUFFER,
            i_pixel_type: PFD_TYPE_RGBA,
            c_color_bits: 32,
            c_red_bits: 0,
            c_red_shift: 0,
            c_green_bits: 0,
            c_green_shift: 0,
            c_blue_bits: 0,
            c_blue_shift: 0,
            c_alpha_bits: 8,
            c_alpha_shift: 0,
            c_accum_bits: 0,
            c_accum_red_bits: 0,
            c_accum_green_bits: 0,
            c_accum_blue_bits: 0,
            c_accum_alpha_bits: 0,
            c_depth_bits: 0,
            c_stencil_bits: 0,
            c_aux_buffers: 0,
            i_layer_type: PFD_MAIN_PLANE,
            b_reserved: 0,
            dw_layer_mask: 0,
            dw_visible_mask: 0,
            dw_damage_mask: 0,
        };

        // SAFETY: `hdc` is valid and `pfd` has exact Win32 PIXELFORMATDESCRIPTOR layout.
        let fmt = unsafe { ChoosePixelFormat(hdc.0, &pfd) };
        if fmt == 0 || unsafe { SetPixelFormat(hdc.0, fmt, &pfd) } == 0 {
            // SAFETY: Releases the DC and destroys the window owned by this thread.
            unsafe {
                let _ = ReleaseDC(Some(hwnd), hdc);
                let _ = DestroyWindow(hwnd);
            }
            return Err(anyhow!("SetPixelFormat failed for interop window"));
        }

        // SAFETY: `hdc` has a valid OpenGL-capable pixel format selected.
        let hglrc = unsafe { wglCreateContext(hdc.0) };
        if hglrc.is_null() {
            // SAFETY: Releases the DC and destroys the window owned by this thread.
            unsafe {
                let _ = ReleaseDC(Some(hwnd), hdc);
                let _ = DestroyWindow(hwnd);
            }
            return Err(anyhow!("wglCreateContext failed"));
        }

        // SAFETY: Makes `hglrc` current on the render thread for extension loading and rendering.
        if unsafe { wglMakeCurrent(hdc.0, hglrc) } == 0 {
            // SAFETY: Unwinds context, DC, and window cleanly on failure.
            unsafe {
                let _ = wglDeleteContext(hglrc);
                let _ = ReleaseDC(Some(hwnd), hdc);
                let _ = DestroyWindow(hwnd);
            }
            return Err(anyhow!("wglMakeCurrent failed"));
        }

        Ok(Self { hwnd, hdc, hglrc })
    }

    fn make_current(&self) -> bool {
        // SAFETY: `self.hdc` and `self.hglrc` remain valid until `HiddenGlWindow::drop`.
        unsafe { wglMakeCurrent(self.hdc.0, self.hglrc) != 0 }
    }
}

impl Drop for HiddenGlWindow {
    fn drop(&mut self) {
        // SAFETY: Runs on the creating render thread; detaches and destroys WGL context, DC, and HWND.
        unsafe {
            let _ = wglMakeCurrent(std::ptr::null_mut(), std::ptr::null_mut());
            if !self.hglrc.is_null() {
                let _ = wglDeleteContext(self.hglrc);
            }
            if !self.hdc.0.is_null() {
                let _ = ReleaseDC(Some(self.hwnd), self.hdc);
            }
            if !self.hwnd.0.is_null() {
                let _ = DestroyWindow(self.hwnd);
            }
        }
    }
}

struct SharedSlot {
    d3d_tex: ID3D11Texture2D,
    shared_handle: usize,
    gl_tex: u32,
    gl_fbo: u32,
    dx_obj: *mut c_void,
    image_id: ImageId,
    width: u32,
    height: u32,
}

/// Output of one zero-copy frame rendered into the shared DXGI ring.
pub(crate) struct RenderedSharedFrame {
    pub(crate) image_id: ImageId,
    pub(crate) shared_handle: usize,
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) retired_ids: Vec<usize>,
    pub(crate) sample: Option<Vec<u8>>,
}

/// Thread-affine headless WGL + D3D11 interop bridge (must live only on `mpv-render`).
///
/// Field drop order matters: `gl_window` is declared last so it drops after
/// `InteropContext::drop` unregisters slots, deletes GL objects, and closes `dx_device`.
pub(crate) struct InteropContext {
    d3d_device: ID3D11Device,
    _d3d_context: ID3D11DeviceContext,
    opengl32: HMODULE,
    gl: GlFns,
    dx_device: *mut c_void,
    slots: [Option<SharedSlot>; SLOT_COUNT],
    next_slot: usize,
    retired: VecDeque<(ID3D11Texture2D, usize, u64)>,
    sample_fbo: u32,
    sample_tex: u32,
    render_serial: u64,
    sample_throttle: SampleThrottle,
    gl_window: HiddenGlWindow,
}

impl InteropContext {
    /// Creates a hidden WGL context, verifies `WGL_NV_DX_interop2` + FBO exports,
    /// creates a hardware-only D3D11 device, and opens the interop device handle.
    pub(crate) fn new() -> Result<Self> {
        let gl_window = HiddenGlWindow::new()?;
        // SAFETY: `opengl32.dll` is already loaded in this process via direct link.
        let opengl32 = unsafe { GetModuleHandleW(w!("opengl32.dll"))? };
        let gl = GlFns::load(opengl32)?;

        let mut d3d_device: Option<ID3D11Device> = None;
        let mut d3d_context: Option<ID3D11DeviceContext> = None;
        // Hardware-only device: WARP/software adapters fall back directly to libmpv `"sw"`.
        // SAFETY: Output pointers point to valid stack Options; flags request BGRA support.
        unsafe {
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_HARDWARE,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut d3d_device),
                None,
                Some(&mut d3d_context),
            )?;
        }
        let d3d_device =
            d3d_device.ok_or_else(|| anyhow!("D3D11CreateDevice returned null device"))?;
        let d3d_context =
            d3d_context.ok_or_else(|| anyhow!("D3D11CreateDevice returned null context"))?;

        if let Ok(mt) = d3d_device.cast::<ID3D11Multithread>() {
            // SAFETY: Enabling multithread protection on a valid D3D11 device is safe.
            unsafe {
                let _ = mt.SetMultithreadProtected(true);
            }
        }

        // SAFETY: `d3d_device` is alive and its raw COM pointer stays valid until after `wglDXCloseDeviceNV`.
        let dx_device = unsafe { (gl.wgl_dx_open_device_nv)(d3d_device.as_raw()) };
        if dx_device.is_null() {
            return Err(anyhow!("wglDXOpenDeviceNV returned null"));
        }

        let (sample_fbo, sample_tex) = create_sample_fbo(&gl);

        Ok(Self {
            d3d_device,
            _d3d_context: d3d_context,
            opengl32,
            gl,
            dx_device,
            slots: [None, None, None],
            next_slot: 0,
            retired: VecDeque::new(),
            sample_fbo,
            sample_tex,
            render_serial: 0,
            sample_throttle: SampleThrottle::new(SAMPLE_INTERVAL),
            gl_window,
        })
    }

    /// Context pointer passed to `mpv_opengl_init_params::get_proc_address_ctx`.
    pub(crate) fn proc_address_ctx(&self) -> *mut c_void {
        self.opengl32.0
    }

    /// Ensures the thread-affine WGL context is current before calling libmpv OpenGL APIs.
    pub(crate) fn make_current(&self) -> bool {
        self.gl_window.make_current()
    }

    /// Renders one frame into an idle shared `ID3D11Texture2D` slot via `render_fn`.
    pub(crate) fn render_frame(
        &mut self,
        target_w: u32,
        target_h: u32,
        displayed_id: usize,
        queued_id: usize,
        sample_enabled: bool,
        render_fn: impl FnOnce(i32, u32, u32) -> Result<()>,
    ) -> Result<RenderedSharedFrame> {
        if !self.gl_window.make_current() {
            return Err(anyhow!("wglMakeCurrent failed before frame render"));
        }
        let (w, h) = normalize_render_size(target_w, target_h);
        self.render_serial = self.render_serial.wrapping_add(1);
        let serial = self.render_serial;

        self.retired.retain(|(_, id, retired_at)| {
            *id == displayed_id
                || *id == queued_id
                || serial.saturating_sub(*retired_at) < RETIRE_AFTER_FRAMES
        });

        let slot_ids = [
            self.slots[0].as_ref().map_or(0, |s| s.image_id.0),
            self.slots[1].as_ref().map_or(0, |s| s.image_id.0),
            self.slots[2].as_ref().map_or(0, |s| s.image_id.0),
        ];
        let idx = pick_slot_index(slot_ids, self.next_slot, displayed_id, queued_id);
        let mut retired_ids = Vec::new();

        let needs_recreate = self.slots[idx]
            .as_ref()
            .is_none_or(|s| s.width != w || s.height != h);
        if needs_recreate {
            if let Some(old) = self.slots[idx].take() {
                destroy_slot_gl(&self.gl, self.dx_device, &old);
                retired_ids.push(old.image_id.0);
                self.retired.push_back((old.d3d_tex, old.image_id.0, serial));
            }
            self.slots[idx] = Some(create_slot(&self.d3d_device, &self.gl, self.dx_device, w, h)?);
        }

        let Some(slot) = self.slots[idx].as_mut() else {
            return Err(anyhow!("shared interop slot missing after creation"));
        };
        let mut dx_obj = slot.dx_obj;
        // SAFETY: `self.dx_device` and `dx_obj` are valid and WGL context is current on this thread.
        if unsafe { (self.gl.wgl_dx_lock_objects_nv)(self.dx_device, 1, &mut dx_obj) } == 0 {
            return Err(anyhow!("wglDXLockObjectsNV failed (device lost or reset)"));
        }

        let render_res = render_fn(slot.gl_fbo as i32, w, h);
        let mut sample = None;
        if render_res.is_ok() {
            // SAFETY: WGL context is current and `slot.gl_fbo` is locked and complete.
            unsafe {
                // Force alpha = 1.0 across the entire texture so letterbox/OSD areas never turn transparent.
                (self.gl.bind_framebuffer)(GL_FRAMEBUFFER, slot.gl_fbo);
                (self.gl.disable)(GL_SCISSOR_TEST);
                (self.gl.color_mask)(0, 0, 0, 1);
                (self.gl.clear_color)(0.0, 0.0, 0.0, 1.0);
                (self.gl.clear)(GL_COLOR_BUFFER_BIT);
                (self.gl.color_mask)(1, 1, 1, 1);

                let now = Instant::now();
                if sample_enabled && self.sample_fbo != 0 && self.sample_throttle.due(now) {
                    // Reset pixel-pack and sRGB state so a stale libmpv PBO or pack stride
                    // cannot treat `buf.as_mut_ptr()` as a GPU offset or corrupt sample pixels.
                    if let Some(bind_buffer) = self.gl.bind_buffer {
                        bind_buffer(GL_PIXEL_PACK_BUFFER, 0);
                    }
                    (self.gl.pixel_store_i)(GL_PACK_ALIGNMENT, 4);
                    (self.gl.pixel_store_i)(GL_PACK_ROW_LENGTH, 0);
                    (self.gl.pixel_store_i)(GL_PACK_SKIP_ROWS, 0);
                    (self.gl.pixel_store_i)(GL_PACK_SKIP_PIXELS, 0);
                    (self.gl.disable)(GL_FRAMEBUFFER_SRGB);

                    (self.gl.bind_framebuffer)(GL_READ_FRAMEBUFFER, slot.gl_fbo);
                    (self.gl.bind_framebuffer)(GL_DRAW_FRAMEBUFFER, self.sample_fbo);
                    (self.gl.blit_framebuffer)(
                        0,
                        0,
                        w as i32,
                        h as i32,
                        0,
                        0,
                        SAMPLE_W as i32,
                        SAMPLE_H as i32,
                        GL_COLOR_BUFFER_BIT,
                        GL_LINEAR as u32,
                    );
                    (self.gl.bind_framebuffer)(GL_READ_FRAMEBUFFER, self.sample_fbo);
                    let mut buf = vec![0u8; SAMPLE_BYTES];
                    (self.gl.read_pixels)(
                        0,
                        0,
                        SAMPLE_W as i32,
                        SAMPLE_H as i32,
                        GL_BGRA,
                        GL_UNSIGNED_BYTE,
                        buf.as_mut_ptr().cast(),
                    );
                    sample = Some(buf);
                    self.sample_throttle.mark(now);
                }

                (self.gl.bind_framebuffer)(GL_FRAMEBUFFER, 0);
                // Ensure OpenGL writes reach the shared DXGI surface before GPUI samples it.
                (self.gl.finish)();
            }
        }

        // SAFETY: Always unlock the previously locked `dx_obj` before returning or propagating error.
        let unlocked =
            unsafe { (self.gl.wgl_dx_unlock_objects_nv)(self.dx_device, 1, &mut dx_obj) };
        render_res?;
        if unlocked == 0 {
            return Err(anyhow!("wglDXUnlockObjectsNV failed"));
        }

        self.next_slot = (idx + 1) % SLOT_COUNT;
        Ok(RenderedSharedFrame {
            image_id: slot.image_id,
            shared_handle: slot.shared_handle,
            width: w,
            height: h,
            retired_ids,
            sample,
        })
    }

    /// Collects every live and retired `ImageId` so `Player` can evict them from `DirectXAtlas`
    /// during runtime software fallback.
    pub(crate) fn drain_all_live_ids(&mut self) -> Vec<usize> {
        let mut ids = Vec::new();
        for slot in self.slots.iter().flatten() {
            ids.push(slot.image_id.0);
        }
        for (_, id, _) in &self.retired {
            ids.push(*id);
        }
        ids
    }
}

impl Drop for InteropContext {
    fn drop(&mut self) {
        let _ = self.gl_window.make_current();
        for slot in self.slots.iter_mut() {
            if let Some(s) = slot.take() {
                destroy_slot_gl(&self.gl, self.dx_device, &s);
            }
        }
        // SAFETY: WGL context is current; deletes optional sample FBO and texture if created.
        unsafe {
            if self.sample_fbo != 0 {
                (self.gl.delete_framebuffers)(1, &self.sample_fbo);
                self.sample_fbo = 0;
            }
            if self.sample_tex != 0 {
                (self.gl.delete_textures)(1, &self.sample_tex);
                self.sample_tex = 0;
            }
            if !self.dx_device.is_null() {
                let _ = (self.gl.wgl_dx_close_device_nv)(self.dx_device);
                self.dx_device = std::ptr::null_mut();
            }
        }
        self.retired.clear();
    }
}

fn create_sample_fbo(gl: &GlFns) -> (u32, u32) {
    let mut fbo = 0u32;
    let mut tex = 0u32;
    // SAFETY: WGL context is current on this thread; creates a 64x36 RGBA8 offscreen FBO.
    let status = unsafe {
        (gl.gen_textures)(1, &mut tex);
        (gl.bind_texture)(GL_TEXTURE_2D, tex);
        (gl.tex_parameteri)(GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER, GL_LINEAR);
        (gl.tex_parameteri)(GL_TEXTURE_2D, GL_TEXTURE_MAG_FILTER, GL_LINEAR);
        (gl.tex_image_2d)(
            GL_TEXTURE_2D,
            0,
            GL_RGBA8,
            SAMPLE_W as i32,
            SAMPLE_H as i32,
            0,
            GL_RGBA,
            GL_UNSIGNED_BYTE,
            std::ptr::null(),
        );
        (gl.gen_framebuffers)(1, &mut fbo);
        (gl.bind_framebuffer)(GL_FRAMEBUFFER, fbo);
        (gl.framebuffer_texture_2d)(GL_FRAMEBUFFER, GL_COLOR_ATTACHMENT0, GL_TEXTURE_2D, tex, 0);
        let status = (gl.check_framebuffer_status)(GL_FRAMEBUFFER);
        (gl.bind_framebuffer)(GL_FRAMEBUFFER, 0);
        (gl.bind_texture)(GL_TEXTURE_2D, 0);
        status
    };
    if status != GL_FRAMEBUFFER_COMPLETE {
        // SAFETY: Cleans up incomplete FBO/texture; sampling is optional.
        unsafe {
            if fbo != 0 {
                (gl.delete_framebuffers)(1, &fbo);
            }
            if tex != 0 {
                (gl.delete_textures)(1, &tex);
            }
        }
        return (0, 0);
    }
    (fbo, tex)
}

fn create_slot(
    d3d_device: &ID3D11Device,
    gl: &GlFns,
    dx_device: *mut c_void,
    w: u32,
    h: u32,
) -> Result<SharedSlot> {
    let desc = D3D11_TEXTURE2D_DESC {
        Width: w,
        Height: h,
        MipLevels: 1,
        ArraySize: 1,
        Format: DXGI_FORMAT_B8G8R8A8_UNORM,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Usage: D3D11_USAGE_DEFAULT,
        BindFlags: (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32,
        CPUAccessFlags: 0,
        MiscFlags: D3D11_RESOURCE_MISC_SHARED.0 as u32,
    };
    let mut d3d_tex: Option<ID3D11Texture2D> = None;
    // SAFETY: `desc` is valid and `d3d_tex` is a stack Option output pointer.
    unsafe {
        d3d_device.CreateTexture2D(&desc, None, Some(&mut d3d_tex))?;
    }
    let d3d_tex = d3d_tex.ok_or_else(|| anyhow!("CreateTexture2D returned null texture"))?;
    let dxgi_res = d3d_tex.cast::<IDXGIResource>()?;
    // SAFETY: `d3d_tex` was created with `D3D11_RESOURCE_MISC_SHARED`.
    let handle = unsafe { dxgi_res.GetSharedHandle()? };
    if handle.0.is_null() {
        return Err(anyhow!("GetSharedHandle returned null handle"));
    }

    let mut gl_tex = 0u32;
    // SAFETY: WGL context is current; allocates a GL texture name for DX interop registration.
    unsafe {
        (gl.gen_textures)(1, &mut gl_tex);
        (gl.bind_texture)(GL_TEXTURE_2D, gl_tex);
        (gl.tex_parameteri)(GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER, GL_LINEAR);
        (gl.tex_parameteri)(GL_TEXTURE_2D, GL_TEXTURE_MAG_FILTER, GL_LINEAR);
        (gl.bind_texture)(GL_TEXTURE_2D, 0);
    }
    if gl_tex == 0 {
        return Err(anyhow!("glGenTextures returned 0"));
    }

    // SAFETY: `dx_device`, `d3d_tex`, and `gl_tex` are valid and WGL context is current.
    let mut dx_obj = unsafe {
        (gl.wgl_dx_register_object_nv)(
            dx_device,
            d3d_tex.as_raw(),
            gl_tex,
            GL_TEXTURE_2D,
            WGL_ACCESS_READ_WRITE_NV,
        )
    };
    if dx_obj.is_null() {
        // SAFETY: Deletes unregistered GL texture name on failure.
        unsafe {
            (gl.delete_textures)(1, &gl_tex);
        }
        return Err(anyhow!("wglDXRegisterObjectNV failed"));
    }

    let mut gl_fbo = 0u32;
    // SAFETY: WGL context is current; creates an FBO for attaching the registered texture.
    unsafe {
        (gl.gen_framebuffers)(1, &mut gl_fbo);
    }
    if gl_fbo == 0 {
        // SAFETY: Unregisters DX object and deletes GL texture on failure.
        unsafe {
            let _ = (gl.wgl_dx_unregister_object_nv)(dx_device, dx_obj);
            (gl.delete_textures)(1, &gl_tex);
        }
        return Err(anyhow!("glGenFramebuffers returned 0"));
    }

    // SAFETY: `WGL_NV_DX_interop` requires locking before attaching to an FBO and checking completeness.
    if unsafe { (gl.wgl_dx_lock_objects_nv)(dx_device, 1, &mut dx_obj) } == 0 {
        // SAFETY: Cleans up FBO, interop registration, and GL texture on lock failure.
        unsafe {
            (gl.delete_framebuffers)(1, &gl_fbo);
            let _ = (gl.wgl_dx_unregister_object_nv)(dx_device, dx_obj);
            (gl.delete_textures)(1, &gl_tex);
        }
        return Err(anyhow!("wglDXLockObjectsNV failed during slot creation"));
    }

    // SAFETY: Texture is locked and WGL context is current.
    let status = unsafe {
        (gl.bind_framebuffer)(GL_FRAMEBUFFER, gl_fbo);
        (gl.framebuffer_texture_2d)(GL_FRAMEBUFFER, GL_COLOR_ATTACHMENT0, GL_TEXTURE_2D, gl_tex, 0);
        let status = (gl.check_framebuffer_status)(GL_FRAMEBUFFER);
        (gl.bind_framebuffer)(GL_FRAMEBUFFER, 0);
        let _ = (gl.wgl_dx_unlock_objects_nv)(dx_device, 1, &mut dx_obj);
        status
    };

    if status != GL_FRAMEBUFFER_COMPLETE {
        // SAFETY: Cleans up incomplete FBO, interop registration, and GL texture.
        unsafe {
            (gl.delete_framebuffers)(1, &gl_fbo);
            let _ = (gl.wgl_dx_unregister_object_nv)(dx_device, dx_obj);
            (gl.delete_textures)(1, &gl_tex);
        }
        return Err(anyhow!("interop FBO incomplete: 0x{status:x}"));
    }

    Ok(SharedSlot {
        d3d_tex,
        shared_handle: handle.0 as usize,
        gl_tex,
        gl_fbo,
        dx_obj,
        image_id: next_external_image_id(),
        width: w,
        height: h,
    })
}

fn destroy_slot_gl(gl: &GlFns, dx_device: *mut c_void, slot: &SharedSlot) {
    // SAFETY: Runs on the render thread while the WGL context is current and `dx_device` is open.
    unsafe {
        if !dx_device.is_null() && !slot.dx_obj.is_null() {
            let _ = (gl.wgl_dx_unregister_object_nv)(dx_device, slot.dx_obj);
        }
        if slot.gl_fbo != 0 {
            (gl.delete_framebuffers)(1, &slot.gl_fbo);
        }
        if slot.gl_tex != 0 {
            (gl.delete_textures)(1, &slot.gl_tex);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn force_sw_render_env_parsing() {
        assert!(!force_sw_render_value(None));
        assert!(!force_sw_render_value(Some("")));
        assert!(!force_sw_render_value(Some("0")));
        assert!(!force_sw_render_value(Some("false")));
        assert!(force_sw_render_value(Some("1")));
        assert!(force_sw_render_value(Some("true")));
        assert!(force_sw_render_value(Some("TRUE")));
    }

    #[test]
    fn slot_dimensions_stride_and_alignment() {
        assert_eq!(normalize_render_size(0, 0), (16, 16));
        assert_eq!(normalize_render_size(1920, 1080), (1920, 1080));
        assert_eq!(normalize_render_size(7680, 4320), (3840, 2160));
        assert_eq!(slot_buffer_bytes(1920, 1080), Some(1920 * 1080 * 4));
        assert_eq!(slot_buffer_bytes(u32::MAX, u32::MAX), None);
        assert_eq!(SAMPLE_BYTES, 9_216);
        assert_eq!(sample_stride_bytes(), 256);
        assert_eq!(sample_stride_bytes() % 64, 0);
    }

    #[test]
    fn pick_slot_index_cycles_round_robin_and_avoids_busy_slots() {
        // Sequential playback with `queued_id == 0` must cycle through all 3 slots (`0 -> 1 -> 2 -> 0`).
        let mut slot_ids = [0usize; SLOT_COUNT];
        let mut next_slot = 0usize;
        let mut displayed_id = 0usize;
        let mut picked = Vec::new();
        for frame in 1..=6 {
            let idx = pick_slot_index(slot_ids, next_slot, displayed_id, 0);
            picked.push(idx);
            let id = frame * 10;
            slot_ids[idx] = id;
            displayed_id = id;
            next_slot = (idx + 1) % SLOT_COUNT;
        }
        assert_eq!(picked, vec![0, 1, 2, 0, 1, 2]);

        // Must still skip both `displayed_id` and `queued_id` even when `next_slot` points at one.
        assert_eq!(pick_slot_index([10, 20, 30], 0, 10, 20), 2);
        assert_eq!(pick_slot_index([10, 20, 30], 1, 20, 30), 0);
        assert_eq!(pick_slot_index([10, 20, 30], 2, 10, 30), 1);
    }

    #[test]
    fn sample_throttle_enforces_interval() {
        let mut throttle = SampleThrottle::new(SAMPLE_INTERVAL);
        let t0 = Instant::now();
        assert!(throttle.due(t0));
        throttle.mark(t0);
        assert!(!throttle.due(t0 + Duration::from_millis(899)));
        assert!(throttle.due(t0 + Duration::from_millis(900)));
    }

    #[test]
    fn gl_proc_sentinel_values_are_rejected() {
        assert!(!is_valid_gl_proc(std::ptr::null_mut()));
        assert!(!is_valid_gl_proc(1usize as *mut c_void));
        assert!(!is_valid_gl_proc(2usize as *mut c_void));
        assert!(!is_valid_gl_proc(3usize as *mut c_void));
        assert!(!is_valid_gl_proc(usize::MAX as *mut c_void));
        assert!(is_valid_gl_proc(0x1234_5678usize as *mut c_void));
    }
}

