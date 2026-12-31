//! Lightweight performance counters (enabled with FERROTUBE_PERF=1), printed every 2 s.
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::OnceLock;
use std::time::Instant;

pub static MPV_FRAMES: AtomicU64 = AtomicU64::new(0);
pub static MPV_RENDER_US: AtomicU64 = AtomicU64::new(0);
pub static UI_FRAMES: AtomicU64 = AtomicU64::new(0);
pub static UI_HANDLE_US: AtomicU64 = AtomicU64::new(0);
pub static VIEW_RENDERS: AtomicU64 = AtomicU64::new(0);
pub static APP_RENDERS: AtomicU64 = AtomicU64::new(0);
pub static PAGE_RENDERS: AtomicU64 = AtomicU64::new(0);
static ON: AtomicBool = AtomicBool::new(false);
static START: OnceLock<Instant> = OnceLock::new();
static T0: OnceLock<Instant> = OnceLock::new();

pub fn on() -> bool {
    ON.load(Ordering::Relaxed)
}

pub fn add(c: &AtomicU64, v: u64) {
    if on() {
        c.fetch_add(v, Ordering::Relaxed);
    }
}

/// Snapshot of 2-second interval performance counters.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct PerfSnapshot {
    pub mpv_frames: u64,
    pub mpv_render_us: u64,
    pub ui_frames: u64,
    pub ui_handle_us: u64,
    pub view_renders: u64,
    pub app_renders: u64,
    pub page_renders: u64,
}

/// Formats a 2-second `[perf]` summary line, appending RSS in MB when available.
pub fn format_perf_line(snap: &PerfSnapshot, rss_bytes: Option<u64>) -> String {
    let mpv_ms = if snap.mpv_frames > 0 {
        snap.mpv_render_us as f64 / snap.mpv_frames as f64 / 1000.0
    } else {
        0.0
    };
    let ui_ms = if snap.ui_frames > 0 {
        snap.ui_handle_us as f64 / snap.ui_frames as f64 / 1000.0
    } else {
        0.0
    };
    let base = format!(
        "[perf] mpv {:.1} fps ({:.2} ms/render) | ui frames {:.1}/s ({:.2} ms/handle) | player renders {:.1}/s | app renders {:.1}/s | page renders {:.1}/s",
        snap.mpv_frames as f64 / 2.0,
        mpv_ms,
        snap.ui_frames as f64 / 2.0,
        ui_ms,
        snap.view_renders as f64 / 2.0,
        snap.app_renders as f64 / 2.0,
        snap.page_renders as f64 / 2.0,
    );
    match rss_bytes {
        Some(bytes) => {
            let mb = bytes as f64 / (1024.0 * 1024.0);
            format!("{base} | rss {mb:.1} MB")
        }
        None => base,
    }
}

/// Returns the current process Working Set size in bytes on Windows, or `None` elsewhere.
#[cfg(windows)]
pub fn working_set_bytes() -> Option<u64> {
    use std::ffi::c_void;
    use std::mem::size_of;

    #[repr(C)]
    #[allow(dead_code)]
    struct ProcessMemoryCounters {
        cb: u32,
        page_fault_count: u32,
        peak_working_set_size: usize,
        working_set_size: usize,
        quota_peak_paged_pool_usage: usize,
        quota_paged_pool_usage: usize,
        quota_peak_non_paged_pool_usage: usize,
        quota_non_paged_pool_usage: usize,
        pagefile_usage: usize,
        peak_pagefile_usage: usize,
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentProcess() -> *mut c_void;
        fn K32GetProcessMemoryInfo(
            process: *mut c_void,
            ppsmem_counters: *mut ProcessMemoryCounters,
            cb: u32,
        ) -> i32;
    }

    let cb = size_of::<ProcessMemoryCounters>() as u32;
    let mut counters = ProcessMemoryCounters {
        cb,
        page_fault_count: 0,
        peak_working_set_size: 0,
        working_set_size: 0,
        quota_peak_paged_pool_usage: 0,
        quota_paged_pool_usage: 0,
        quota_peak_non_paged_pool_usage: 0,
        quota_non_paged_pool_usage: 0,
        pagefile_usage: 0,
        peak_pagefile_usage: 0,
    };
    // SAFETY: `GetCurrentProcess` returns the current-process pseudo-handle and `counters`
    // is a valid, properly sized `PROCESS_MEMORY_COUNTERS` struct with `cb` initialized.
    let ok = unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), &mut counters, cb) };
    (ok != 0).then_some(counters.working_set_size as u64)
}

/// Returns the current process Working Set size in bytes on Windows, or `None` elsewhere.
#[cfg(not(windows))]
pub fn working_set_bytes() -> Option<u64> {
    None
}

/// Formats a `[metric]` line with millisecond precision for performance instrumentation.
pub fn format_metric(name: &str, value_ms: f64) -> String {
    format!("[metric] {name} = {value_ms:.2} ms")
}

/// Returns whether `TINYTUBE_PERF` (or legacy `STREAMTUBE_PERF`) is set.
fn perf_env_enabled() -> bool {
    std::env::var_os("TINYTUBE_PERF").is_some() || std::env::var_os("STREAMTUBE_PERF").is_some()
}

/// Prints a `[metric]` measurement to stderr when `TINYTUBE_PERF` is set.
#[allow(dead_code)] // Consumed by instrumentation points added in subsequent optimization tasks.
pub fn mark_metric(name: &'static str, value_ms: f64) {
    if perf_env_enabled() {
        eprintln!("{}", format_metric(name, value_ms));
    }
}

pub fn init() {
    if perf_env_enabled() {
        ON.store(true, Ordering::Relaxed);
        START.get_or_init(Instant::now);
        std::thread::spawn(|| loop {
            std::thread::sleep(std::time::Duration::from_secs(2));
            let t = |c: &AtomicU64| c.swap(0, Ordering::Relaxed);
            let snap = PerfSnapshot {
                mpv_frames: t(&MPV_FRAMES),
                mpv_render_us: t(&MPV_RENDER_US),
                ui_frames: t(&UI_FRAMES),
                ui_handle_us: t(&UI_HANDLE_US),
                view_renders: t(&VIEW_RENDERS),
                app_renders: t(&APP_RENDERS),
                page_renders: t(&PAGE_RENDERS),
            };
            eprintln!("{}", format_perf_line(&snap, working_set_bytes()));
        });
    }
}

/// Milliseconds elapsed since the first [`mark`] call (process launch in `main`).
pub fn elapsed_ms() -> f64 {
    T0.get_or_init(Instant::now).elapsed().as_secs_f64() * 1000.0
}

/// Startup timeline (with TINYTUBE_PERF set): milliseconds since launch at each step.
pub fn mark(what: &str) {
    let t0 = *T0.get_or_init(Instant::now);
    if perf_env_enabled() {
        eprintln!("[startup] {:>6.1} ms  {what}", t0.elapsed().as_secs_f64() * 1000.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_metric_formats_two_decimals() {
        assert_eq!(
            format_metric("video_load", 123.456),
            "[metric] video_load = 123.46 ms"
        );
        assert_eq!(format_metric("startup", 0.5), "[metric] startup = 0.50 ms");
    }

    #[cfg(windows)]
    #[test]
    fn working_set_bytes_returns_nonzero_on_windows() {
        let rss = working_set_bytes();
        assert!(
            rss.is_some(),
            "working_set_bytes should return Some on Windows"
        );
        assert!(rss.unwrap_or(0) > 0, "working_set_bytes should be > 0");
    }

    #[test]
    fn format_perf_line_with_and_without_rss() {
        let snap = PerfSnapshot {
            mpv_frames: 120,
            mpv_render_us: 240_000,
            ui_frames: 60,
            ui_handle_us: 30_000,
            view_renders: 60,
            app_renders: 4,
            page_renders: 2,
        };
        let without_rss = format_perf_line(&snap, None);
        assert_eq!(
            without_rss,
            "[perf] mpv 60.0 fps (2.00 ms/render) | ui frames 30.0/s (0.50 ms/handle) | player renders 30.0/s | app renders 2.0/s | page renders 1.0/s"
        );

        let with_rss = format_perf_line(&snap, Some(150 * 1024 * 1024));
        assert_eq!(
            with_rss,
            "[perf] mpv 60.0 fps (2.00 ms/render) | ui frames 30.0/s (0.50 ms/handle) | player renders 30.0/s | app renders 2.0/s | page renders 1.0/s | rss 150.0 MB"
        );
    }
}
