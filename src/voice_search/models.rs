//! Model storage, streaming `.gz` download/decompression, and 180s idle RAM cache.
use anyhow::{Context, Result, anyhow, bail};
use parking_lot::Mutex;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

pub const IDLE_TTL: Duration = Duration::from_secs(180);
const MIN_VAD_BYTES: u64 = 100_000;
const MIN_LID_BYTES: u64 = 500_000;
const MIN_PACK_BYTES: u64 = 500_000;
const MAX_CACHED_ASR_PACKS: usize = 2;

static PART_SEQ: AtomicU64 = AtomicU64::new(1);
static MODELS_GEN: AtomicU64 = AtomicU64::new(1);
static DOWNLOAD_LOCK: Mutex<()> = Mutex::new(());

pub fn models_generation() -> u64 {
    MODELS_GEN.load(Ordering::Relaxed)
}

fn bump_models_generation() {
    MODELS_GEN.fetch_add(1, Ordering::Relaxed);
}

pub fn models_dir() -> PathBuf {
    if let Some(root) = crate::store::portable_root_dir() {
        return root.join("tinyasr");
    }
    crate::store::data_dir().join("tinyasr")
}

pub fn vad_path() -> PathBuf {
    models_dir().join("silero_vad.onnx")
}

pub fn lid_path() -> PathBuf {
    models_dir().join("tinylid.bin")
}

pub fn pack_path(pack_id: &str) -> Result<PathBuf> {
    if super::catalog::find_pack(pack_id).is_none() {
        bail!("unknown voice model pack: {pack_id}");
    }
    Ok(models_dir().join(format!("{pack_id}.tzf")))
}

pub fn is_vad_installed() -> bool {
    std::fs::metadata(vad_path())
        .map(|m| m.is_file() && m.len() >= MIN_VAD_BYTES)
        .unwrap_or(false)
}

pub fn installed_lid_bytes() -> Option<u64> {
    std::fs::metadata(lid_path())
        .ok()
        .filter(|m| m.is_file() && m.len() >= MIN_LID_BYTES)
        .map(|m| m.len())
}

pub fn is_lid_installed() -> bool {
    installed_lid_bytes().is_some()
}

pub fn installed_pack_bytes(pack_id: &str) -> Option<u64> {
    let p = pack_path(pack_id).ok()?;
    std::fs::metadata(p)
        .ok()
        .filter(|m| m.is_file() && m.len() >= MIN_PACK_BYTES)
        .map(|m| m.len())
}

pub fn is_pack_ready(pack_id: &str) -> bool {
    is_vad_installed() && installed_pack_bytes(pack_id).is_some()
}

struct IdleCacheEntry<T> {
    key: String,
    value: T,
    last_used: Instant,
}

/// Bounded LRU idle cache (holds up to `MAX_CACHED_ASR_PACKS` models for instant bilingual switching
/// while automatically releasing all models after `IDLE_TTL`).
struct IdleCache<T> {
    entries: Vec<IdleCacheEntry<T>>,
    max_entries: usize,
}

impl<T> Default for IdleCache<T> {
    fn default() -> Self {
        Self { entries: Vec::new(), max_entries: MAX_CACHED_ASR_PACKS }
    }
}

impl<T: Clone> IdleCache<T> {
    fn get_at(&mut self, key: &str, now: Instant) -> Option<T> {
        let e = self.entries.iter_mut().find(|e| e.key == key)?;
        e.last_used = now;
        Some(e.value.clone())
    }

    fn put_at(&mut self, key: String, value: T, now: Instant) {
        if let Some(existing) = self.entries.iter_mut().find(|e| e.key == key) {
            existing.value = value;
            existing.last_used = now;
            return;
        }
        while self.entries.len() >= self.max_entries.max(1) {
            if let Some((oldest_idx, _)) = self
                .entries
                .iter()
                .enumerate()
                .min_by_key(|(_, e)| e.last_used)
            {
                self.entries.remove(oldest_idx);
            } else {
                break;
            }
        }
        self.entries.push(IdleCacheEntry { key, value, last_used: now });
    }

    fn evict_key(&mut self, key: &str) -> bool {
        let before = self.entries.len();
        self.entries.retain(|e| e.key != key);
        self.entries.len() < before
    }

    fn sweep_at(&mut self, now: Instant, ttl: Duration) -> bool {
        let before = self.entries.len();
        self.entries
            .retain(|e| now.saturating_duration_since(e.last_used) < ttl);
        self.entries.len() < before
    }
}

#[cfg(feature = "voice-search")]
fn model_cache() -> &'static Mutex<IdleCache<Arc<tinyasr::Models>>> {
    static CACHE: OnceLock<Mutex<IdleCache<Arc<tinyasr::Models>>>> = OnceLock::new();
    CACHE.get_or_init(Default::default)
}

#[cfg(feature = "voice-search")]
fn lid_cache() -> &'static Mutex<IdleCache<Arc<tinyasr::lid::Model>>> {
    static CACHE: OnceLock<Mutex<IdleCache<Arc<tinyasr::lid::Model>>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(IdleCache { entries: Vec::new(), max_entries: 1 }))
}

pub fn delete_pack(pack_id: &str) -> Result<()> {
    let p = pack_path(pack_id)?;
    #[cfg(feature = "voice-search")]
    {
        model_cache().lock().evict_key(pack_id);
    }
    if p.exists() {
        std::fs::remove_file(&p).with_context(|| format!("failed to remove {}", p.display()))?;
    }
    bump_models_generation();
    Ok(())
}

struct PartGuard {
    path: PathBuf,
    committed: bool,
}

impl Drop for PartGuard {
    fn drop(&mut self) {
        if !self.committed {
            let _ = std::fs::remove_file(&self.path);
        }
    }
}

#[cfg(feature = "voice-search")]
pub(crate) fn unpack_gzip_stream_atomic<F>(
    dest: &Path,
    min_bytes: u64,
    cancel: &AtomicBool,
    feed: F,
) -> Result<u64>
where
    F: FnOnce(&mut dyn std::io::Write) -> Result<()>,
{
    use std::io::{BufWriter, Write};

    let parent = dest.parent().ok_or_else(|| anyhow!("invalid model destination"))?;
    std::fs::create_dir_all(parent)?;
    let fname = dest
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("model.bin");
    let seq = PART_SEQ.fetch_add(1, Ordering::Relaxed);
    let part_path = parent.join(format!("{fname}.{}.{seq}.part", std::process::id()));
    let mut guard = PartGuard { path: part_path.clone(), committed: false };

    let file = std::fs::File::create(&part_path)
        .with_context(|| format!("failed to create {}", part_path.display()))?;
    let mut decoder = flate2::write::GzDecoder::new(BufWriter::with_capacity(128 * 1024, file));

    feed(&mut decoder)?;
    if cancel.load(Ordering::Relaxed) {
        bail!("voice model download cancelled");
    }

    let mut writer = decoder.finish().context("corrupt or truncated gzip model stream")?;
    writer.flush()?;
    let file = writer
        .into_inner()
        .map_err(|e| anyhow!("failed to flush model file: {}", e.error()))?;
    file.sync_all()?;
    let len = file.metadata()?.len();
    drop(file);

    if cancel.load(Ordering::Relaxed) {
        bail!("voice model download cancelled");
    }
    if len < min_bytes {
        bail!("downloaded voice model is incomplete ({len} bytes)");
    }

    if dest.exists() {
        let _ = std::fs::remove_file(dest);
    }
    std::fs::rename(&part_path, dest)
        .with_context(|| format!("failed to move model into place at {}", dest.display()))?;
    guard.committed = true;
    Ok(len)
}

#[cfg(feature = "voice-search")]
pub fn ensure_downloaded(
    pack_id: &str,
    cancel: &AtomicBool,
    mut on_progress: impl FnMut(f32),
) -> Result<(PathBuf, PathBuf)> {
    let pack_dest = pack_path(pack_id)?;
    let vad_dest = vad_path();
    if is_vad_installed()
        && std::fs::metadata(&pack_dest)
            .map(|m| m.is_file() && m.len() >= MIN_PACK_BYTES)
            .unwrap_or(false)
    {
        return Ok((vad_dest, pack_dest));
    }

    let _serial = DOWNLOAD_LOCK.lock();
    let need_vad = !is_vad_installed();
    let need_pack = !std::fs::metadata(&pack_dest)
        .map(|m| m.is_file() && m.len() >= MIN_PACK_BYTES)
        .unwrap_or(false);
    if !need_vad && !need_pack {
        return Ok((vad_dest, pack_dest));
    }
    if crate::offline::is_network_offline() {
        bail!("{}", crate::i18n::t("You are offline. Connect to the internet to download the voice model."));
    }

    on_progress(0.0);
    if need_vad {
        let span = if need_pack { 0.08_f32 } else { 1.0_f32 };
        unpack_gzip_stream_atomic(&vad_dest, MIN_VAD_BYTES, cancel, |out| {
            crate::api::http::download_to(super::catalog::VAD_URL, out, |done, total| {
                if let Some(t) = total.filter(|&t| t > 0) {
                    on_progress(((done as f32 / t as f32).clamp(0.0, 1.0)) * span);
                }
                !cancel.load(Ordering::Relaxed)
            })
        })?;
    }
    if need_pack {
        let base = if need_vad { 0.08_f32 } else { 0.0_f32 };
        let span = 1.0_f32 - base;
        let url = super::catalog::pack_url(pack_id);
        unpack_gzip_stream_atomic(&pack_dest, MIN_PACK_BYTES, cancel, |out| {
            crate::api::http::download_to(&url, out, |done, total| {
                if let Some(t) = total.filter(|&t| t > 0) {
                    on_progress(base + ((done as f32 / t as f32).clamp(0.0, 1.0)) * span);
                }
                !cancel.load(Ordering::Relaxed)
            })
        })?;
    }
    on_progress(1.0);
    bump_models_generation();
    Ok((vad_dest, pack_dest))
}

#[cfg(feature = "voice-search")]
pub fn ensure_bilingual_downloaded(
    primary_pack_id: &str,
    secondary_pack_id: Option<&str>,
    cancel: &AtomicBool,
    mut on_progress: impl FnMut(f32),
) -> Result<()> {
    let need_vad = !is_vad_installed();
    let need_primary = installed_pack_bytes(primary_pack_id).is_none();
    let distinct_secondary = secondary_pack_id.filter(|&s| s != primary_pack_id);
    let need_lid = distinct_secondary.is_some() && !is_lid_installed();
    let need_secondary = distinct_secondary.is_some_and(|s| installed_pack_bytes(s).is_none());

    if !need_vad && !need_primary && !need_lid && !need_secondary {
        return Ok(());
    }

    let _serial = DOWNLOAD_LOCK.lock();
    let need_vad = !is_vad_installed();
    let need_primary = installed_pack_bytes(primary_pack_id).is_none();
    let need_lid = distinct_secondary.is_some() && !is_lid_installed();
    let need_secondary = distinct_secondary.is_some_and(|s| installed_pack_bytes(s).is_none());
    if !need_vad && !need_primary && !need_lid && !need_secondary {
        return Ok(());
    }
    if crate::offline::is_network_offline() {
        bail!("{}", crate::i18n::t("You are offline. Connect to the internet to download the voice model."));
    }

    // Weight progress roughly by compressed download sizes: VAD ~2 MB, LID ~4.5 MB, ASR pack ~35 MB
    let mut tasks: Vec<(&str, String, PathBuf, u64, f32)> = Vec::new();
    if need_vad {
        tasks.push(("vad", super::catalog::VAD_URL.to_string(), vad_path(), MIN_VAD_BYTES, 2.0));
    }
    if need_primary {
        tasks.push(("primary", super::catalog::pack_url(primary_pack_id), pack_path(primary_pack_id)?, MIN_PACK_BYTES, 35.0));
    }
    if need_lid {
        tasks.push(("lid", super::catalog::LID_URL.to_string(), lid_path(), MIN_LID_BYTES, 4.5));
    }
    if let Some(sec_id) = distinct_secondary.filter(|_| need_secondary) {
        tasks.push(("secondary", super::catalog::pack_url(sec_id), pack_path(sec_id)?, MIN_PACK_BYTES, 35.0));
    }

    let total_w: f32 = tasks.iter().map(|t| t.4).sum::<f32>().max(1.0);
    let mut done_w = 0.0_f32;
    on_progress(0.0);
    for (_, url, dest, min_bytes, weight) in tasks {
        let base = done_w / total_w;
        let span = weight / total_w;
        unpack_gzip_stream_atomic(&dest, min_bytes, cancel, |out| {
            crate::api::http::download_to(&url, out, |done, total| {
                if let Some(t) = total.filter(|&t| t > 0) {
                    on_progress(base + ((done as f32 / t as f32).clamp(0.0, 1.0)) * span);
                }
                !cancel.load(Ordering::Relaxed)
            })
        })?;
        done_w += weight;
    }
    on_progress(1.0);
    bump_models_generation();
    Ok(())
}

#[cfg(feature = "voice-search")]
pub fn get_or_load_lid() -> Result<Arc<tinyasr::lid::Model>> {
    if let Some(cached) = lid_cache().lock().get_at("tinylid", Instant::now()) {
        return Ok(cached);
    }
    let lid_bytes = std::fs::read(lid_path()).context("failed to read tinylid.bin")?;
    let vad_bytes = std::fs::read(vad_path()).context("failed to read silero_vad.onnx")?;
    let mut lid = tinyasr::lid::Model::from_bytes(&lid_bytes).map_err(anyhow::Error::msg)?;
    lid.set_vad(&vad_bytes).map_err(anyhow::Error::msg)?;
    let threads = std::thread::available_parallelism()
        .map(|n| n.get().clamp(2, 4))
        .unwrap_or(2);
    lid.set_threads(threads);
    let shared = Arc::new(lid);
    lid_cache().lock().put_at("tinylid".to_string(), Arc::clone(&shared), Instant::now());
    Ok(shared)
}

#[cfg(feature = "voice-search")]
pub fn get_or_load_models(pack_id: &str) -> Result<Arc<tinyasr::Models>> {
    if let Some(cached) = model_cache().lock().get_at(pack_id, Instant::now()) {
        return Ok(cached);
    }
    let vad_bytes = std::fs::read(vad_path()).context("failed to read silero_vad.onnx")?;
    let asr_bytes = std::fs::read(pack_path(pack_id)?).with_context(|| format!("failed to read {pack_id}.tzf"))?;
    let mut loaded = tinyasr::Models::load(tinyasr::Files {
        asr: &asr_bytes,
        vad: &vad_bytes,
    })
    .map_err(anyhow::Error::msg)?;
    let threads = std::thread::available_parallelism()
        .map(|n| n.get().clamp(2, 4))
        .unwrap_or(2);
    loaded.set_threads(threads);
    let shared = Arc::new(loaded);
    model_cache().lock().put_at(pack_id.to_string(), Arc::clone(&shared), Instant::now());
    Ok(shared)
}

pub fn sweep_idle_models_with_ttl(ttl: Duration) -> bool {
    #[cfg(feature = "voice-search")]
    {
        let now = Instant::now();
        let a = model_cache().lock().sweep_at(now, ttl);
        let b = lid_cache().lock().sweep_at(now, ttl);
        a || b
    }
    #[cfg(not(feature = "voice-search"))]
    {
        let _ = ttl;
        false
    }
}

pub fn sweep_idle_models() -> bool {
    sweep_idle_models_with_ttl(IDLE_TTL)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn temp_test_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "streamtube-vs-models-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[cfg(feature = "voice-search")]
    fn gzip_compress(data: &[u8]) -> Vec<u8> {
        let mut enc = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        enc.write_all(data).unwrap();
        enc.finish().unwrap()
    }

    #[test]
    #[cfg(feature = "voice-search")]
    fn atomic_unpack_writes_decompressed_file_and_cleans_up_part() {
        let dir = temp_test_dir("ok");
        let dest = dir.join("vi.tzf");
        let payload = vec![b'T'; 8192];
        let gz = gzip_compress(&payload);
        let cancel = AtomicBool::new(false);

        let written = unpack_gzip_stream_atomic(&dest, 1024, &cancel, |out| {
            out.write_all(&gz)?;
            Ok(())
        })
        .expect("unpack should succeed");

        assert_eq!(written, payload.len() as u64);
        assert_eq!(std::fs::read(&dest).unwrap(), payload);
        let leftovers: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_name().to_string_lossy().contains(".part"))
            .collect();
        assert!(leftovers.is_empty(), "part files left behind: {leftovers:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    #[cfg(feature = "voice-search")]
    fn truncated_or_corrupt_gzip_leaves_no_dest_and_no_part_file() {
        let dir = temp_test_dir("corrupt");
        let dest = dir.join("vi.tzf");
        let payload = vec![b'X'; 16384];
        let mut gz = gzip_compress(&payload);
        gz.truncate(gz.len() / 2);
        let cancel = AtomicBool::new(false);

        let res = unpack_gzip_stream_atomic(&dest, 1024, &cancel, |out| {
            out.write_all(&gz)?;
            Ok(())
        });

        assert!(res.is_err(), "corrupt gzip must fail");
        assert!(!dest.exists(), "corrupt unpack must never create final destination");
        let entries: Vec<_> = std::fs::read_dir(&dir).unwrap().filter_map(|e| e.ok()).collect();
        assert!(entries.is_empty(), "temp .part file must be cleaned up: {entries:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    #[cfg(feature = "voice-search")]
    fn cancelled_unpack_aborts_and_removes_part_file() {
        let dir = temp_test_dir("cancel");
        let dest = dir.join("vi.tzf");
        let payload = vec![b'Z'; 4096];
        let gz = gzip_compress(&payload);
        let cancel = AtomicBool::new(false);

        let res = unpack_gzip_stream_atomic(&dest, 1024, &cancel, |out| {
            out.write_all(&gz[..gz.len() / 2])?;
            cancel.store(true, Ordering::SeqCst);
            Err(anyhow!("cancelled"))
        });

        assert!(res.is_err());
        assert!(!dest.exists());
        let entries: Vec<_> = std::fs::read_dir(&dir).unwrap().filter_map(|e| e.ok()).collect();
        assert!(entries.is_empty(), "temp .part file must be cleaned up on cancel");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn rejects_unknown_or_traversal_pack_ids() {
        assert!(pack_path("vi").is_ok());
        assert!(pack_path("en-es-it-pt").is_ok());
        assert!(pack_path("../etc/passwd").is_err());
        assert!(pack_path("unknown-pack").is_err());
        assert!(pack_path("").is_err());
    }

    #[test]
    fn idle_cache_evicts_on_ttl_or_explicit_key_delete() {
        let t0 = Instant::now();
        let mut cache = IdleCache::<Arc<u32>>::default();
        cache.put_at("vi".into(), Arc::new(42), t0);

        assert_eq!(cache.get_at("vi", t0 + Duration::from_secs(60)).as_deref(), Some(&42));
        // Touching at t0 + 60s resets the 180s timer.
        assert!(!cache.sweep_at(t0 + Duration::from_secs(200), IDLE_TTL));
        assert!(cache.sweep_at(t0 + Duration::from_secs(241), IDLE_TTL));
        assert!(cache.get_at("vi", t0 + Duration::from_secs(242)).is_none());

        cache.put_at("ja".into(), Arc::new(7), t0);
        assert!(!cache.evict_key("vi"));
        assert!(cache.evict_key("ja"));
        assert!(cache.get_at("ja", t0).is_none());
    }
}
