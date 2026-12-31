//! Hard-capped 64 MiB LRU disk cache for decoded/downscaled web thumbnails.
//!
//! Entries are keyed by the lowercase hex SHA-256 of the image URL (`<64-hex>.img`)
//! so arbitrary URLs can never cause path traversal. All reads, writes, and deletes
//! are strictly disabled while [`crate::incognito::active`] is `true`.

use parking_lot::Mutex;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::OnceLock;
use std::time::SystemTime;

/// Hard maximum total size on disk (64 MiB).
pub const MAX_BYTES: u64 = 64 * 1024 * 1024;
/// Target total size after LRU eviction so inserts do not thrash (56 MiB).
pub const EVICT_TARGET_BYTES: u64 = 56 * 1024 * 1024;

static TMP_SEQ: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Copy)]
struct IndexEntry {
    size: u64,
    last_used: u64,
}

struct CacheIndex {
    initialized: bool,
    total_bytes: u64,
    next_seq: u64,
    entries: HashMap<[u8; 32], IndexEntry>,
}

impl CacheIndex {
    fn new() -> Self {
        Self {
            initialized: false,
            total_bytes: 0,
            next_seq: 0,
            entries: HashMap::new(),
        }
    }

    fn bump_seq(&mut self) -> u64 {
        self.next_seq = self.next_seq.saturating_add(1);
        self.next_seq
    }
}

/// Bounded on-disk LRU thumbnail cache rooted at a single directory.
pub struct ThumbDiskCache {
    dir: PathBuf,
    max_bytes: u64,
    evict_target_bytes: u64,
    index: Mutex<CacheIndex>,
}

impl ThumbDiskCache {
    /// Creates a cache handle without touching the filesystem (lazy scan on first write).
    pub fn new(dir: PathBuf, max_bytes: u64, evict_target_bytes: u64) -> Self {
        Self {
            dir,
            max_bytes,
            evict_target_bytes: evict_target_bytes.min(max_bytes),
            index: Mutex::new(CacheIndex::new()),
        }
    }

    /// Reads cached bytes for `url` if present. Always returns `None` in Incognito mode.
    pub fn get(&self, url: &str) -> Option<Vec<u8>> {
        if crate::incognito::active() {
            return None;
        }
        let hash = key_hash(url);
        let path = self.entry_path(&hash);
        let bytes = std::fs::read(&path).ok()?;
        let size = bytes.len() as u64;
        let mut idx = self.index.lock();
        let seq = idx.bump_seq();
        if !idx.initialized {
            // Remember Frame-1 reads until the lazy directory scan runs.
            if let Some(prev) = idx.entries.insert(hash, IndexEntry { size, last_used: seq }) {
                idx.total_bytes = idx.total_bytes.saturating_sub(prev.size);
            }
            idx.total_bytes = idx.total_bytes.saturating_add(size);
        } else if let Some(entry) = idx.entries.get_mut(&hash) {
            // Avoid re-inserting an entry that a concurrent eviction just deleted.
            entry.last_used = seq;
        }
        Some(bytes)
    }

    /// Atomically stores encoded thumbnail bytes for `url` and evicts oldest entries
    /// if total cache size exceeds `max_bytes`. No-op in Incognito mode.
    pub fn put(&self, url: &str, bytes: &[u8]) {
        if crate::incognito::active() || bytes.is_empty() || bytes.len() as u64 > self.max_bytes {
            return;
        }
        if std::fs::create_dir_all(&self.dir).is_err() {
            return;
        }
        let hash = key_hash(url);
        let hex = hex_lower(&hash);
        let dest = self.dir.join(format!("{hex}.img"));
        let tmp_id = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let tmp = self.dir.join(format!("{hex}.tmp.{}.{tmp_id}", std::process::id()));

        if std::fs::write(&tmp, bytes).is_err() {
            let _ = std::fs::remove_file(&tmp);
            return;
        }

        let new_size = bytes.len() as u64;
        // Hold `self.index` across rename, index update, and victim deletions so a
        // concurrent `put` for the same key can never have its fresh file unlinked.
        let mut idx = self.index.lock();
        if std::fs::rename(&tmp, &dest).is_err() {
            let _ = std::fs::remove_file(&tmp);
            return;
        }
        self.ensure_indexed(&mut idx);
        let seq = idx.bump_seq();
        if let Some(prev) = idx.entries.insert(hash, IndexEntry { size: new_size, last_used: seq }) {
            idx.total_bytes = idx.total_bytes.saturating_sub(prev.size);
        }
        idx.total_bytes = idx.total_bytes.saturating_add(new_size);
        let to_delete = self.collect_evictions(&mut idx, &hash);
        for victim in to_delete {
            let _ = std::fs::remove_file(self.entry_path(&victim));
        }
    }

    /// Removes a cached entry (for example if its on-disk bytes fail to decode).
    /// No-op in Incognito mode.
    pub fn remove(&self, url: &str) {
        if crate::incognito::active() {
            return;
        }
        let hash = key_hash(url);
        let mut idx = self.index.lock();
        let _ = std::fs::remove_file(self.entry_path(&hash));
        if let Some(prev) = idx.entries.remove(&hash) {
            idx.total_bytes = idx.total_bytes.saturating_sub(prev.size);
        }
    }

    fn entry_path(&self, hash: &[u8; 32]) -> PathBuf {
        let mut name = hex_lower(hash);
        name.push_str(".img");
        self.dir.join(name)
    }

    /// Lazily scans `self.dir` once on the first `put`, preserving any entries that
    /// were already touched by Frame-1 `get()` calls ahead of older disk entries.
    fn ensure_indexed(&self, idx: &mut CacheIndex) {
        if idx.initialized {
            return;
        }
        idx.initialized = true;
        let pre_touched = std::mem::take(&mut idx.entries);
        let mut scanned: Vec<(SystemTime, [u8; 32], u64)> = Vec::new();
        if let Ok(read_dir) = std::fs::read_dir(&self.dir) {
            for entry in read_dir.flatten() {
                let name = entry.file_name();
                let Some(name_str) = name.to_str() else { continue };
                let Some(hash) = parse_entry_filename(name_str) else { continue };
                let Ok(meta) = entry.metadata() else { continue };
                if !meta.is_file() {
                    continue;
                }
                let modified = meta.modified().unwrap_or(SystemTime::UNIX_EPOCH);
                scanned.push((modified, hash, meta.len()));
            }
        }
        scanned.sort_unstable_by_key(|&(modified, _, _)| modified);

        let mut total = 0u64;
        let mut seq = 0u64;
        for (_, hash, size) in scanned {
            seq = seq.saturating_add(1);
            idx.entries.insert(hash, IndexEntry { size, last_used: seq });
            total = total.saturating_add(size);
        }

        // Re-apply entries touched before the lazy scan so their in-session LRU
        // promotions remain strictly newer than untouched entries from disk.
        let base_seq = seq;
        let mut max_seq = base_seq;
        let mut touched_sorted: Vec<([u8; 32], IndexEntry)> = pre_touched.into_iter().collect();
        touched_sorted.sort_unstable_by_key(|&(_, entry)| entry.last_used);
        for (hash, entry) in touched_sorted {
            let promoted = base_seq.saturating_add(entry.last_used.max(1));
            max_seq = max_seq.max(promoted);
            if let Some(prev) = idx.entries.insert(hash, IndexEntry { size: entry.size, last_used: promoted }) {
                total = total.saturating_sub(prev.size);
            }
            total = total.saturating_add(entry.size);
        }

        idx.total_bytes = total;
        idx.next_seq = max_seq;
    }

    fn collect_evictions(&self, idx: &mut CacheIndex, keep_hash: &[u8; 32]) -> Vec<[u8; 32]> {
        if idx.total_bytes <= self.max_bytes {
            return Vec::new();
        }
        let mut candidates: Vec<(u64, [u8; 32], u64)> = idx
            .entries
            .iter()
            .filter(|&(&hash, _)| hash != *keep_hash)
            .map(|(&hash, entry)| (entry.last_used, hash, entry.size))
            .collect();
        candidates.sort_unstable_by_key(|&(last_used, _, _)| last_used);

        let mut victims = Vec::new();
        for (_, hash, size) in candidates {
            if idx.total_bytes <= self.evict_target_bytes {
                break;
            }
            idx.entries.remove(&hash);
            idx.total_bytes = idx.total_bytes.saturating_sub(size);
            victims.push(hash);
        }
        victims
    }

    /// Removes all cached thumbnail files from disk and resets the in-memory index.
    pub fn clear(&self) {
        let mut idx = self.index.lock();
        let _ = std::fs::remove_dir_all(&self.dir);
        idx.entries.clear();
        idx.total_bytes = 0;
        idx.initialized = true;
    }
}

fn global_cache() -> &'static ThumbDiskCache {
    static CACHE: OnceLock<ThumbDiskCache> = OnceLock::new();
    CACHE.get_or_init(|| {
        ThumbDiskCache::new(
            crate::store::data_dir().join("thumb-cache"),
            MAX_BYTES,
            EVICT_TARGET_BYTES,
        )
    })
}

/// Reads cached thumbnail bytes for `url` from `<data_dir>/thumb-cache`.
/// Always returns `None` when Incognito mode is active.
pub fn get(url: &str) -> Option<Vec<u8>> {
    if crate::incognito::active() {
        return None;
    }
    global_cache().get(url)
}

/// Stores encoded thumbnail bytes for `url` in `<data_dir>/thumb-cache`.
/// Strict no-op when Incognito mode is active.
pub fn put(url: &str, encoded_bytes: &[u8]) {
    if crate::incognito::active() {
        return;
    }
    global_cache().put(url, encoded_bytes);
}

/// Deletes a cached thumbnail entry for `url` from `<data_dir>/thumb-cache`.
/// Strict no-op when Incognito mode is active.
pub fn remove(url: &str) {
    if crate::incognito::active() {
        return;
    }
    global_cache().remove(url);
}

/// Clears all cached thumbnails from `<data_dir>/thumb-cache` (used on sign-out).
pub fn clear() {
    global_cache().clear();
}

fn key_hash(url: &str) -> [u8; 32] {
    use sha2::{Digest, Sha256};
    let digest = Sha256::digest(url.as_bytes());
    let mut out = [0u8; 32];
    out.copy_from_slice(&digest);
    out
}

fn hex_lower(hash: &[u8; 32]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(64);
    for &b in hash {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}

fn parse_entry_filename(name: &str) -> Option<[u8; 32]> {
    let hex = name.strip_suffix(".img")?;
    if hex.len() != 64 {
        return None;
    }
    let bytes = hex.as_bytes();
    let mut out = [0u8; 32];
    for (i, slot) in out.iter_mut().enumerate() {
        let hi = hex_nibble(bytes[i * 2])?;
        let lo = hex_nibble(bytes[i * 2 + 1])?;
        *slot = (hi << 4) | lo;
    }
    Some(out)
}

fn hex_nibble(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        _ => None,
    }
}

#[cfg(test)]
fn dir_total_bytes(dir: &std::path::Path) -> u64 {
    let Ok(read_dir) = std::fs::read_dir(dir) else {
        return 0;
    };
    read_dir
        .flatten()
        .filter_map(|e| e.metadata().ok())
        .filter(|m| m.is_file())
        .map(|m| m.len())
        .sum()
}

#[cfg(test)]
fn dir_file_count(dir: &std::path::Path) -> usize {
    let Ok(read_dir) = std::fs::read_dir(dir) else {
        return 0;
    };
    read_dir
        .flatten()
        .filter_map(|e| e.metadata().ok())
        .filter(|m| m.is_file())
        .count()
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(label: &str) -> Self {
            static COUNTER: AtomicU64 = AtomicU64::new(0);
            let n = COUNTER.fetch_add(1, Ordering::Relaxed);
            let dir = std::env::temp_dir().join(format!(
                "streamtube-thumb-cache-{label}-{}-{n}",
                std::process::id()
            ));
            let _ = std::fs::remove_dir_all(&dir);
            Self(dir)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn constants_match_64_mib_cap_and_56_mib_target() {
        assert_eq!(MAX_BYTES, 64 * 1024 * 1024);
        assert_eq!(EVICT_TARGET_BYTES, 56 * 1024 * 1024);
    }

    #[test]
    fn put_and_get_round_trip_persists_sha256_file() {
        let tmp = TempDir::new("roundtrip");
        let cache = ThumbDiskCache::new(tmp.0.clone(), MAX_BYTES, EVICT_TARGET_BYTES);
        let url = "https://i.ytimg.com/vi/dQw4w9WgXcQ/hqdefault.jpg";
        let payload = b"jpeg-payload-bytes".to_vec();

        assert!(cache.get(url).is_none());
        cache.put(url, &payload);
        assert_eq!(cache.get(url), Some(payload));

        let expected = tmp.0.join(format!("{}.img", hex_lower(&key_hash(url))));
        assert!(expected.is_file(), "expected SHA-256 .img file on disk");
        assert_eq!(dir_file_count(&tmp.0), 1);

        // Fresh handle over the same directory reads persisted bytes without network.
        let reloaded = ThumbDiskCache::new(tmp.0.clone(), MAX_BYTES, EVICT_TARGET_BYTES);
        assert_eq!(reloaded.get(url), Some(b"jpeg-payload-bytes".to_vec()));
    }

    #[test]
    fn lru_eviction_enforces_cap_and_keeps_touched_oldest_entry() {
        let tmp = TempDir::new("lru");
        // Scaled-down 64:56 ratio (64 KiB cap, 56 KiB target).
        let cap = 64 * 1024;
        let target = 56 * 1024;
        let cache = ThumbDiskCache::new(tmp.0.clone(), cap, target);

        let chunk = |tag: u8| vec![tag; 16 * 1024];
        let u0 = "https://i.ytimg.com/vi/0/hqdefault.jpg";
        let u1 = "https://i.ytimg.com/vi/1/hqdefault.jpg";
        let u2 = "https://i.ytimg.com/vi/2/hqdefault.jpg";
        let u3 = "https://i.ytimg.com/vi/3/hqdefault.jpg";
        let u4 = "https://i.ytimg.com/vi/4/hqdefault.jpg";

        // Fill exactly to cap: 4 x 16 KiB = 64 KiB.
        cache.put(u0, &chunk(0));
        cache.put(u1, &chunk(1));
        cache.put(u2, &chunk(2));
        cache.put(u3, &chunk(3));
        assert_eq!(dir_total_bytes(&tmp.0), 64 * 1024);

        // Touch the oldest entry (u0) to promote it past u1, u2, u3.
        assert_eq!(cache.get(u0), Some(chunk(0)));

        // Insert u4 (80 KiB > 64 KiB cap) -> evicts u1 and u2 (down to 48 KiB <= 56 KiB target).
        cache.put(u4, &chunk(4));

        assert!(
            dir_total_bytes(&tmp.0) <= target,
            "disk usage {} must be <= target {}",
            dir_total_bytes(&tmp.0),
            target
        );
        assert_eq!(cache.get(u0), Some(chunk(0)), "touched oldest entry must survive");
        assert!(cache.get(u1).is_none(), "untouched LRU entry u1 must be evicted");
        assert!(cache.get(u2).is_none(), "untouched LRU entry u2 must be evicted");
        assert_eq!(cache.get(u3), Some(chunk(3)));
        assert_eq!(cache.get(u4), Some(chunk(4)));
    }

    #[test]
    fn incognito_blocks_reads_and_writes() {
        let tmp = TempDir::new("incognito");
        let cache = ThumbDiskCache::new(tmp.0.clone(), MAX_BYTES, EVICT_TARGET_BYTES);
        let existing_url = "https://i.ytimg.com/vi/existing/hqdefault.jpg";
        let secret_url = "https://i.ytimg.com/vi/secret/hqdefault.jpg";
        cache.put(existing_url, b"normal-bytes");
        assert_eq!(dir_file_count(&tmp.0), 1);

        {
            let _guard = crate::incognito::TestGuard::enable();
            assert!(cache.get(existing_url).is_none(), "Incognito get must return None");
            cache.put(secret_url, b"incognito-bytes");
            assert!(cache.get(secret_url).is_none());
            assert_eq!(dir_file_count(&tmp.0), 1, "Incognito put must create zero files");
            // Global convenience API must also be strictly isolated.
            assert!(get(existing_url).is_none());
            put(secret_url, b"incognito-bytes");
            remove(existing_url);
        }

        // Normal mode still sees only the pre-existing file.
        assert_eq!(dir_file_count(&tmp.0), 1);
        assert_eq!(cache.get(existing_url), Some(b"normal-bytes".to_vec()));
        assert!(cache.get(secret_url).is_none());
    }

    #[test]
    fn incognito_put_on_empty_dir_creates_nothing() {
        let tmp = TempDir::new("incognito-empty");
        let cache = ThumbDiskCache::new(tmp.0.clone(), MAX_BYTES, EVICT_TARGET_BYTES);
        let _guard = crate::incognito::TestGuard::enable();
        cache.put("https://i.ytimg.com/vi/secret2/hqdefault.jpg", b"secret");
        assert!(!tmp.0.exists(), "Incognito must not even create cache directory");
    }

    #[test]
    fn worker_thread_with_scope_blocks_get_and_put_while_main_is_normal() {
        assert!(!crate::incognito::active(), "main thread must start outside Incognito");
        let tmp = TempDir::new("incognito-worker");
        let cache = std::sync::Arc::new(ThumbDiskCache::new(tmp.0.clone(), MAX_BYTES, EVICT_TARGET_BYTES));
        let existing_url = "https://i.ytimg.com/vi/worker-existing/hqdefault.jpg";
        let secret_url = "https://i.ytimg.com/vi/worker-secret/hqdefault.jpg";
        cache.put(existing_url, b"normal-worker-bytes");
        assert_eq!(dir_file_count(&tmp.0), 1);

        let worker_cache = std::sync::Arc::clone(&cache);
        let read_in_worker = std::thread::spawn(move || {
            crate::incognito::with_scope(true, || {
                let hit = worker_cache.get(existing_url);
                worker_cache.put(secret_url, b"secret-worker-bytes");
                hit
            })
        })
        .join()
        .unwrap();

        assert!(read_in_worker.is_none(), "with_scope(true) on worker must return None from get()");
        assert_eq!(dir_file_count(&tmp.0), 1, "with_scope(true) on worker must create zero files");
        assert_eq!(cache.get(existing_url), Some(b"normal-worker-bytes".to_vec()));
        assert!(cache.get(secret_url).is_none());
    }

    #[test]
    fn single_large_entry_does_not_evict_itself() {
        let tmp = TempDir::new("no-self-evict");
        let cache = ThumbDiskCache::new(tmp.0.clone(), 64 * 1024, 32 * 1024);
        let old_url = "https://i.ytimg.com/vi/old/hqdefault.jpg";
        let big_url = "https://i.ytimg.com/vi/big/hqdefault.jpg";
        cache.put(old_url, &vec![1u8; 24 * 1024]);
        let big = vec![2u8; 48 * 1024];
        cache.put(big_url, &big);
        assert!(cache.get(old_url).is_none(), "older entry must be evicted");
        assert_eq!(cache.get(big_url), Some(big), "newly inserted entry must not evict itself");
    }
}
