//! Real-time streaming voice recognition session, utterance turn detector,
//! `tinylid` bilingual Auto-LID, two-tier decoding (`beam=1` live → `beam=4` final),
//! and YouTube Suggest spelling/code-switching refinement.
use super::audio::{WordPiece, format_word_pieces};
use std::time::Duration;

/// Max wait when the user opens the mic without saying anything.
pub const INITIAL_SILENCE_TIMEOUT: Duration = Duration::from_secs(10);
/// Grace window after `Commit` or high end-of-turn probability so short mid-sentence pauses
/// naturally continue into the same query instead of cutting off half-spoken searches.
pub const COMMIT_GRACE_PERIOD: Duration = Duration::from_millis(850);
/// Fallback quiet window after the last text change when no EOU/Commit signal fires.
pub const FALLBACK_QUIET_COMMIT: Duration = Duration::from_millis(1600);
pub const EOU_PROB_THRESHOLD: f32 = 0.72;
/// Minimum `tinylid` confidence required to switch from the primary language to the secondary pack.
pub const LID_SWITCH_THRESHOLD: f32 = 0.68;
/// Cap recorded utterance buffer at 30 seconds of 16 kHz mono audio (~1.9 MB).
#[cfg(feature = "voice-search")]
const MAX_RECORDED_SAMPLES: usize = 30 * super::audio::TARGET_SAMPLE_RATE as usize;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct VoiceDraft {
    /// Full combined text (`confirmed` + `tentative`), ready for the search input.
    pub full: String,
    /// Stable committed + full-context open words (rendered at full contrast).
    pub confirmed: String,
    /// Newest streaming tail words not yet re-decoded (rendered subtly muted).
    pub tentative: String,
}

#[derive(Clone, Debug)]
pub enum AsrUpdate {
    Partial { open: Vec<WordPiece>, tail: Vec<WordPiece> },
    Commit(Vec<WordPiece>),
    Replace(Vec<WordPiece>),
    Eou { p: f32 },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TurnStep {
    Continue,
    Partial(VoiceDraft),
    NeedFinishAndSubmit,
    Submit(String),
    SilenceTimeout,
}

/// Smooths raw per-frame microphone RMS levels with an exponential moving average (EMA)
/// so visual waveforms animate fluidly instead of jittering.
pub struct LevelSmoother {
    value: f32,
}

impl LevelSmoother {
    pub fn new() -> Self {
        Self { value: 0.0 }
    }

    pub fn update(&mut self, rms: f32) -> f32 {
        let target = (rms.max(0.0) * 4.8).clamp(0.0, 1.0);
        let alpha = if target > self.value { 0.35 } else { 0.22 };
        self.value = (self.value * (1.0 - alpha) + target * alpha).clamp(0.0, 1.0);
        self.value
    }
}

#[derive(Default)]
pub struct TurnTracker {
    committed: Vec<WordPiece>,
    open: Vec<WordPiece>,
    tail: Vec<WordPiece>,
    last_emitted_full: String,
    has_speech: bool,
    last_text_change_at: Option<Duration>,
    end_hint_at: Option<Duration>,
    has_uncommitted_words: bool,
}

impl TurnTracker {
    pub fn new() -> Self {
        Self::default()
    }

    fn build_draft(&self) -> VoiceDraft {
        let full = format_word_pieces(&self.committed, &self.open, &self.tail, false);
        let confirmed = format_word_pieces(&self.committed, &self.open, &[], false);
        let tentative = format_word_pieces(&[], &[], &self.tail, false);
        VoiceDraft { full, confirmed, tentative }
    }

    /// Periodic clock tick driven independently of microphone noise floor so noisy fans or
    /// quiet microphones never cause premature cutoffs or infinite waits.
    pub fn tick(&mut self, elapsed: Duration) -> TurnStep {
        if !self.has_speech {
            if elapsed >= INITIAL_SILENCE_TIMEOUT {
                return TurnStep::SilenceTimeout;
            }
            return TurnStep::Continue;
        }

        let Some(last_change) = self.last_text_change_at else {
            return TurnStep::Continue;
        };

        if let Some(hint_at) = self.end_hint_at {
            let anchor = hint_at.max(last_change);
            if elapsed.saturating_sub(anchor) >= COMMIT_GRACE_PERIOD {
                if self.has_uncommitted_words {
                    return TurnStep::NeedFinishAndSubmit;
                }
                let final_text = format_word_pieces(&self.committed, &[], &[], true);
                if !final_text.is_empty() {
                    return TurnStep::Submit(final_text);
                }
            }
        }

        if elapsed.saturating_sub(last_change) >= FALLBACK_QUIET_COMMIT {
            if self.has_uncommitted_words {
                return TurnStep::NeedFinishAndSubmit;
            }
            let final_text = format_word_pieces(&self.committed, &[], &[], true);
            if !final_text.is_empty() {
                return TurnStep::Submit(final_text);
            }
        }

        TurnStep::Continue
    }

    pub fn apply_update(&mut self, elapsed: Duration, update: AsrUpdate) -> TurnStep {
        match update {
            AsrUpdate::Partial { open, tail } => {
                self.has_uncommitted_words = !open.is_empty() || !tail.is_empty();
                self.open = open;
                self.tail = tail;
                let draft = self.build_draft();
                if !draft.full.is_empty() {
                    self.has_speech = true;
                    if draft.full != self.last_emitted_full {
                        self.last_emitted_full = draft.full.clone();
                        self.last_text_change_at = Some(elapsed);
                        self.end_hint_at = None;
                        return TurnStep::Partial(draft);
                    }
                }
                TurnStep::Continue
            }
            AsrUpdate::Commit(words) => {
                self.committed.extend(words);
                self.open.clear();
                self.tail.clear();
                self.has_uncommitted_words = false;
                let draft = self.build_draft();
                if !draft.full.is_empty() {
                    self.has_speech = true;
                    self.end_hint_at = Some(elapsed);
                    if draft.full != self.last_emitted_full {
                        self.last_emitted_full = draft.full.clone();
                        self.last_text_change_at = Some(elapsed);
                        return TurnStep::Partial(draft);
                    }
                    if self.last_text_change_at.is_none() {
                        self.last_text_change_at = Some(elapsed);
                    }
                }
                TurnStep::Continue
            }
            AsrUpdate::Replace(words) => {
                self.committed = words;
                self.open.clear();
                self.tail.clear();
                self.has_uncommitted_words = false;
                let final_text = format_word_pieces(&self.committed, &[], &[], true);
                if !final_text.is_empty() {
                    self.has_speech = true;
                    self.last_emitted_full = final_text.clone();
                    return TurnStep::Submit(final_text);
                }
                TurnStep::Continue
            }
            AsrUpdate::Eou { p } => {
                if p >= EOU_PROB_THRESHOLD && self.has_speech {
                    self.end_hint_at = Some(elapsed);
                }
                TurnStep::Continue
            }
        }
    }

    pub fn finalize_after_finish(&mut self, updates: impl IntoIterator<Item = AsrUpdate>) -> Option<String> {
        for upd in updates {
            match upd {
                AsrUpdate::Commit(words) => {
                    self.committed.extend(words);
                    self.open.clear();
                    self.tail.clear();
                }
                AsrUpdate::Replace(words) => {
                    self.committed = words;
                    self.open.clear();
                    self.tail.clear();
                }
                AsrUpdate::Partial { open, tail } => {
                    self.open = open;
                    self.tail = tail;
                }
                AsrUpdate::Eou { .. } => {}
            }
        }
        let text = format_word_pieces(&self.committed, &self.open, &self.tail, true);
        (!text.is_empty()).then_some(text)
    }
}

/// Decides whether `tinylid` detected the secondary language with enough confidence to
/// re-decode the utterance with the secondary language pack.
pub fn choose_lid_language<'a>(
    primary: &'a str,
    secondary: &'a str,
    top: &[(&str, f32)],
) -> &'a str {
    if let Some(&(lang, prob)) = top.first()
        && lang.eq_ignore_ascii_case(secondary)
        && prob >= LID_SWITCH_THRESHOLD
    {
        return secondary;
    }
    primary
}

fn fold_diacritic_char(c: char) -> char {
    match c {
        'à' | 'á' | 'ạ' | 'ả' | 'ã' | 'â' | 'ầ' | 'ấ' | 'ậ' | 'ẩ' | 'ẫ' | 'ă' | 'ằ' | 'ắ' | 'ặ' | 'ẳ' | 'ẵ' | 'ä' | 'å' => 'a',
        'è' | 'é' | 'ẹ' | 'ẻ' | 'ẽ' | 'ê' | 'ề' | 'ế' | 'ệ' | 'ể' | 'ễ' | 'ë' => 'e',
        'ì' | 'í' | 'ị' | 'ỉ' | 'ĩ' | 'î' | 'ï' => 'i',
        'ò' | 'ó' | 'ọ' | 'ỏ' | 'õ' | 'ô' | 'ồ' | 'ố' | 'ộ' | 'ổ' | 'ỗ' | 'ơ' | 'ờ' | 'ớ' | 'ợ' | 'ở' | 'ỡ' | 'ö' | 'ø' => 'o',
        'ù' | 'ú' | 'ụ' | 'ủ' | 'ũ' | 'ư' | 'ừ' | 'ứ' | 'ự' | 'ử' | 'ữ' | 'û' | 'ü' => 'u',
        'ỳ' | 'ý' | 'ỵ' | 'ỷ' | 'ỹ' | 'ÿ' => 'y',
        'đ' => 'd',
        'ñ' => 'n',
        'ç' => 'c',
        other => other,
    }
}

fn normalize_for_match(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut prev_space = true;
    for raw in s.chars() {
        for lc in raw.to_lowercase() {
            let f = fold_diacritic_char(lc);
            if f.is_alphanumeric() {
                out.push(f);
                prev_space = false;
            } else if !prev_space {
                out.push(' ');
                prev_space = true;
            }
        }
    }
    out.trim().to_string()
}

fn bigram_dice(a: &str, b: &str) -> f32 {
    let ca: Vec<char> = a.chars().collect();
    let cb: Vec<char> = b.chars().collect();
    if ca.len() < 2 || cb.len() < 2 {
        return if a == b { 1.0 } else { 0.0 };
    }
    let mut b_pairs: Vec<(char, char)> = cb.windows(2).map(|w| (w[0], w[1])).collect();
    let total = (ca.len() - 1) + (cb.len() - 1);
    let mut matches = 0usize;
    for w in ca.windows(2) {
        let pair = (w[0], w[1]);
        if let Some(pos) = b_pairs.iter().position(|&p| p == pair) {
            b_pairs.swap_remove(pos);
            matches += 1;
        }
    }
    (2.0 * matches as f32) / total as f32
}

/// Picks a high-confidence spelling/diacritic/code-switching refinement from YouTube Search
/// suggestions (and optionally subscribed channel names). Strictly avoids hijacking the query
/// with unrelated autocomplete suffixes.
pub fn pick_best_refinement(raw: &str, suggestions: &[String]) -> Option<String> {
    let raw_norm = normalize_for_match(raw);
    if raw_norm.chars().count() < 3 {
        return None;
    }
    let raw_words = raw_norm.split_whitespace().count();
    let raw_len = raw_norm.chars().count();

    // Pass 1: exact match after folding diacritics/casing (restores Vietnamese diacritics or English casing)
    for cand in suggestions {
        let c_trim = cand.trim();
        if c_trim.is_empty() || c_trim == raw.trim() {
            continue;
        }
        if normalize_for_match(c_trim) == raw_norm {
            return Some(c_trim.to_string());
        }
    }

    // Pass 2: high character-bigram similarity with tight length/word-count guard
    let mut best: Option<(f32, &str)> = None;
    for cand in suggestions {
        let c_trim = cand.trim();
        if c_trim.is_empty() || c_trim == raw.trim() {
            continue;
        }
        let c_norm = normalize_for_match(c_trim);
        let c_words = c_norm.split_whitespace().count();
        let c_len = c_norm.chars().count();
        if raw_words.abs_diff(c_words) > 1 || c_len > raw_len + 5 || raw_len > c_len + 5 {
            continue;
        }
        let score = bigram_dice(&raw_norm, &c_norm);
        if score >= 0.74 && best.is_none_or(|(b, _)| score > b) {
            best = Some((score, c_trim));
        }
    }
    best.map(|(_, s)| s.to_string())
}

#[derive(Clone, Debug)]
pub enum WorkerMessage {
    Downloading { pack_id: &'static str, progress: f32 },
    Loading,
    MicStarted,
    Level(f32),
    Partial(VoiceDraft),
    Suggestions(Vec<String>),
    DetectedLanguage(&'static str),
    Processing,
    Final(String),
    Cancelled,
    Error(String),
}

#[derive(Clone, Copy, Debug)]
pub struct SessionTarget {
    pub primary_pack: &'static str,
    pub primary_asr: &'static str,
    pub secondary: Option<(&'static str, &'static str, &'static str)>,
    pub auto_correct: bool,
}

#[cfg(feature = "voice-search")]
fn map_tinyasr_event(ev: tinyasr::Event) -> Option<AsrUpdate> {
    match ev {
        tinyasr::Event::Partial { open, tail } => Some(AsrUpdate::Partial {
            open: open.iter().map(WordPiece::from).collect(),
            tail: tail.iter().map(WordPiece::from).collect(),
        }),
        tinyasr::Event::Commit(words) => Some(AsrUpdate::Commit(words.iter().map(WordPiece::from).collect())),
        tinyasr::Event::Replace(words) => Some(AsrUpdate::Replace(words.iter().map(WordPiece::from).collect())),
        tinyasr::Event::Eou { p, .. } => Some(AsrUpdate::Eou { p }),
        tinyasr::Event::Language(_) => None,
    }
}

#[cfg(feature = "voice-search")]
struct WorkerTerminalGuard {
    tx: futures::channel::mpsc::UnboundedSender<WorkerMessage>,
    sent_terminal: bool,
}

#[cfg(feature = "voice-search")]
impl WorkerTerminalGuard {
    fn finish(mut self, msg: WorkerMessage) {
        self.sent_terminal = true;
        let _ = self.tx.unbounded_send(msg);
    }
}

#[cfg(feature = "voice-search")]
impl Drop for WorkerTerminalGuard {
    fn drop(&mut self) {
        if !self.sent_terminal {
            let _ = self.tx.unbounded_send(WorkerMessage::Cancelled);
        }
    }
}

#[cfg(feature = "voice-search")]
fn decode_full_context_beam4(models: &tinyasr::Models, audio: &[f32], langs: &[&str]) -> Option<String> {
    if audio.len() < super::audio::FRAME_SAMPLES_16K {
        return None;
    }
    let mut all_words: Vec<WordPiece> = Vec::new();
    for piece in tinyasr::Transcription::new(models, audio, langs, tinyasr::DEFAULT_BEAM) {
        all_words.extend(piece.iter().map(WordPiece::from));
    }
    let text = format_word_pieces(&all_words, &[], &[], true);
    (!text.is_empty()).then_some(text)
}

#[cfg(feature = "voice-search")]
fn finalize_high_accuracy(
    target: SessionTarget,
    primary_models: &tinyasr::Models,
    secondary_models: Option<&tinyasr::Models>,
    lid_model: Option<&tinyasr::lid::Model>,
    recorded_pcm: &[f32],
    session: &mut tinyasr::Session<'_>,
    tracker: &mut TurnTracker,
    tx: &futures::channel::mpsc::UnboundedSender<WorkerMessage>,
) -> Option<String> {
    let mut refined: Option<String> = None;

    if recorded_pcm.len() >= super::audio::FRAME_SAMPLES_16K * 4 {
        if let Some((sec_pack, sec_asr, sec_label)) = target.secondary {
            if sec_pack == target.primary_pack {
                // Both languages live in the same TinyASR pack: let full-context beam=4 pick the winner.
                refined = decode_full_context_beam4(primary_models, recorded_pcm, &[target.primary_asr, sec_asr]);
            } else if let (Some(sec_m), Some(lid)) = (secondary_models, lid_model) {
                // Distinct packs (e.g. vi.tzf + en-es-it-pt.tzf): use tinylid on VAD-filtered speech.
                let speech = lid
                    .speech(recorded_pcm)
                    .filter(|s| s.len() >= super::audio::FRAME_SAMPLES_16K * 4)
                    .unwrap_or_else(|| recorded_pcm.to_vec());
                let probs = lid.predict_parallel(&speech, tinyasr::lid::Mode::Fast);
                let restricted = lid.restrict(&probs, &[target.primary_asr, sec_asr]);
                let top = lid.top(&restricted, 2);
                let chosen = choose_lid_language(target.primary_asr, sec_asr, &top);
                if chosen == sec_asr {
                    let _ = tx.unbounded_send(WorkerMessage::DetectedLanguage(sec_label));
                    refined = decode_full_context_beam4(sec_m, recorded_pcm, &[sec_asr]);
                } else {
                    refined = decode_full_context_beam4(primary_models, recorded_pcm, &[target.primary_asr]);
                }
            } else {
                refined = decode_full_context_beam4(primary_models, recorded_pcm, &[target.primary_asr]);
            }
        } else {
            // Single-language mode: run full-context beam=4 over the complete utterance for max accuracy.
            refined = decode_full_context_beam4(primary_models, recorded_pcm, &[target.primary_asr]);
        }
    }

    let raw = refined.or_else(|| {
        let final_updates = session.finish().into_iter().filter_map(map_tinyasr_event);
        tracker.finalize_after_finish(final_updates)
    })?;

    if target.auto_correct && !crate::offline::is_network_offline() {
        let mut candidates = crate::api::innertube::suggestions(&raw).unwrap_or_default();
        // Also consider subscribed channel names for fuzzy channel-name recovery
        for sub in crate::store::subscriptions() {
            if !sub.name.is_empty() {
                candidates.push(sub.name);
            }
        }
        if let Some(better) = pick_best_refinement(&raw, &candidates) {
            return Some(better);
        }
    }
    Some(raw)
}

/// Spawns the dedicated audio/ASR worker thread for one live voice-search turn.
#[cfg(feature = "voice-search")]
pub fn spawn_voice_session(
    target: SessionTarget,
    cancel: std::sync::Arc<std::sync::atomic::AtomicBool>,
    manual_stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
    tx: futures::channel::mpsc::UnboundedSender<WorkerMessage>,
) {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
    use std::time::Instant;

    let _ = std::thread::Builder::new()
        .name("voice-search".into())
        .spawn(move || {
            let guard = WorkerTerminalGuard { tx: tx.clone(), sent_terminal: false };
            let sec_pack_id = target.secondary.map(|(p, _, _)| p);

            // 1. Download missing VAD, primary pack, and (if bilingual) tinylid + secondary pack
            let need_any = !super::models::is_pack_ready(target.primary_pack)
                || sec_pack_id.is_some_and(|sp| {
                    sp != target.primary_pack
                        && (!super::models::is_lid_installed() || !super::models::is_pack_ready(sp))
                });
            if need_any {
                let _ = tx.unbounded_send(WorkerMessage::Downloading {
                    pack_id: target.primary_pack,
                    progress: 0.0,
                });
                let mut last_pct = -1.0_f32;
                let tx_prog = tx.clone();
                if let Err(err) = super::models::ensure_bilingual_downloaded(
                    target.primary_pack,
                    sec_pack_id,
                    &cancel,
                    move |p| {
                        if (p - last_pct).abs() >= 0.01 || p >= 1.0 {
                            last_pct = p;
                            let _ = tx_prog.unbounded_send(WorkerMessage::Downloading {
                                pack_id: target.primary_pack,
                                progress: p,
                            });
                        }
                    },
                ) {
                    if cancel.load(Ordering::Relaxed) {
                        guard.finish(WorkerMessage::Cancelled);
                    } else {
                        guard.finish(WorkerMessage::Error(err.to_string()));
                    }
                    return;
                }
            }

            if cancel.load(Ordering::Relaxed) {
                guard.finish(WorkerMessage::Cancelled);
                return;
            }

            // 2. Load primary ASR model (plus secondary & tinylid if bilingual across two packs)
            let _ = tx.unbounded_send(WorkerMessage::Loading);
            let primary_models = match super::models::get_or_load_models(target.primary_pack) {
                Ok(m) => m,
                Err(err) => {
                    guard.finish(WorkerMessage::Error(format!(
                        "{}: {err}",
                        crate::i18n::t("Could not load voice model")
                    )));
                    return;
                }
            };
            let (secondary_models, lid_model) = match sec_pack_id.filter(|&sp| sp != target.primary_pack) {
                Some(sp) => (
                    super::models::get_or_load_models(sp).ok(),
                    super::models::get_or_load_lid().ok(),
                ),
                None => (None, None),
            };

            if cancel.load(Ordering::Relaxed) {
                guard.finish(WorkerMessage::Cancelled);
                return;
            }

            // 3. Open microphone capture stream
            let (pcm_tx, pcm_rx) = std::sync::mpsc::sync_channel::<Vec<f32>>(128);
            let level_bits = Arc::new(AtomicU32::new(0.0_f32.to_bits()));
            let stream = match super::audio::start_mic_capture(pcm_tx, Arc::clone(&level_bits)) {
                Ok(s) => s,
                Err(err) => {
                    guard.finish(WorkerMessage::Error(err.to_string()));
                    return;
                }
            };

            let _ = tx.unbounded_send(WorkerMessage::MicStarted);

            // 4. Tier-1 streaming pass: greedy beam=1 + low_cpu for buttery-smooth live typing;
            //    simultaneously buffer clean 16 kHz PCM for the Tier-2 beam=4 + Auto-LID final pass.
            let stream_opts = tinyasr::Options {
                beam: 1,
                low_cpu: true,
                ..Default::default()
            };
            let mut session = tinyasr::Session::new(&primary_models, &[target.primary_asr], stream_opts);
            let mut tracker = TurnTracker::new();
            let mut smoother = LevelSmoother::new();
            let started = Instant::now();
            let mut last_level_sent_at = Instant::now() - Duration::from_millis(100);
            let mut last_level_sent_val = -1.0_f32;
            let mut last_partial_sent_at = Instant::now() - Duration::from_millis(100);
            let mut pending_partial: Option<VoiceDraft> = None;
            let mut batch_buf: Vec<f32> = Vec::with_capacity(super::audio::FRAME_SAMPLES_16K * 8);
            let mut recorded_pcm: Vec<f32> = Vec::with_capacity(super::audio::TARGET_SAMPLE_RATE as usize * 8);

            // Non-blocking debounced suggestion fetcher for live VoiceOverlay chips
            let suggest_seq = Arc::new(AtomicU64::new(0));
            let mut last_suggest_query = String::new();
            let mut last_suggest_at = Instant::now() - Duration::from_secs(1);

            let maybe_fetch_suggestions = |draft_text: &str,
                                           last_q: &mut String,
                                           last_at: &mut Instant| {
                if !target.auto_correct || crate::offline::is_network_offline() {
                    return;
                }
                let q = draft_text.trim();
                if q.chars().count() < 2 || q == last_q.as_str() || last_at.elapsed() < Duration::from_millis(450) {
                    return;
                }
                *last_q = q.to_string();
                *last_at = Instant::now();
                let seq = suggest_seq.fetch_add(1, Ordering::SeqCst) + 1;
                let seq_ref = Arc::clone(&suggest_seq);
                let cancel_ref = Arc::clone(&cancel);
                let tx_sug = tx.clone();
                let q_owned = q.to_string();
                crate::ui::spawn_blocking(move || {
                    if cancel_ref.load(Ordering::Relaxed) || seq_ref.load(Ordering::SeqCst) != seq {
                        return;
                    }
                    if let Ok(mut list) = crate::api::innertube::suggestions(&q_owned) {
                        if cancel_ref.load(Ordering::Relaxed) || seq_ref.load(Ordering::SeqCst) != seq {
                            return;
                        }
                        list.retain(|s| !s.trim().is_empty());
                        list.truncate(3);
                        let _ = tx_sug.unbounded_send(WorkerMessage::Suggestions(list));
                    }
                });
            };

            let run_finalize = |stream: cpal::Stream,
                                session: &mut tinyasr::Session<'_>,
                                tracker: &mut TurnTracker,
                                recorded_pcm: &[f32],
                                guard: WorkerTerminalGuard| {
                drop(stream);
                let _ = tx.unbounded_send(WorkerMessage::Processing);
                match finalize_high_accuracy(
                    target,
                    &primary_models,
                    secondary_models.as_deref(),
                    lid_model.as_deref(),
                    recorded_pcm,
                    session,
                    tracker,
                    &tx,
                ) {
                    Some(query) => guard.finish(WorkerMessage::Final(query)),
                    None => guard.finish(WorkerMessage::Cancelled),
                }
            };

            loop {
                if cancel.load(Ordering::Relaxed) {
                    drop(stream);
                    guard.finish(WorkerMessage::Cancelled);
                    return;
                }

                if manual_stop.load(Ordering::Relaxed) {
                    run_finalize(stream, &mut session, &mut tracker, &recorded_pcm, guard);
                    return;
                }

                match pcm_rx.recv_timeout(Duration::from_millis(35)) {
                    Ok(first_chunk) => {
                        batch_buf.clear();
                        batch_buf.extend_from_slice(&first_chunk);
                        while let Ok(more) = pcm_rx.try_recv() {
                            batch_buf.extend_from_slice(&more);
                        }
                        if recorded_pcm.len() < MAX_RECORDED_SAMPLES {
                            let avail = MAX_RECORDED_SAMPLES - recorded_pcm.len();
                            let take = batch_buf.len().min(avail);
                            recorded_pcm.extend_from_slice(&batch_buf[..take]);
                        }
                        let elapsed = started.elapsed();
                        for ev in session.push(&batch_buf) {
                            if let Some(upd) = map_tinyasr_event(ev) {
                                match tracker.apply_update(elapsed, upd) {
                                    TurnStep::Partial(draft) => {
                                        maybe_fetch_suggestions(
                                            &draft.full,
                                            &mut last_suggest_query,
                                            &mut last_suggest_at,
                                        );
                                        if last_partial_sent_at.elapsed() >= Duration::from_millis(60) {
                                            last_partial_sent_at = Instant::now();
                                            pending_partial = None;
                                            let _ = tx.unbounded_send(WorkerMessage::Partial(draft));
                                        } else {
                                            pending_partial = Some(draft);
                                        }
                                    }
                                    TurnStep::Submit(_) => {
                                        run_finalize(stream, &mut session, &mut tracker, &recorded_pcm, guard);
                                        return;
                                    }
                                    TurnStep::Continue | TurnStep::NeedFinishAndSubmit | TurnStep::SilenceTimeout => {}
                                }
                            }
                        }
                    }
                    Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                    Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                        drop(stream);
                        guard.finish(WorkerMessage::Error(
                            crate::i18n::t("Microphone stream stopped unexpectedly.").to_string(),
                        ));
                        return;
                    }
                }

                if let Some(draft) = pending_partial
                    .take()
                    .filter(|_| last_partial_sent_at.elapsed() >= Duration::from_millis(60))
                {
                    last_partial_sent_at = Instant::now();
                    let _ = tx.unbounded_send(WorkerMessage::Partial(draft));
                }

                let raw_rms = f32::from_bits(level_bits.load(Ordering::Relaxed));
                let smooth_level = smoother.update(raw_rms);
                if last_level_sent_at.elapsed() >= Duration::from_millis(45)
                    && (smooth_level - last_level_sent_val).abs() >= 0.02
                {
                    last_level_sent_at = Instant::now();
                    last_level_sent_val = smooth_level;
                    let _ = tx.unbounded_send(WorkerMessage::Level(smooth_level));
                }

                match tracker.tick(started.elapsed()) {
                    TurnStep::Submit(_) | TurnStep::NeedFinishAndSubmit => {
                        run_finalize(stream, &mut session, &mut tracker, &recorded_pcm, guard);
                        return;
                    }
                    TurnStep::SilenceTimeout => {
                        drop(stream);
                        guard.finish(WorkerMessage::Error(
                            crate::i18n::t("No speech detected. Try speaking closer to your microphone.").to_string(),
                        ));
                        return;
                    }
                    TurnStep::Continue | TurnStep::Partial(_) => {}
                }
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wp(text: &str, join: bool) -> WordPiece {
        WordPiece { text: text.to_string(), join }
    }

    #[test]
    fn voice_search_session_grace_window_allows_mid_sentence_pause_then_submits() {
        let mut tracker = TurnTracker::new();
        assert_eq!(
            tracker.apply_update(
                Duration::from_millis(400),
                AsrUpdate::Partial { open: vec![wp("cách", false)], tail: vec![wp("nấu", false)] }
            ),
            TurnStep::Partial(VoiceDraft {
                full: "cách nấu".into(),
                confirmed: "cách".into(),
                tentative: "nấu".into(),
            })
        );
        assert_eq!(
            tracker.apply_update(
                Duration::from_millis(500),
                AsrUpdate::Partial { open: vec![wp("cách", false)], tail: vec![wp("nấu", false)] }
            ),
            TurnStep::Continue
        );
        assert_eq!(
            tracker.apply_update(
                Duration::from_millis(900),
                AsrUpdate::Commit(vec![wp("Cách", false), wp("nấu", false)])
            ),
            TurnStep::Partial(VoiceDraft {
                full: "Cách nấu".into(),
                confirmed: "Cách nấu".into(),
                tentative: String::new(),
            })
        );
        assert_eq!(tracker.tick(Duration::from_millis(1250)), TurnStep::Continue);

        assert_eq!(
            tracker.apply_update(
                Duration::from_millis(1300),
                AsrUpdate::Commit(vec![wp("phở", false), wp("bò.", false)])
            ),
            TurnStep::Partial(VoiceDraft {
                full: "Cách nấu phở bò.".into(),
                confirmed: "Cách nấu phở bò.".into(),
                tentative: String::new(),
            })
        );
        assert_eq!(tracker.tick(Duration::from_millis(2200)), TurnStep::Submit("Cách nấu phở bò".into()));
    }

    #[test]
    fn voice_search_session_triggers_finish_after_text_stability_or_high_eou() {
        let mut t1 = TurnTracker::new();
        assert!(matches!(
            t1.apply_update(
                Duration::from_millis(900),
                AsrUpdate::Partial { open: vec![wp("lofi", false), wp("hip", false), wp("hop", false)], tail: vec![] }
            ),
            TurnStep::Partial(_)
        ));
        assert_eq!(t1.apply_update(Duration::from_millis(1100), AsrUpdate::Eou { p: 0.86 }), TurnStep::Continue);
        assert_eq!(t1.tick(Duration::from_millis(1600)), TurnStep::Continue);
        assert_eq!(t1.tick(Duration::from_millis(2000)), TurnStep::NeedFinishAndSubmit);

        let mut t2 = TurnTracker::new();
        assert!(matches!(
            t2.apply_update(
                Duration::from_millis(1000),
                AsrUpdate::Partial { open: vec![wp("rust", false), wp("gpui", false)], tail: vec![] }
            ),
            TurnStep::Partial(_)
        ));
        assert_eq!(t2.tick(Duration::from_millis(2400)), TurnStep::Continue);
        assert_eq!(t2.tick(Duration::from_millis(2650)), TurnStep::NeedFinishAndSubmit);
    }

    #[test]
    fn voice_search_session_times_out_after_10s_of_initial_silence_and_ignores_noise_only_commits() {
        let mut tracker = TurnTracker::new();
        assert_eq!(
            tracker.apply_update(Duration::from_secs(2), AsrUpdate::Commit(vec![wp(".", true)])),
            TurnStep::Continue
        );
        assert_eq!(tracker.tick(Duration::from_secs(9)), TurnStep::Continue);
        assert_eq!(tracker.tick(Duration::from_millis(10_100)), TurnStep::SilenceTimeout);
    }

    #[test]
    fn voice_search_session_manual_finish_flushes_open_words_or_cancels_if_empty() {
        let mut t_with_words = TurnTracker::new();
        let _ = t_with_words.apply_update(
            Duration::from_millis(500),
            AsrUpdate::Partial { open: vec![wp("nhạc", false)], tail: vec![wp("trẻ", false)] },
        );
        assert_eq!(
            t_with_words.finalize_after_finish([AsrUpdate::Commit(vec![wp("Nhạc", false), wp("trẻ.", false)])]),
            Some("Nhạc trẻ".into())
        );

        let mut t_empty = TurnTracker::new();
        assert_eq!(t_empty.finalize_after_finish([]), None);
    }

    #[test]
    fn level_smoother_rises_and_decays_monotonically_within_unit_bounds() {
        let mut s = LevelSmoother::new();
        let a = s.update(0.15);
        let b = s.update(0.15);
        assert!(a > 0.0 && b > a && b <= 1.0);
        let c = s.update(0.0);
        let d = s.update(0.0);
        assert!(c < b && d < c && d >= 0.0);
    }

    #[test]
    fn lid_switch_requires_high_confidence_on_secondary_language() {
        assert_eq!(choose_lid_language("vi", "en", &[("en", 0.85), ("vi", 0.15)]), "en");
        // Ambiguous mixed sentence stays on primary language
        assert_eq!(choose_lid_language("vi", "en", &[("en", 0.55), ("vi", 0.45)]), "vi");
        assert_eq!(choose_lid_language("vi", "en", &[("vi", 0.90), ("en", 0.10)]), "vi");
        assert_eq!(choose_lid_language("vi", "en", &[]), "vi");
    }

    #[test]
    fn refinement_restores_diacritics_and_mixed_spelling_without_hijacking_unrelated_completions() {
        // 1. Exact diacritic restoration
        assert_eq!(
            pick_best_refinement(
                "cach nau pho bo",
                &["cách nấu phở bò".into(), "cách nấu phở bò hà nội ngon nhất".into()]
            ),
            Some("cách nấu phở bò".into())
        );

        // 2. Mixed Vietnamese + English typo correction
        assert_eq!(
            pick_best_refinement(
                "review iphon 16 pro",
                &["review iphone 16 pro".into(), "review iphone 16 pro max camera test".into()]
            ),
            Some("review iphone 16 pro".into())
        );

        // 3. Must NOT hijack a short query with a much longer unrelated autocomplete suffix
        assert_eq!(
            pick_best_refinement(
                "nhạc trẻ",
                &["nhạc trẻ remix 2026 hay nhất".into(), "nhạc trẻ tiktok".into()]
            ),
            None
        );
    }
}
