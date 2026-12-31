//! Minimal dynamic binding to libmpv (client API + OpenGL/software render API).
//! libmpv-2.dll is loaded at runtime so no import library is required.
#![allow(non_camel_case_types)]
use anyhow::{Result, anyhow};
use libloading::Library;
use parking_lot::{Condvar, Mutex};
use std::error::Error;
use std::ffi::{CStr, CString, c_char, c_int, c_ulong, c_void};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering};
#[cfg(windows)]
use std::sync::atomic::AtomicUsize;

type mpv_handle = c_void;
type mpv_render_context = c_void;

#[repr(C)]
struct mpv_render_param {
    kind: c_int,
    data: *mut c_void,
}

#[repr(C)]
struct mpv_event {
    event_id: c_int,
    error: c_int,
    reply_userdata: u64,
    data: *mut c_void,
}

#[repr(C)]
struct mpv_event_property {
    name: *const c_char,
    format: c_int,
    data: *mut c_void,
}

#[repr(C)]
struct mpv_event_end_file {
    reason: c_int,
    error: c_int,
}

const MPV_FORMAT_STRING: c_int = 1;
const MPV_FORMAT_FLAG: c_int = 3;
const MPV_FORMAT_INT64: c_int = 4;
const MPV_FORMAT_DOUBLE: c_int = 5;
const MPV_FORMAT_NODE: c_int = 6;
const MPV_FORMAT_NODE_ARRAY: c_int = 7;
const MPV_FORMAT_NODE_MAP: c_int = 8;

#[repr(C)]
struct Node {
    value: NodeValue,
    format: c_int,
}

#[repr(C)]
union NodeValue {
    number: f64,
    integer: i64,
    list: *const NodeList,
}

#[repr(C)]
struct NodeList {
    num: c_int,
    values: *const Node,
    keys: *const *const c_char,
}

impl Node {
    // All nodes and strings in an observed property belong to the current
    // mpv event and are consumed before the next call to mpv_wait_event.
    unsafe fn entries(&self, format: c_int) -> Option<(&NodeList, &[Node])> {
        if self.format != format { return None }
        let list = unsafe { self.value.list.as_ref()? };
        let values = if list.num <= 0 { &[] } else {
            unsafe { std::slice::from_raw_parts(list.values, list.num as usize) }
        };
        Some((list, values))
    }

    unsafe fn field(&self, key: &[u8]) -> Option<&Node> {
        let (list, values) = unsafe { self.entries(MPV_FORMAT_NODE_MAP)? };
        values.iter().enumerate().find_map(|(i, value)| {
            let name = unsafe { CStr::from_ptr(*list.keys.add(i)) };
            (name.to_bytes() == key).then_some(value)
        })
    }

    fn number(&self) -> Option<f64> {
        (self.format == MPV_FORMAT_DOUBLE).then_some(unsafe { self.value.number })
    }

    unsafe fn cache_state(&self) -> Option<PropValue> {
        let ranges = unsafe { self.field(b"seekable-ranges")? };
        let (_, ranges) = unsafe { ranges.entries(MPV_FORMAT_NODE_ARRAY)? };
        let ranges = ranges.iter().filter_map(|entry| {
            let start = unsafe { entry.field(b"start")? }.number()?;
            let end = unsafe { entry.field(b"end")? }.number()?;
            (start.is_finite() && end.is_finite() && end > start).then_some((start, end))
        }).collect();
        let disk_bytes = unsafe { self.field(b"file-cache-bytes") }
            .filter(|n| n.format == MPV_FORMAT_INT64)
            .and_then(|n| u64::try_from(unsafe { n.value.integer }).ok())
            .unwrap_or(0);
        Some(PropValue::Cache { ranges, disk_bytes })
    }
}

const EV_SHUTDOWN: c_int = 1;
const EV_END_FILE: c_int = 7;
const EV_FILE_LOADED: c_int = 8;
const EV_PROPERTY_CHANGE: c_int = 22;
const EV_PLAYBACK_RESTART: c_int = 21;

const RP_API_TYPE: c_int = 1;
#[cfg(windows)]
const RP_OPENGL_INIT_PARAMS: c_int = 2;
#[cfg(windows)]
const RP_OPENGL_FBO: c_int = 3;
#[cfg(windows)]
const RP_FLIP_Y: c_int = 4;
const RP_NEXT_FRAME_INFO: c_int = 11;
const RP_BLOCK_FOR_TARGET_TIME: c_int = 12;
const RP_SW_SIZE: c_int = 17;
const RP_SW_FORMAT: c_int = 18;
const RP_SW_STRIDE: c_int = 19;
const RP_SW_POINTER: c_int = 20;
const RENDER_UPDATE_FRAME: u64 = 1;
const FRAME_PRESENT: u64 = 1;
const FRAME_REDRAW: u64 = 2;
const FRAME_REPEAT: u64 = 4;

#[cfg(windows)]
#[repr(C)]
struct mpv_opengl_init_params {
    get_proc_address: Option<unsafe extern "C" fn(*mut c_void, *const c_char) -> *mut c_void>,
    get_proc_address_ctx: *mut c_void,
}

#[cfg(windows)]
#[repr(C)]
struct mpv_opengl_fbo {
    fbo: c_int,
    w: c_int,
    h: c_int,
    internal_format: c_int,
}

#[repr(C)]
#[derive(Default)]
struct RenderFrameInfo {
    flags: u64,
    target_time: i64,
}

struct Fns {
    create: unsafe extern "C" fn() -> *mut mpv_handle,
    initialize: unsafe extern "C" fn(*mut mpv_handle) -> c_int,
    terminate_destroy: unsafe extern "C" fn(*mut mpv_handle),
    set_option_string: unsafe extern "C" fn(*mut mpv_handle, *const c_char, *const c_char) -> c_int,
    set_property_async: unsafe extern "C" fn(*mut mpv_handle, u64, *const c_char, c_int, *mut c_void) -> c_int,
    get_property: unsafe extern "C" fn(*mut mpv_handle, *const c_char, c_int, *mut c_void) -> c_int,
    command: unsafe extern "C" fn(*mut mpv_handle, *mut *const c_char) -> c_int,
    command_async: unsafe extern "C" fn(*mut mpv_handle, u64, *mut *const c_char) -> c_int,
    observe_property: unsafe extern "C" fn(*mut mpv_handle, u64, *const c_char, c_int) -> c_int,
    wait_event: unsafe extern "C" fn(*mut mpv_handle, f64) -> *mut mpv_event,
    free: unsafe extern "C" fn(*mut c_void),
    error_string: unsafe extern "C" fn(c_int) -> *const c_char,
    rc_create: unsafe extern "C" fn(*mut *mut mpv_render_context, *mut mpv_handle, *mut mpv_render_param) -> c_int,
    rc_set_update_callback:
        unsafe extern "C" fn(*mut mpv_render_context, Option<unsafe extern "C" fn(*mut c_void)>, *mut c_void),
    rc_update: unsafe extern "C" fn(*mut mpv_render_context) -> u64,
    rc_get_info: unsafe extern "C" fn(*mut mpv_render_context, mpv_render_param) -> c_int,
    rc_render: unsafe extern "C" fn(*mut mpv_render_context, *mut mpv_render_param) -> c_int,
    rc_report_swap: Option<unsafe extern "C" fn(*mut mpv_render_context)>,
    rc_free: unsafe extern "C" fn(*mut mpv_render_context),
    client_api_version: unsafe extern "C" fn() -> c_ulong,
}

#[cfg(windows)]
const LIBRARY_NAMES: &[&str] = &["libmpv-2.dll", "mpv-2.dll"];
#[cfg(not(windows))]
const LIBRARY_NAMES: &[&str] = &["libmpv.so.2", "libmpv.so.1", "libmpv.so"];

#[cfg(windows)]
pub(super) const MISSING_WINDOWS_MPV: &str =
    "libmpv-2.dll is missing. Extract the entire Windows ZIP before opening tinytube.exe, or use the Windows installer.";

/// Linux lookup order for libmpv.
///
/// A distro's own `libmpv.so.2` (mpv ≥ 0.35) is tried before a bundled
/// `libmpv.so.1` (mpv 0.34, FFmpeg 4.4): seeking past the demuxer cache of
/// an HLS fMP4 stream corrupts VP9 packets there and playback freezes
/// forever (issue #178). No system libmpv.so.2 is worse than that, and
/// current distro builds (FFmpeg 9-era) seek these streams correctly — as
/// does the stack the Linux workflow now bundles. A bundled `libmpv.so.2`
/// still comes first, though: it ships with this build and is the one it
/// was tested against. The bundled `.so.1` is only a fallback, for systems
/// where no libmpv is installed at all.
#[cfg(target_os = "linux")]
fn linux_candidates(exe_dir: Option<&std::path::Path>) -> Vec<PathBuf> {
    // the AppImage carries its own libmpv in usr/lib, next to usr/bin
    let bundled = |name: &str| {
        exe_dir
            .map(|d| d.join("../lib").join(name))
            .filter(|p| p.is_file())
    };
    let [so2, so1, bare] = LIBRARY_NAMES else {
        unreachable!()
    };
    let mut c = Vec::new();
    if let Some(p) = bundled(so2) {
        c.push(p);
    }
    c.push(PathBuf::from(so2));
    if let Some(p) = bundled(so1) {
        c.push(p);
    }
    c.push(PathBuf::from(so1));
    c.push(PathBuf::from(bare));
    c
}

fn lib() -> Result<&'static (Library, Fns)> {
    static LIB: std::sync::OnceLock<Result<(Library, Fns), String>> = std::sync::OnceLock::new();
    LIB.get_or_init(|| {
        #[cfg(any(windows, target_os = "linux"))]
        let exe_dir = std::env::current_exe()
            .ok()
            .and_then(|e| e.parent().map(|d| d.to_path_buf()));
        // Linux fixes the whole order up front, plain names included.
        #[cfg(target_os = "linux")]
        let candidates = linux_candidates(exe_dir.as_deref());
        #[cfg(not(target_os = "linux"))]
        let mut candidates = Vec::new();
        #[cfg(windows)]
        {
            if let Some(d) = &exe_dir {
                candidates.extend(LIBRARY_NAMES.iter().map(|name| d.join(name)));
            }
            candidates.push(PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/third_party/mpv/libmpv-2.dll")));
            // Explicit trusted system/install directories only — never bare relative names
            // (which would search CWD and risk DLL hijacking when launched from e.g. Downloads).
            if let Some(sys_root) = std::env::var_os("SystemRoot") {
                let sys32 = PathBuf::from(sys_root).join("System32");
                candidates.extend(LIBRARY_NAMES.iter().map(|name| sys32.join(name)));
            }
            if let Some(pf) = std::env::var_os("ProgramFiles") {
                let mpv_dir = PathBuf::from(pf).join("mpv");
                candidates.extend(LIBRARY_NAMES.iter().map(|name| mpv_dir.join(name)));
            }
        }
        #[cfg(not(any(target_os = "linux", windows)))]
        candidates.extend(LIBRARY_NAMES.iter().map(PathBuf::from));
        open_library(candidates)
    })
    .as_ref()
    .map_err(|e| anyhow!("{e}"))
}

fn open_library(candidates: impl IntoIterator<Item = PathBuf>) -> Result<(Library, Fns), String> {
    unsafe {
        let mut last_err = String::from("libmpv not found");
        // the error from a copy that is there but won't load says more than
        // "not found" from the names tried after it
        let mut first_real_err: Option<String> = None;
        for c in candidates {
            match Library::new(&c) {
                Ok(l) => {
                    macro_rules! sym {
                        ($n:literal) => {
                            *l.get(concat!($n, "\0").as_bytes()).map_err(|e| e.to_string())?
                        };
                    }
                    let fns = Fns {
                        create: sym!("mpv_create"),
                        initialize: sym!("mpv_initialize"),
                        terminate_destroy: sym!("mpv_terminate_destroy"),
                        set_option_string: sym!("mpv_set_option_string"),
                        set_property_async: sym!("mpv_set_property_async"),
                        get_property: sym!("mpv_get_property"),
                        command: sym!("mpv_command"),
                        command_async: sym!("mpv_command_async"),
                        observe_property: sym!("mpv_observe_property"),
                        wait_event: sym!("mpv_wait_event"),
                        free: sym!("mpv_free"),
                        error_string: sym!("mpv_error_string"),
                        rc_create: sym!("mpv_render_context_create"),
                        rc_set_update_callback: sym!("mpv_render_context_set_update_callback"),
                        rc_update: sym!("mpv_render_context_update"),
                        rc_get_info: sym!("mpv_render_context_get_info"),
                        rc_render: sym!("mpv_render_context_render"),
                        rc_report_swap: l
                            .get::<unsafe extern "C" fn(*mut mpv_render_context)>(b"mpv_render_context_report_swap\0")
                            .ok()
                            .map(|s| *s),
                        rc_free: sym!("mpv_render_context_free"),
                        client_api_version: sym!("mpv_client_api_version"),
                    };
                    if crate::perf::on() {
                        let v = (fns.client_api_version)();
                        eprintln!("[mpv] loaded {} (client API {}.{})", c.display(), v >> 16, v & 0xffff);
                    }
                    return Ok((l, fns));
                }
                Err(e) => {
                    last_err = match e.source() {
                        Some(source) => format!("{} ({e}, {source})", c.display()),
                        None => format!("{} ({e})", c.display()),
                    };
                    if first_real_err.is_none() && c.is_absolute() && c.is_file() {
                        first_real_err = Some(last_err.clone());
                    }
                }
            }
        }
        #[cfg(windows)]
        if first_real_err.is_none() {
            return Err(MISSING_WINDOWS_MPV.into());
        }
        Err(first_real_err.unwrap_or(last_err))
    }
}

#[cfg(all(test, windows))]
mod windows_loader_tests {
    use super::{MISSING_WINDOWS_MPV, Mpv, available, open_library};
    use std::path::Path;

    #[test]
    fn missing_dll_explains_how_to_open_the_portable_app() {
        let path = crate::store::data_dir().join("missing-test-engine").join("libmpv-2.dll");
        let error = open_library([path]).err().expect("missing playback library");
        assert_eq!(error, MISSING_WINDOWS_MPV);
    }

    #[test]
    fn existing_dll_keeps_the_windows_loader_error() {
        let path = crate::store::data_dir().join("invalid-test-engine.dll");
        std::fs::write(&path, b"invalid DLL").unwrap();
        let error = open_library([path.clone()]).err().expect("invalid playback library");
        assert!(error.contains(&*path.to_string_lossy()));
        assert!(error.contains("193"), "{error}");
    }

    #[test]
    fn new_sw_and_force_sw_render_use_software_backend() {
        let dll = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/third_party/mpv/libmpv-2.dll"));
        if !dll.is_file() {
            eprintln!("skipping software backend test: {} not present", dll.display());
            return;
        }
        let opts = [
            ("vo", "libmpv"),
            ("hwdec", "auto-copy"),
            ("terminal", "no"),
            ("idle", "yes"),
            ("ytdl", "no"),
            ("osc", "no"),
        ];
        let mpv = Mpv::new_sw(&opts, |_| {}).expect("Mpv::new_sw should succeed");
        assert_eq!(mpv.render_backend(), super::RenderBackend::Software);
        assert_eq!(mpv.preferred_hwdec(true), "auto-copy");
        assert_eq!(mpv.preferred_hwdec(false), "no");
        drop(mpv);

        // Also test the forced software render flag path through `Mpv::new`.
        struct EnvGuard(&'static str);
        impl Drop for EnvGuard {
            fn drop(&mut self) {
                // SAFETY: Restores process env after the test scope exits (even on panic).
                unsafe { std::env::remove_var(self.0) };
            }
        }
        // SAFETY: Test-only env check scoped before spawning `Mpv` and restored by `EnvGuard`.
        unsafe { std::env::set_var("TINYTUBE_FORCE_SW_RENDER", "1") };
        let _guard = EnvGuard("TINYTUBE_FORCE_SW_RENDER");
        let mpv_forced =
            Mpv::new(&opts, |_| {}).expect("Mpv::new with TINYTUBE_FORCE_SW_RENDER=1 should succeed");
        assert_eq!(mpv_forced.render_backend(), super::RenderBackend::Software);
        drop(mpv_forced);
    }

    #[test]
    fn bundled_minimal_libmpv_loads_without_vulkan_and_initializes_options() {
        let dll = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/third_party/mpv/libmpv-2.dll"));
        if !dll.is_file() {
            eprintln!("skipping minimal libmpv integration test: {} not present", dll.display());
            return;
        }
        assert!(available(), "bundled libmpv-2.dll failed to load");

        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn GetModuleHandleW(lp_module_name: *const u16) -> isize;
        }
        let vk_name: Vec<u16> = "vulkan-1.dll\0".encode_utf16().collect();
        // SAFETY: vk_name is NUL-terminated UTF-16 valid for the duration of the call.
        let vk_handle = unsafe { GetModuleHandleW(vk_name.as_ptr()) };
        assert_eq!(vk_handle, 0, "vulkan-1.dll must not be loaded by minimal libmpv-2.dll");

        let opts = [
            ("vo", "libmpv"),
            ("vid", "auto"),
            ("hwdec", "auto-copy"),
            ("audio-client-name", "TinyTube"),
            ("audio-device", "auto"),
            ("audio-fallback-to-null", "yes"),
            ("audio-pitch-correction", "yes"),
            ("sws-scaler", "fast-bilinear"),
            ("sws-allow-zimg", "no"),
            ("sws-fast", "yes"),
            ("af", "equalizer=f=60:width_type=o:w=1.5:g=6,equalizer=f=150:width_type=o:w=1.5:g=4,volume=-2.00dB"),
            ("terminal", "no"),
            ("idle", "yes"),
            ("ytdl", "no"),
            ("osc", "no"),
        ];
        let mpv = Mpv::new(&opts, |_| {}).expect("Mpv::new should succeed with TinyTube options");
        let version = mpv.get_string("mpv-version").expect("mpv-version should be readable");
        assert!(!version.is_empty(), "mpv-version should not be empty");
        drop(mpv);
    }
}

#[cfg(all(test, target_os = "linux"))]
mod linux_loader_tests {
    use super::linux_candidates;
    use std::path::{Path, PathBuf};

    fn scratch(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("tinytube-mpv-{name}"));
        let _ = std::fs::remove_dir_all(&d);
        // "bin" must exist: is_file() follows bin/../lib, and .. needs the real parent
        std::fs::create_dir_all(d.join("bin")).unwrap();
        std::fs::create_dir_all(d.join("lib")).unwrap();
        d
    }

    fn bundled(dir: &Path, name: &str) {
        std::fs::write(dir.join("lib").join(name), b"").unwrap();
    }

    fn pos(candidates: &[PathBuf], name: &str) -> usize {
        candidates.iter().position(|p| p.file_name().is_some_and(|n| n.to_str() == Some(name)))
            .unwrap_or_else(|| panic!("{name} missing: {candidates:?}"))
    }

    /// The 0.7.x AppImage bundles mpv 0.34 / FFmpeg 4.4, whose HLS demuxer
    /// freezes playback on fMP4 seeks (#178): the system's libmpv.so.2 must
    /// be tried before that bundled .so.1.
    #[test]
    fn system_libmpv2_beats_a_bundled_libmpv1() {
        let d = scratch("bundled1");
        bundled(&d, "libmpv.so.1");
        let c = linux_candidates(Some(&d.join("bin")));
        assert!(pos(&c, "libmpv.so.2") < pos(&c, "libmpv.so.1"), "{c:?}");
        // the .so.1 left in the list is the bundled copy, not the system's
        assert!(c.iter().any(|p| p.ends_with("lib/libmpv.so.1")), "{c:?}");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_bundled_libmpv2_still_wins_over_the_system_one() {
        let d = scratch("bundled2");
        bundled(&d, "libmpv.so.2");
        bundled(&d, "libmpv.so.1");
        let c = linux_candidates(Some(&d.join("bin")));
        assert!(c[0].ends_with("lib/libmpv.so.2"), "{c:?}");
        assert!(pos(&c, "libmpv.so.2") < pos(&c, "libmpv.so.1"), "{c:?}");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn without_a_bundled_library_the_plain_names_keep_their_order() {
        assert_eq!(
            linux_candidates(None),
            ["libmpv.so.2", "libmpv.so.1", "libmpv.so"].iter().map(PathBuf::from).collect::<Vec<_>>()
        );
    }
}

pub fn available() -> bool {
    lib().is_ok()
}

#[derive(Clone, Debug)]
pub enum MpvEvent {
    FileLoaded,
    PlaybackRestart,
    EndFile { eof: bool, error: Option<String> },
    Prop(&'static str, PropValue),
    Frame,
    Shutdown,
}

#[derive(Clone, Debug)]
pub enum PropValue {
    Double(f64),
    Flag(bool),
    /// A string property (for example `hwdec-current`). Nothing reads it yet,
    /// but the event is kept instead of being silently dropped.
    #[allow(dead_code)]
    Str(String),
    Cache { ranges: Vec<(f64, f64)>, disk_bytes: u64 },
}

const OBSERVED: &[(&str, c_int)] = &[
    ("time-pos", MPV_FORMAT_DOUBLE),
    ("duration", MPV_FORMAT_DOUBLE),
    ("pause", MPV_FORMAT_FLAG),
    ("eof-reached", MPV_FORMAT_FLAG),
    ("paused-for-cache", MPV_FORMAT_FLAG),
    ("seeking", MPV_FORMAT_FLAG),
    ("demuxer-cache-time", MPV_FORMAT_DOUBLE),
    ("demuxer-cache-state", MPV_FORMAT_NODE),
    ("speed", MPV_FORMAT_DOUBLE),
    ("volume", MPV_FORMAT_DOUBLE),
    ("mute", MPV_FORMAT_FLAG),
    ("dwidth", MPV_FORMAT_DOUBLE),
    ("dheight", MPV_FORMAT_DOUBLE),
    ("video-params/rotate", MPV_FORMAT_DOUBLE),
    ("container-fps", MPV_FORMAT_DOUBLE),
    ("core-idle", MPV_FORMAT_FLAG),
    ("sub-text", MPV_FORMAT_STRING),
    ("audio-device-list", MPV_FORMAT_STRING),
    ("current-ao", MPV_FORMAT_STRING),
];

#[cfg(windows)]
fn set_playback_awake(playing: bool) {
    const ES_CONTINUOUS: u32 = 0x8000_0000;
    const ES_SYSTEM_REQUIRED: u32 = 0x0000_0001;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn SetThreadExecutionState(flags: u32) -> u32;
    }

    let flags = ES_CONTINUOUS | if playing { ES_SYSTEM_REQUIRED } else { 0 };
    unsafe { SetThreadExecutionState(flags) };
}

struct Handle(*mut mpv_handle);
unsafe impl Send for Handle {}
unsafe impl Sync for Handle {}

struct RenderCtx(*mut mpv_render_context);
unsafe impl Send for RenderCtx {}

/// Active video rendering backend for an [`Mpv`] instance.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RenderBackend {
    #[cfg(windows)]
    D3d11Interop,
    Software,
}

impl RenderBackend {
    pub fn label(self) -> &'static str {
        match self {
            #[cfg(windows)]
            Self::D3d11Interop => "D3D11 Zero-Copy",
            Self::Software => "Software",
        }
    }
}

const BACKEND_SOFTWARE: u8 = 0;
#[cfg(windows)]
const BACKEND_D3D11_INTEROP: u8 = 1;

/// Downsampled BGRA sample (`64x36`, 9,216 bytes) produced off the UI hot path
/// for Ambient Mode and Auto-crop detection on zero-copy frames.
pub struct FrameSample {
    pub width: u32,
    pub height: u32,
    pub data: Vec<u8>,
}

/// Backing storage for a rendered video frame.
pub enum FrameBuffer {
    Software(Vec<u8>),
    #[cfg(windows)]
    SharedD3d11 {
        image_id: gpui_kit::ImageId,
        shared_handle: usize,
        retired_ids: Vec<usize>,
    },
}

/// A rendered video frame (BGRA, alpha forced to 255).
pub struct VideoFrame {
    pub width: u32,
    pub height: u32,
    pub buffer: FrameBuffer,
    pub picture_serial: u64,
    pub sample: Option<FrameSample>,
}

struct RenderShared {
    wake: Mutex<bool>,
    cv: Condvar,
    target: Mutex<(u32, u32)>,
    frame: Mutex<Option<VideoFrame>>,
    presented_frames: AtomicU64,
    stop: AtomicBool,
    force: AtomicBool,
    /// Caps render rate to ~60Hz during high-speed (>1.05x) playback.
    pace_high_speed: AtomicBool,
    backend: AtomicU8,
    sample_enabled: AtomicBool,
    #[cfg(windows)]
    displayed_image_id: AtomicUsize,
    #[cfg(windows)]
    sw_fallback_requested: AtomicBool,
    #[cfg(windows)]
    pending_retired: Mutex<Vec<usize>>,
}

pub struct Mpv {
    h: Arc<Handle>,
    render: Arc<RenderShared>,
    threads: Mutex<Vec<std::thread::JoinHandle<()>>>,
}

unsafe extern "C" fn on_render_update(ctx: *mut c_void) {
    let shared = unsafe { &*(ctx as *const RenderShared) };
    let mut w = shared.wake.lock();
    *w = true;
    shared.cv.notify_one();
}

#[repr(C, align(64))]
#[derive(Clone, Copy)]
struct Block([u8; 64]);

fn create_sw_render_context(f: &Fns, h: *mut mpv_handle) -> Result<*mut mpv_render_context> {
    let api = CString::new("sw").map_err(|e| anyhow!("{e}"))?;
    let mut params = [
        mpv_render_param { kind: RP_API_TYPE, data: api.as_ptr() as *mut c_void },
        mpv_render_param { kind: 0, data: std::ptr::null_mut() },
    ];
    let mut rctx: *mut mpv_render_context = std::ptr::null_mut();
    // SAFETY: `h` is an initialized mpv handle and `params` is NUL-terminated.
    let rc = unsafe { (f.rc_create)(&mut rctx, h, params.as_mut_ptr()) };
    if rc < 0 || rctx.is_null() {
        return Err(anyhow!("software render context: {}", err_str(rc)));
    }
    Ok(rctx)
}

#[cfg(windows)]
fn create_gl_render_context(
    f: &Fns,
    h: *mut mpv_handle,
    interop: &super::d3d11_interop::InteropContext,
) -> Result<*mut mpv_render_context> {
    if !interop.make_current() {
        return Err(anyhow!("wglMakeCurrent failed before mpv OpenGL init"));
    }
    let api = CString::new("opengl").map_err(|e| anyhow!("{e}"))?;
    let mut gl_init = mpv_opengl_init_params {
        get_proc_address: Some(super::d3d11_interop::gl_get_proc_address),
        get_proc_address_ctx: interop.proc_address_ctx(),
    };
    let mut params = [
        mpv_render_param { kind: RP_API_TYPE, data: api.as_ptr() as *mut c_void },
        mpv_render_param {
            kind: RP_OPENGL_INIT_PARAMS,
            data: (&mut gl_init as *mut mpv_opengl_init_params).cast(),
        },
        mpv_render_param { kind: 0, data: std::ptr::null_mut() },
    ];
    let mut rctx: *mut mpv_render_context = std::ptr::null_mut();
    // SAFETY: `h` is initialized, the WGL context is current on this thread, and `params` is terminated.
    let rc = unsafe { (f.rc_create)(&mut rctx, h, params.as_mut_ptr()) };
    if rc < 0 || rctx.is_null() {
        return Err(anyhow!("opengl render context: {}", err_str(rc)));
    }
    Ok(rctx)
}

/// Tears down the failed OpenGL interop context and switches the render thread to `"sw"`.
///
/// # Safety
/// Must be called on the `mpv-render` thread while `handle` is a valid initialized mpv handle
/// and `gl_rc` was created on `interop`'s WGL context.
#[cfg(windows)]
unsafe fn fallback_to_software(
    f: &Fns,
    handle: *mut mpv_handle,
    r: &Arc<RenderShared>,
    interop: super::d3d11_interop::InteropContext,
    gl_rc: RenderCtx,
    hwdec_enabled: bool,
    reason: &str,
) -> Option<RenderCtx> {
    eprintln!("[mpv] falling back to software rendering: {reason}");
    let _ = interop.make_current();
    // SAFETY: Detach callback and destroy GL render context while WGL context is still current.
    unsafe {
        (f.rc_set_update_callback)(gl_rc.0, None, std::ptr::null_mut());
        (f.rc_free)(gl_rc.0);
    }
    let mut interop = interop;
    let mut retired = interop.drain_all_live_ids();
    drop(interop);
    let prev_frame = r.frame.lock().take();
    if let Some(VideoFrame { buffer: FrameBuffer::SharedD3d11 { retired_ids, .. }, .. }) = prev_frame {
        retired.extend(retired_ids);
    }
    if !retired.is_empty() {
        r.pending_retired.lock().extend(retired);
    }
    r.backend.store(BACKEND_SOFTWARE, Ordering::Release);
    match create_sw_render_context(f, handle) {
        Ok(rc_ptr) => {
            // SAFETY: `rc_ptr` is a valid freshly created software render context.
            unsafe {
                (f.rc_set_update_callback)(
                    rc_ptr,
                    Some(on_render_update),
                    Arc::as_ptr(r) as *mut c_void,
                );
                if hwdec_enabled {
                    let n = c"hwdec";
                    let v = c"auto-copy";
                    let mut p: *const c_char = v.as_ptr();
                    (f.set_property_async)(
                        handle,
                        0,
                        n.as_ptr(),
                        MPV_FORMAT_STRING,
                        (&mut p as *mut *const c_char).cast(),
                    );
                }
            }
            r.force.store(true, Ordering::Relaxed);
            Some(RenderCtx(rc_ptr))
        }
        Err(sw_err) => {
            eprintln!("[mpv] software fallback init failed: {sw_err}");
            None
        }
    }
}

impl Mpv {
    /// Creates a player, enabling zero-copy D3D11 interop on Windows when `vo=libmpv`
    /// and `TINYTUBE_FORCE_SW_RENDER` is not set.
    pub fn new(options: &[(&str, &str)], events: impl Fn(MpvEvent) + Send + Sync + 'static) -> Result<Arc<Self>> {
        let uses_libmpv_vo = options.iter().any(|&(k, v)| k == "vo" && v == "libmpv");
        #[cfg(windows)]
        let allow_hw_interop = uses_libmpv_vo && !super::d3d11_interop::force_sw_render();
        #[cfg(not(windows))]
        let allow_hw_interop = {
            let _ = uses_libmpv_vo;
            false
        };
        Self::new_inner(options, allow_hw_interop, events)
    }

    /// Creates a player forced to the software render context (used by lightweight hover previews and tests).
    pub fn new_sw(options: &[(&str, &str)], events: impl Fn(MpvEvent) + Send + Sync + 'static) -> Result<Arc<Self>> {
        Self::new_inner(options, false, events)
    }

    fn new_inner(
        options: &[(&str, &str)],
        allow_hw_interop: bool,
        events: impl Fn(MpvEvent) + Send + Sync + 'static,
    ) -> Result<Arc<Self>> {
        let (_, f) = lib()?;
        let events = Arc::new(events);
        let hwdec_enabled = options
            .iter()
            .find(|&&(k, _)| k == "hwdec")
            .is_some_and(|&(_, v)| v != "no");
        #[cfg(not(windows))]
        let _ = hwdec_enabled;
        unsafe {
            let h = (f.create)();
            if h.is_null() {
                return Err(anyhow!("mpv_create failed"));
            }
            for (k, v) in options {
                let (Ok(k), Ok(v)) = (CString::new(*k), CString::new(*v)) else {
                    (f.terminate_destroy)(h);
                    return Err(anyhow!("invalid NUL byte in mpv option"));
                };
                (f.set_option_string)(h, k.as_ptr(), v.as_ptr());
            }
            let rc = (f.initialize)(h);
            if rc < 0 {
                (f.terminate_destroy)(h);
                return Err(anyhow!("mpv_initialize failed: {}", err_str(rc)));
            }
            for (i, (name, fmt)) in OBSERVED.iter().enumerate() {
                let Ok(n) = CString::new(*name) else {
                    (f.terminate_destroy)(h);
                    return Err(anyhow!("invalid NUL byte in observed property"));
                };
                (f.observe_property)(h, i as u64, n.as_ptr(), *fmt);
            }
            let render = Arc::new(RenderShared {
                wake: Mutex::new(false),
                cv: Condvar::new(),
                target: Mutex::new((640, 360)),
                frame: Mutex::new(None),
                presented_frames: AtomicU64::new(0),
                stop: AtomicBool::new(false),
                force: AtomicBool::new(false),
                pace_high_speed: AtomicBool::new(false),
                backend: AtomicU8::new(BACKEND_SOFTWARE),
                sample_enabled: AtomicBool::new(false),
                #[cfg(windows)]
                displayed_image_id: AtomicUsize::new(0),
                #[cfg(windows)]
                sw_fallback_requested: AtomicBool::new(false),
                #[cfg(windows)]
                pending_retired: Mutex::new(Vec::new()),
            });

            // On non-Windows or explicit SW mode, create the SW render context directly here.
            // On Windows with HW interop enabled, both WGL + OpenGL render context MUST be created
            // on the `mpv-render` thread because WGL contexts are strictly thread-affine.
            let initial_sw_rctx = if allow_hw_interop {
                None
            } else {
                match create_sw_render_context(f, h) {
                    Ok(rc_ptr) => Some(RenderCtx(rc_ptr)),
                    Err(e) => {
                        (f.terminate_destroy)(h);
                        return Err(e);
                    }
                }
            };

            let handle = Arc::new(Handle(h));
            let mpv = Arc::new(Mpv { h: handle.clone(), render: render.clone(), threads: Mutex::new(Vec::new()) });

            // event thread (index 0: `Mpv::drop` sends `quit` and joins this after the render thread)
            let ev_handle = handle.clone();
            let ev_cb = events.clone();
            let t1 = match std::thread::Builder::new().name("mpv-events".into()).spawn(move || {
                let Ok((_, f)) = lib() else { return };
                loop {
                    let e = (f.wait_event)(ev_handle.0, -1.0);
                    if e.is_null() {
                        continue;
                    }
                    let e = &*e;
                    match e.event_id {
                        0 => {}
                        EV_SHUTDOWN => {
                            ev_cb(MpvEvent::Shutdown);
                            break;
                        }
                        EV_FILE_LOADED => ev_cb(MpvEvent::FileLoaded),
                        EV_PLAYBACK_RESTART => ev_cb(MpvEvent::PlaybackRestart),
                        EV_END_FILE => {
                            let d = &*(e.data as *const mpv_event_end_file);
                            // reason: 0 eof, 2 stop, 3 quit, 4 error, 5 redirect
                            ev_cb(MpvEvent::EndFile {
                                eof: d.reason == 0,
                                error: (d.reason == 4).then(|| err_str(d.error)),
                            });
                        }
                        EV_PROPERTY_CHANGE => {
                            let p = &*(e.data as *const mpv_event_property);
                            let idx = e.reply_userdata as usize;
                            if idx < OBSERVED.len() {
                                let name = OBSERVED[idx].0;
                                let val = if p.data.is_null() {
                                    (name == "sub-text").then(|| PropValue::Str(String::new()))
                                } else {
                                    match p.format {
                                        MPV_FORMAT_DOUBLE => Some(PropValue::Double(*(p.data as *const f64))),
                                        MPV_FORMAT_FLAG => Some(PropValue::Flag(*(p.data as *const c_int) != 0)),
                                        MPV_FORMAT_NODE => (&*p.data.cast::<Node>()).cache_state(),
                                        MPV_FORMAT_STRING => {
                                            let s = *(p.data as *const *const c_char);
                                            (!s.is_null()).then(|| PropValue::Str(CStr::from_ptr(s).to_string_lossy().into_owned()))
                                        }
                                        _ => None,
                                    }
                                };
                                #[cfg(windows)]
                                if name == "core-idle" {
                                    set_playback_awake(matches!(val.as_ref(), Some(PropValue::Flag(false))));
                                }
                                if let Some(v) = val {
                                    ev_cb(MpvEvent::Prop(name, v));
                                }
                            }
                        }
                        _ => {}
                    }
                }
                #[cfg(windows)]
                set_playback_awake(false);
            }) {
                Ok(t) => t,
                Err(err) => {
                    if let Some(rc_ptr) = initial_sw_rctx {
                        (f.rc_free)(rc_ptr.0);
                    }
                    return Err(err.into());
                }
            };
            mpv.threads.lock().push(t1);

            if let Some(ref rc_ptr) = initial_sw_rctx {
                (f.rc_set_update_callback)(rc_ptr.0, Some(on_render_update), Arc::as_ptr(&render) as *mut c_void);
            }
            // Store raw pointer address as `usize` so the `spawn` error branch can free it
            // without reusing a value moved into the render thread closure.
            let initial_sw_addr = initial_sw_rctx.map_or(0usize, |r| r.0 as usize);

            let (init_tx, init_rx) = std::sync::mpsc::sync_channel::<Result<RenderBackend, String>>(1);

            // render thread
            let r = render.clone();
            let frame_cb = events.clone();
            let render_handle = handle.clone();
            let t2 = match std::thread::Builder::new().name("mpv-render".into()).spawn(move || {
                let Ok((_, f)) = lib() else {
                    let _ = init_tx.send(Err("libmpv unavailable on render thread".into()));
                    return;
                };

                #[cfg(windows)]
                let mut hw_state: Option<(super::d3d11_interop::InteropContext, RenderCtx)> = None;
                let mut sw_rctx: Option<RenderCtx> =
                    (initial_sw_addr != 0).then_some(RenderCtx(initial_sw_addr as *mut mpv_render_context));

                if allow_hw_interop {
                    #[cfg(windows)]
                    {
                        match super::d3d11_interop::InteropContext::new().and_then(|interop| {
                            match create_gl_render_context(f, render_handle.0, &interop) {
                                Ok(gl_rc) => Ok((interop, RenderCtx(gl_rc))),
                                Err(err) => {
                                    drop(interop);
                                    Err(err)
                                }
                            }
                        }) {
                            Ok((interop, gl_rc)) => {
                                (f.rc_set_update_callback)(
                                    gl_rc.0,
                                    Some(on_render_update),
                                    Arc::as_ptr(&r) as *mut c_void,
                                );
                                r.backend.store(BACKEND_D3D11_INTEROP, Ordering::Release);
                                hw_state = Some((interop, gl_rc));
                                let _ = init_tx.send(Ok(RenderBackend::D3d11Interop));
                            }
                            Err(err) => {
                                eprintln!("[mpv] D3D11 interop unavailable ({err}); using software rendering");
                                match create_sw_render_context(f, render_handle.0) {
                                    Ok(rc_ptr) => {
                                        (f.rc_set_update_callback)(
                                            rc_ptr,
                                            Some(on_render_update),
                                            Arc::as_ptr(&r) as *mut c_void,
                                        );
                                        r.backend.store(BACKEND_SOFTWARE, Ordering::Release);
                                        sw_rctx = Some(RenderCtx(rc_ptr));
                                        let _ = init_tx.send(Ok(RenderBackend::Software));
                                    }
                                    Err(sw_err) => {
                                        let _ = init_tx.send(Err(sw_err.to_string()));
                                        return;
                                    }
                                }
                            }
                        }
                    }
                    #[cfg(not(windows))]
                    {
                        let _ = init_tx.send(Err("HW interop unavailable on this platform".into()));
                        return;
                    }
                } else {
                    r.backend.store(BACKEND_SOFTWARE, Ordering::Release);
                    let _ = init_tx.send(Ok(RenderBackend::Software));
                }

                let mut buf: Vec<Block> = Vec::new();
                let mut last_size = (0u32, 0u32);
                let mut last_render = std::time::Instant::now()
                    .checked_sub(std::time::Duration::from_secs(1))
                    .unwrap_or_else(std::time::Instant::now);
                let Ok(fmt) = CString::new("bgr0") else {
                    if let Some(rc_ptr) = sw_rctx.take() {
                        (f.rc_set_update_callback)(rc_ptr.0, None, std::ptr::null_mut());
                        (f.rc_free)(rc_ptr.0);
                    }
                    #[cfg(windows)]
                    if let Some((interop, gl_rc)) = hw_state.take() {
                        let _ = interop.make_current();
                        (f.rc_set_update_callback)(gl_rc.0, None, std::ptr::null_mut());
                        (f.rc_free)(gl_rc.0);
                        drop(interop);
                    }
                    return;
                };
                const HIGH_SPEED_INTERVAL: std::time::Duration = std::time::Duration::from_micros(15_500);
                #[cfg(windows)]
                let mut immediate_sw = false;

                loop {
                    #[cfg(windows)]
                    let skip_wait = std::mem::take(&mut immediate_sw);
                    #[cfg(not(windows))]
                    let skip_wait = false;

                    if !skip_wait {
                        let mut w = r.wake.lock();
                        while !*w && !r.stop.load(Ordering::Relaxed) {
                            r.cv.wait(&mut w);
                        }
                        *w = false;
                    }
                    if r.stop.load(Ordering::Relaxed) {
                        break;
                    }

                    #[cfg(windows)]
                    if hw_state.is_some() && r.sw_fallback_requested.swap(false, Ordering::AcqRel) {
                        if let Some((interop, gl_rc)) = hw_state.take() {
                            match fallback_to_software(
                                f,
                                render_handle.0,
                                &r,
                                interop,
                                gl_rc,
                                hwdec_enabled,
                                "paint_external_texture requested fallback",
                            ) {
                                Some(rc) => {
                                    sw_rctx = Some(rc);
                                    immediate_sw = true;
                                    continue;
                                }
                                None => break,
                            }
                        }
                    }

                    if !r.force.load(Ordering::Relaxed) && r.pace_high_speed.load(Ordering::Relaxed) {
                        let elapsed = last_render.elapsed();
                        if elapsed < HIGH_SPEED_INTERVAL {
                            let mut w = r.wake.lock();
                            let _ = r.cv.wait_for(&mut w, HIGH_SPEED_INTERVAL - elapsed);
                            *w = false;
                            if r.stop.load(Ordering::Relaxed) {
                                break;
                            }
                        }
                    }

                    #[cfg(windows)]
                    if let Some((interop, gl_rc)) = hw_state.as_mut() {
                        let _ = interop.make_current();
                        let flags = (f.rc_update)(gl_rc.0);
                        let forced = r.force.swap(false, Ordering::Relaxed);
                        if flags & RENDER_UPDATE_FRAME == 0 && !forced {
                            continue;
                        }
                        let (tw, th) = *r.target.lock();
                        let displayed_id = r.displayed_image_id.load(Ordering::Relaxed);
                        let queued_id = match r.frame.lock().as_ref().map(|fr| &fr.buffer) {
                            Some(FrameBuffer::SharedD3d11 { image_id, .. }) => image_id.0,
                            _ => 0,
                        };
                        let sample_enabled = r.sample_enabled.load(Ordering::Relaxed);
                        let t0 = std::time::Instant::now();
                        let mut info = RenderFrameInfo::default();
                        let param = mpv_render_param {
                            kind: RP_NEXT_FRAME_INFO,
                            data: (&mut info as *mut RenderFrameInfo).cast(),
                        };
                        let info_result = (f.rc_get_info)(gl_rc.0, param);
                        let gl_rc_ptr = gl_rc.0;
                        let rendered = interop.render_frame(
                            tw,
                            th,
                            displayed_id,
                            queued_id,
                            sample_enabled,
                            |fbo_id, w, h| {
                                let mut fbo = mpv_opengl_fbo {
                                    fbo: fbo_id,
                                    w: w as c_int,
                                    h: h as c_int,
                                    internal_format: 0,
                                };
                                // Per libmpv render.h, FLIP_Y = 0 renders normally (image row 0 at GL y = 0),
                                // whereas FLIP_Y = 1 flips vertically for an OpenGL default framebuffer (fbo = 0).
                                // WGL_NV_DX_interop2 maps GL row 0 directly to D3D11 row 0 (top-left), so
                                // FLIP_Y = 0 keeps video, mpv subtitles, and the 64x36 sample right-side-up.
                                let mut flip_y: c_int = 0;
                                let mut no_block: c_int = 0;
                                let mut params = [
                                    mpv_render_param {
                                        kind: RP_OPENGL_FBO,
                                        data: (&mut fbo as *mut mpv_opengl_fbo).cast(),
                                    },
                                    mpv_render_param {
                                        kind: RP_FLIP_Y,
                                        data: (&mut flip_y as *mut c_int).cast(),
                                    },
                                    mpv_render_param {
                                        kind: RP_BLOCK_FOR_TARGET_TIME,
                                        data: (&mut no_block as *mut c_int).cast(),
                                    },
                                    mpv_render_param { kind: 0, data: std::ptr::null_mut() },
                                ];
                                let rc = (f.rc_render)(gl_rc_ptr, params.as_mut_ptr());
                                if rc < 0 {
                                    return Err(anyhow!("mpv_render_context_render (gl): {}", err_str(rc)));
                                }
                                Ok(())
                            },
                        );
                        crate::perf::add(&crate::perf::MPV_RENDER_US, t0.elapsed().as_micros() as u64);
                        crate::perf::add(&crate::perf::MPV_FRAMES, 1);

                        match rendered {
                            Ok(sf) => {
                                if let Some(report_swap) = f.rc_report_swap {
                                    report_swap(gl_rc_ptr);
                                }
                                last_render = std::time::Instant::now();
                                let new_picture = if info_result >= 0 {
                                    info.flags & (FRAME_PRESENT | FRAME_REDRAW | FRAME_REPEAT) == FRAME_PRESENT
                                } else {
                                    flags & RENDER_UPDATE_FRAME != 0
                                };
                                let picture_serial = if new_picture {
                                    r.presented_frames.fetch_add(1, Ordering::Relaxed) + 1
                                } else {
                                    r.presented_frames.load(Ordering::Relaxed)
                                };
                                let mut retired_ids = sf.retired_ids;
                                {
                                    let mut slot = r.frame.lock();
                                    if let Some(VideoFrame {
                                        buffer: FrameBuffer::SharedD3d11 { retired_ids: prev_retired, .. },
                                        ..
                                    }) = slot.take()
                                    {
                                        retired_ids.extend(prev_retired);
                                    }
                                    let sample = sf.sample.map(|data| FrameSample {
                                        width: super::d3d11_interop::SAMPLE_W,
                                        height: super::d3d11_interop::SAMPLE_H,
                                        data,
                                    });
                                    *slot = Some(VideoFrame {
                                        width: sf.width,
                                        height: sf.height,
                                        buffer: FrameBuffer::SharedD3d11 {
                                            image_id: sf.image_id,
                                            shared_handle: sf.shared_handle,
                                            retired_ids,
                                        },
                                        picture_serial,
                                        sample,
                                    });
                                }
                                frame_cb(MpvEvent::Frame);
                            }
                            Err(err) => {
                                let reason = err.to_string();
                                if let Some((interop, gl_rc)) = hw_state.take() {
                                    match fallback_to_software(
                                        f,
                                        render_handle.0,
                                        &r,
                                        interop,
                                        gl_rc,
                                        hwdec_enabled,
                                        &reason,
                                    ) {
                                        Some(rc) => {
                                            sw_rctx = Some(rc);
                                            immediate_sw = true;
                                        }
                                        None => break,
                                    }
                                }
                            }
                        }
                        continue;
                    }

                    let Some(rc_ptr) = sw_rctx.as_ref() else {
                        break;
                    };
                    let flags = (f.rc_update)(rc_ptr.0);
                    let forced = r.force.swap(false, Ordering::Relaxed);
                    if flags & RENDER_UPDATE_FRAME == 0 && !forced {
                        continue;
                    }
                    let (tw, th) = *r.target.lock();
                    let w = tw.max(16).div_ceil(16) * 16;
                    let h = th.max(16);
                    let stride = w as usize * 4;
                    let bytes = stride * h as usize;
                    let blocks = bytes.div_ceil(64);
                    if (w, h) != last_size {
                        // a new size reinterprets the old pixels at a different stride, which
                        // shows up as streaks until mpv has a frame to draw: start from black
                        last_size = (w, h);
                        buf.clear();
                        buf.resize(blocks, Block([0; 64]));
                    }
                    let mut size = [w as c_int, h as c_int];
                    let mut stride_v: usize = stride;
                    let mut no_block: c_int = 0;
                    let mut params = [
                        mpv_render_param { kind: RP_SW_SIZE, data: size.as_mut_ptr() as *mut c_void },
                        mpv_render_param { kind: RP_SW_FORMAT, data: fmt.as_ptr() as *mut c_void },
                        mpv_render_param { kind: RP_SW_STRIDE, data: &mut stride_v as *mut usize as *mut c_void },
                        mpv_render_param { kind: RP_SW_POINTER, data: buf.as_mut_ptr() as *mut c_void },
                        mpv_render_param { kind: RP_BLOCK_FOR_TARGET_TIME, data: &mut no_block as *mut c_int as *mut c_void },
                        mpv_render_param { kind: 0, data: std::ptr::null_mut() },
                    ];
                    let t0 = std::time::Instant::now();
                    let mut info = RenderFrameInfo::default();
                    let param = mpv_render_param { kind: RP_NEXT_FRAME_INFO, data: (&mut info as *mut RenderFrameInfo).cast() };
                    let info_result = (f.rc_get_info)(rc_ptr.0, param);
                    let rc = (f.rc_render)(rc_ptr.0, params.as_mut_ptr());
                    crate::perf::add(&crate::perf::MPV_RENDER_US, t0.elapsed().as_micros() as u64);
                    crate::perf::add(&crate::perf::MPV_FRAMES, 1);
                    if rc < 0 {
                        continue;
                    }
                    if let Some(report_swap) = f.rc_report_swap {
                        report_swap(rc_ptr.0);
                    }
                    last_render = std::time::Instant::now();
                    // one pass: copy each pixel out with its padding byte set to opaque
                    // (the buffer is 64-byte aligned, so reading it as u32 is fine)
                    let src = std::slice::from_raw_parts(buf.as_ptr() as *const u32, bytes / 4);
                    let opaque = u32::from_ne_bytes([0, 0, 0, 0xFF]);
                    // a frame the UI never picked up gives its buffer back; otherwise a
                    // fresh one, written once (not zeroed first: ~8 MB a frame at 1080p)
                    let prev_frame = r.frame.lock().take();
                    #[cfg(windows)]
                    let mut data = match prev_frame {
                        Some(VideoFrame { buffer: FrameBuffer::Software(d), .. }) if d.capacity() >= bytes => d,
                        Some(VideoFrame { buffer: FrameBuffer::SharedD3d11 { retired_ids, .. }, .. }) => {
                            if !retired_ids.is_empty() {
                                r.pending_retired.lock().extend(retired_ids);
                            }
                            Vec::new()
                        }
                        _ => Vec::new(),
                    };
                    #[cfg(not(windows))]
                    let mut data = match prev_frame {
                        Some(VideoFrame { buffer: FrameBuffer::Software(d), .. }) if d.capacity() >= bytes => d,
                        _ => Vec::new(),
                    };
                    data.clear();
                    data.reserve_exact(bytes);
                    for (d, s) in data.spare_capacity_mut()[..bytes].as_chunks_mut::<4>().0.iter_mut().zip(src) {
                        for (o, b) in d.iter_mut().zip((s | opaque).to_ne_bytes()) {
                            o.write(b);
                        }
                    }
                    // SAFETY: the loop above wrote all `bytes` bytes (bytes is w*h*4, src has w*h pixels)
                    data.set_len(bytes);
                    // Resizing the window and redrawing subtitles can both
                    // repaint the last picture while the decoder is stuck.
                    let new_picture = if info_result >= 0 {
                        info.flags & (FRAME_PRESENT | FRAME_REDRAW | FRAME_REPEAT) == FRAME_PRESENT
                    } else {
                        flags & RENDER_UPDATE_FRAME != 0
                    };
                    let picture_serial = if new_picture {
                        r.presented_frames.fetch_add(1, Ordering::Relaxed) + 1
                    } else {
                        r.presented_frames.load(Ordering::Relaxed)
                    };
                    *r.frame.lock() = Some(VideoFrame {
                        width: w,
                        height: h,
                        buffer: FrameBuffer::Software(data),
                        picture_serial,
                        sample: None,
                    });
                    frame_cb(MpvEvent::Frame);
                }

                // Tear down render context strictly BEFORE dropping `InteropContext` (WGL context).
                if let Some(rc_ptr) = sw_rctx.take() {
                    (f.rc_set_update_callback)(rc_ptr.0, None, std::ptr::null_mut());
                    (f.rc_free)(rc_ptr.0);
                }
                #[cfg(windows)]
                if let Some((interop, gl_rc)) = hw_state.take() {
                    let _ = interop.make_current();
                    (f.rc_set_update_callback)(gl_rc.0, None, std::ptr::null_mut());
                    (f.rc_free)(gl_rc.0);
                    drop(interop);
                }
            }) {
                Ok(t) => t,
                Err(err) => {
                    if initial_sw_addr != 0 {
                        let p = initial_sw_addr as *mut mpv_render_context;
                        (f.rc_set_update_callback)(p, None, std::ptr::null_mut());
                        (f.rc_free)(p);
                    }
                    return Err(err.into());
                }
            };
            mpv.threads.lock().push(t2);

            let backend = match init_rx.recv() {
                Ok(Ok(backend)) => backend,
                Ok(Err(err)) => {
                    return Err(anyhow!("render context: {err}"));
                }
                Err(_) => {
                    return Err(anyhow!("render thread exited during initialization"));
                }
            };
            #[cfg(windows)]
            if backend == RenderBackend::D3d11Interop && hwdec_enabled {
                mpv.set("hwdec", "d3d11va");
            }
            let _ = backend;
            Ok(mpv)
        }
    }

    /// Returns the active rendering backend (`D3d11Interop` or `Software`).
    pub fn render_backend(&self) -> RenderBackend {
        match self.render.backend.load(Ordering::Acquire) {
            #[cfg(windows)]
            BACKEND_D3D11_INTEROP => RenderBackend::D3d11Interop,
            _ => RenderBackend::Software,
        }
    }

    /// Returns the preferred mpv `hwdec` value for the active rendering backend.
    pub fn preferred_hwdec(&self, enabled: bool) -> &'static str {
        if !enabled {
            return "no";
        }
        match self.render_backend() {
            #[cfg(windows)]
            RenderBackend::D3d11Interop => "d3d11va",
            RenderBackend::Software => "auto-copy",
        }
    }

    /// Enables or disables the `64x36` BGRA readback sample used by Ambient Mode / Auto-crop.
    pub fn set_sample_enabled(&self, enabled: bool) {
        self.render.sample_enabled.store(enabled, Ordering::Relaxed);
    }

    /// Records the external shared texture `ImageId` currently displayed by GPUI so the
    /// render thread never overwrites it while it is on screen.
    #[cfg(windows)]
    pub fn set_displayed_image_id(&self, id: usize) {
        self.render.displayed_image_id.store(id, Ordering::Relaxed);
    }

    /// Drains any external texture `ImageId`s retired during resize or software fallback.
    #[cfg(windows)]
    pub fn take_retired_ids(&self) -> Vec<usize> {
        let mut guard = self.render.pending_retired.lock();
        std::mem::take(&mut *guard)
    }

    /// Requests an immediate transition from zero-copy D3D11 interop to software rendering.
    #[cfg(windows)]
    pub fn request_sw_fallback(&self, reason: &str) {
        if !self.render.sw_fallback_requested.swap(true, Ordering::AcqRel) {
            eprintln!("[mpv] requesting software fallback: {reason}");
            let mut w = self.render.wake.lock();
            *w = true;
            self.render.cv.notify_one();
        }
    }

    /// Sets the size frames are rendered at (physical pixels).
    pub fn set_render_size(&self, w: u32, h: u32) {
        let mut t = self.render.target.lock();
        let (w, h) = (w.clamp(16, 3840), h.clamp(16, 2160));
        if *t != (w, h) {
            *t = (w, h);
            drop(t);
            self.redraw();
        }
    }

    /// Forces a re-render of the current frame (e.g. after resize while paused).
    pub fn redraw(&self) {
        self.render.force.store(true, Ordering::Relaxed);
        let mut w = self.render.wake.lock();
        *w = true;
        self.render.cv.notify_one();
    }

    /// Enables or disables ~60Hz frame pacing in the render thread (used during >1x playback).
    pub fn set_high_speed_pacing(&self, enabled: bool) {
        self.render.pace_high_speed.store(enabled, Ordering::Relaxed);
    }

    pub fn presented_frames(&self) -> u64 {
        self.render.presented_frames.load(Ordering::Relaxed)
    }

    pub fn take_frame(&self) -> Option<VideoFrame> {
        self.render.frame.lock().take()
    }

    pub fn command(&self, args: &[&str]) -> Result<()> {
        let (_, f) = lib()?;
        let cs: Vec<CString> = args.iter().map(|a| CString::new(*a).unwrap_or_default()).collect();
        let mut ptrs: Vec<*const c_char> = cs.iter().map(|c| c.as_ptr()).collect();
        ptrs.push(std::ptr::null());
        let rc = unsafe { (f.command_async)(self.h.0, 0, ptrs.as_mut_ptr()) };
        if rc < 0 { Err(anyhow!("mpv command {:?}: {}", args.first(), err_str(rc))) } else { Ok(()) }
    }

    pub fn command_sync(&self, args: &[&str]) -> Result<()> {
        let (_, f) = lib()?;
        let cs: Vec<CString> = args.iter().map(|a| CString::new(*a).unwrap_or_default()).collect();
        let mut ptrs: Vec<*const c_char> = cs.iter().map(|c| c.as_ptr()).collect();
        ptrs.push(std::ptr::null());
        let rc = unsafe { (f.command)(self.h.0, ptrs.as_mut_ptr()) };
        if rc < 0 { Err(anyhow!("mpv command {:?}: {}", args.first(), err_str(rc))) } else { Ok(()) }
    }

    // async, like `command`: setting properties from the UI never waits on mpv's
    // dispatch lock while the core thread is opening or tearing down a stream
    pub fn set(&self, name: &str, value: &str) {
        if let Ok((_, f)) = lib() {
            let n = CString::new(name).unwrap_or_default();
            let v = CString::new(value).unwrap_or_default();
            let mut p: *const c_char = v.as_ptr();
            unsafe {
                (f.set_property_async)(self.h.0, 0, n.as_ptr(), MPV_FORMAT_STRING, &mut p as *mut *const c_char as *mut c_void);
            }
        }
    }

    pub fn set_f64(&self, name: &str, mut value: f64) {
        if let Ok((_, f)) = lib() {
            let n = CString::new(name).unwrap_or_default();
            unsafe {
                (f.set_property_async)(self.h.0, 0, n.as_ptr(), MPV_FORMAT_DOUBLE, &mut value as *mut f64 as *mut c_void);
            }
        }
    }

    pub fn set_flag(&self, name: &str, value: bool) {
        if let Ok((_, f)) = lib() {
            let n = CString::new(name).unwrap_or_default();
            let mut v: c_int = value as c_int;
            unsafe {
                (f.set_property_async)(self.h.0, 0, n.as_ptr(), MPV_FORMAT_FLAG, &mut v as *mut c_int as *mut c_void);
            }
        }
    }

    pub fn get_f64(&self, name: &str) -> Option<f64> {
        let (_, f) = lib().ok()?;
        let n = CString::new(name).ok()?;
        let mut v: f64 = 0.0;
        let t = std::time::Instant::now();
        let rc = unsafe { (f.get_property)(self.h.0, n.as_ptr(), MPV_FORMAT_DOUBLE, &mut v as *mut f64 as *mut c_void) };
        if crate::perf::on() && t.elapsed() > std::time::Duration::from_millis(30) {
            eprintln!("[mpv] slow get {name}: {:?} on {:?}", t.elapsed(), std::thread::current().name());
        }
        (rc >= 0).then_some(v)
    }

    pub fn get_string(&self, name: &str) -> Option<String> {
        let (_, f) = lib().ok()?;
        let n = CString::new(name).ok()?;
        let mut p: *mut c_char = std::ptr::null_mut();
        let t = std::time::Instant::now();
        let rc = unsafe { (f.get_property)(self.h.0, n.as_ptr(), MPV_FORMAT_STRING, &mut p as *mut *mut c_char as *mut c_void) };
        if crate::perf::on() && t.elapsed() > std::time::Duration::from_millis(30) {
            eprintln!("[mpv] slow get {name}: {:?} on {:?}", t.elapsed(), std::thread::current().name());
        }
        if rc < 0 || p.is_null() {
            return None;
        }
        let s = unsafe { CStr::from_ptr(p).to_string_lossy().into_owned() };
        unsafe { (f.free)(p as *mut c_void) };
        Some(s)
    }
}

impl Drop for Mpv {
    fn drop(&mut self) {
        self.render.stop.store(true, Ordering::Relaxed);
        {
            let mut w = self.render.wake.lock();
            *w = true;
            self.render.cv.notify_all();
        }
        let threads: Vec<_> = self.threads.lock().drain(..).collect();
        let mut it = threads.into_iter();
        let ev = it.next();
        // 1) join the render thread (it frees the render context)
        for t in it {
            let _ = t.join();
        }
        // 2) ask the core to quit; the event thread exits on SHUTDOWN
        let _ = self.command_sync(&["quit"]);
        if let Some(t) = ev {
            let _ = t.join();
        }
        // 3) destroy once nobody is waiting on the handle
        if let Ok((_, f)) = lib() {
            unsafe {
                (f.terminate_destroy)(self.h.0);
            }
        }
    }
}

fn err_str(rc: c_int) -> String {
    lib()
        .ok()
        .map(|(_, f)| unsafe { CStr::from_ptr((f.error_string)(rc)).to_string_lossy().into_owned() })
        .unwrap_or_else(|| rc.to_string())
}
