//! On-device voice search powered by `tinyasr` + `cpal`.
#![cfg_attr(not(feature = "voice-search"), allow(dead_code, unused_imports))]

pub mod audio;
pub mod catalog;
pub mod models;
pub mod session;

use gpui_kit::{App, Context, EventEmitter, Task, Window};
use parking_lot::Mutex;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};

pub const fn is_supported() -> bool {
    cfg!(feature = "voice-search")
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum VoiceUiStatus {
    #[default]
    Idle,
    Downloading { pack_id: &'static str, progress: f32 },
    Loading,
    Listening { level: f32 },
    Processing,
}

impl VoiceUiStatus {
    pub fn is_active(self) -> bool {
        !matches!(self, Self::Idle)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VoiceOutcome {
    MicStarted,
    Partial(String),
    Submit(String),
    Cancelled,
    Error(String),
}

/// Per-window GPUI entity holding the live voice-search session state so mic level
/// pulses and download progress only notify observers of this entity.
pub struct VoiceSearchState {
    status: VoiceUiStatus,
    primary_asr: &'static str,
    lang_label: &'static str,
    secondary_label: Option<&'static str>,
    detected_lang_label: Option<&'static str>,
    draft: session::VoiceDraft,
    suggestions: Vec<String>,
    cancel: Option<Arc<AtomicBool>>,
    manual_stop: Option<Arc<AtomicBool>>,
    _session_task: Option<Task<()>>,
    _idle_sweep_task: Option<Task<()>>,
}

impl EventEmitter<VoiceOutcome> for VoiceSearchState {}

impl VoiceSearchState {
    pub fn new() -> Self {
        Self {
            status: VoiceUiStatus::Idle,
            primary_asr: "",
            lang_label: "",
            secondary_label: None,
            detected_lang_label: None,
            draft: session::VoiceDraft::default(),
            suggestions: Vec::new(),
            cancel: None,
            manual_stop: None,
            _session_task: None,
            _idle_sweep_task: None,
        }
    }

    pub fn status(&self) -> VoiceUiStatus {
        self.status
    }

    pub fn primary_asr(&self) -> &'static str {
        self.primary_asr
    }

    pub fn lang_label(&self) -> &'static str {
        self.detected_lang_label.unwrap_or(self.lang_label)
    }

    pub fn secondary_label(&self) -> Option<&'static str> {
        self.secondary_label
    }

    pub fn draft(&self) -> &session::VoiceDraft {
        &self.draft
    }

    pub fn suggestions(&self) -> &[String] {
        &self.suggestions
    }

    pub fn is_active(&self) -> bool {
        self.status.is_active()
    }

    pub fn is_listening(&self) -> bool {
        matches!(self.status, VoiceUiStatus::Listening { .. })
    }

    /// Triggers immediate finalization + submit when currently listening.
    pub fn finish_now(&mut self, cx: &mut Context<Self>) {
        if matches!(self.status, VoiceUiStatus::Listening { .. })
            && let Some(stop) = &self.manual_stop
        {
            stop.store(true, Ordering::SeqCst);
            self.status = VoiceUiStatus::Processing;
            cx.notify();
        }
    }

    /// Immediately picks a YouTube suggestion chip from `VoiceOverlay`, cancelling the active
    /// mic session and submitting the selected query.
    pub fn pick_suggestion(&mut self, query: String, cx: &mut Context<Self>) {
        self.cancel(cx);
        cx.emit(VoiceOutcome::Submit(query));
    }

    /// Switches `Settings::voice_search_lang` from a quick pill in `VoiceOverlay` and restarts
    /// the listening session immediately in the chosen language.
    pub fn switch_language_and_restart(&mut self, lang_code: String, window: &mut Window, cx: &mut Context<Self>) {
        crate::store::update_settings(|s| s.voice_search_lang = lang_code);
        self.cancel(cx);
        self.toggle(window, cx);
    }

    /// Cancels an active download or listening session immediately without submitting.
    pub fn cancel(&mut self, cx: &mut Context<Self>) {
        if let Some(c) = self.cancel.take() {
            c.store(true, Ordering::SeqCst);
        }
        self.manual_stop = None;
        self._session_task = None;
        self.draft = session::VoiceDraft::default();
        self.suggestions.clear();
        self.detected_lang_label = None;
        if self.status != VoiceUiStatus::Idle {
            self.status = VoiceUiStatus::Idle;
            cx.notify();
        }
    }

    /// Toggles voice search:
    /// - Idle -> start downloading (if needed) + listening
    /// - Listening -> finish immediately and submit recognized speech
    /// - Downloading / Loading / Processing -> cancel
    ///
    /// Outcomes are emitted via GPUI's `EventEmitter<VoiceOutcome>` effect queue so
    /// subscribers (e.g. `AppView`) never execute re-entrantly while `VoiceSearchState`
    /// or `AppView` is leased.
    pub fn toggle(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        #[cfg(not(feature = "voice-search"))]
        {
            let _ = (window, cx);
            return;
        }

        #[cfg(feature = "voice-search")]
        {
            match self.status {
                VoiceUiStatus::Listening { .. } => {
                    if let Some(stop) = &self.manual_stop {
                        stop.store(true, Ordering::SeqCst);
                        self.status = VoiceUiStatus::Processing;
                        cx.notify();
                    }
                    return;
                }
                VoiceUiStatus::Downloading { .. } | VoiceUiStatus::Loading | VoiceUiStatus::Processing => {
                    self.cancel(cx);
                    cx.emit(VoiceOutcome::Cancelled);
                    return;
                }
                VoiceUiStatus::Idle => {}
            }

            let settings = crate::store::settings_snapshot();
            let (pack, asr_lang, lang_label) = catalog::resolve_voice_target(&settings.voice_search_lang, settings.app_language);
            let secondary = catalog::resolve_secondary_target(asr_lang, &settings.voice_search_secondary_lang);
            let target = session::SessionTarget {
                primary_pack: pack.id,
                primary_asr: asr_lang,
                secondary: secondary.map(|(p, a, l)| (p.id, a, l)),
                auto_correct: settings.voice_search_auto_correct,
            };
            let cancel = Arc::new(AtomicBool::new(false));
            let manual_stop = Arc::new(AtomicBool::new(false));
            let (tx, mut rx) = futures::channel::mpsc::unbounded();

            self.primary_asr = asr_lang;
            self.lang_label = lang_label;
            self.secondary_label = secondary.map(|(_, _, l)| l);
            self.detected_lang_label = None;
            self.draft = session::VoiceDraft::default();
            self.suggestions.clear();
            self.cancel = Some(Arc::clone(&cancel));
            self.manual_stop = Some(Arc::clone(&manual_stop));
            self._idle_sweep_task = None;
            let ready = models::is_pack_ready(pack.id)
                && secondary.is_none_or(|(sp, _, _)| {
                    sp.id == pack.id || (models::is_lid_installed() && models::is_pack_ready(sp.id))
                });
            self.status = if ready {
                VoiceUiStatus::Loading
            } else {
                VoiceUiStatus::Downloading { pack_id: pack.id, progress: 0.0 }
            };
            cx.notify();

            session::spawn_voice_session(target, cancel, manual_stop, tx);

            self._session_task = Some(cx.spawn_in(window, async move |this, cx| {
                use futures::StreamExt;
                while let Some(msg) = rx.next().await {
                    let mut terminal = false;
                    let res = this.update_in(cx, |state, _window, cx| match msg {
                        session::WorkerMessage::Downloading { pack_id, progress } => {
                            state.status = VoiceUiStatus::Downloading { pack_id, progress };
                            cx.notify();
                        }
                        session::WorkerMessage::Loading => {
                            state.status = VoiceUiStatus::Loading;
                            cx.notify();
                        }
                        session::WorkerMessage::MicStarted => {
                            state.draft = session::VoiceDraft::default();
                            state.suggestions.clear();
                            state.detected_lang_label = None;
                            state.status = VoiceUiStatus::Listening { level: 0.0 };
                            cx.notify();
                            cx.emit(VoiceOutcome::MicStarted);
                        }
                        session::WorkerMessage::Level(level) => {
                            if matches!(state.status, VoiceUiStatus::Listening { .. }) {
                                state.status = VoiceUiStatus::Listening { level };
                                cx.notify();
                            }
                        }
                        session::WorkerMessage::Partial(draft) => {
                            let full = draft.full.clone();
                            state.draft = draft;
                            cx.notify();
                            cx.emit(VoiceOutcome::Partial(full));
                        }
                        session::WorkerMessage::Suggestions(list) => {
                            if state.suggestions != list {
                                state.suggestions = list;
                                cx.notify();
                            }
                        }
                        session::WorkerMessage::DetectedLanguage(label) => {
                            state.detected_lang_label = Some(label);
                            cx.notify();
                        }
                        session::WorkerMessage::Processing => {
                            state.status = VoiceUiStatus::Processing;
                            cx.notify();
                        }
                        session::WorkerMessage::Final(query) => {
                            terminal = true;
                            state.finish_session(cx);
                            cx.emit(VoiceOutcome::Submit(query));
                        }
                        session::WorkerMessage::Cancelled => {
                            terminal = true;
                            state.finish_session(cx);
                            cx.emit(VoiceOutcome::Cancelled);
                        }
                        session::WorkerMessage::Error(err) => {
                            terminal = true;
                            state.finish_session(cx);
                            cx.emit(VoiceOutcome::Error(err));
                        }
                    });
                    if res.is_err() || terminal {
                        break;
                    }
                }
            }));
        }
    }

    #[cfg(feature = "voice-search")]
    fn finish_session(&mut self, cx: &mut Context<Self>) {
        self.cancel = None;
        self.manual_stop = None;
        self.draft = session::VoiceDraft::default();
        self.suggestions.clear();
        self.detected_lang_label = None;
        self.status = VoiceUiStatus::Idle;
        self.schedule_idle_sweep(cx);
        cx.notify();
    }

    #[cfg(feature = "voice-search")]
    fn schedule_idle_sweep(&mut self, cx: &mut Context<Self>) {
        self._idle_sweep_task = Some(cx.spawn(async move |_, cx| {
            cx.background_executor().timer(models::IDLE_TTL).await;
            models::sweep_idle_models();
        }));
    }
}

impl Drop for VoiceSearchState {
    fn drop(&mut self) {
        if let Some(c) = self.cancel.take() {
            c.store(true, Ordering::SeqCst);
        }
    }
}

// ───────────────────────── Settings pack download manager ─────────────────────────

struct PackDlEntry {
    progress: f32,
    cancel: Arc<AtomicBool>,
}

fn pack_downloads() -> &'static Mutex<HashMap<&'static str, PackDlEntry>> {
    static MAP: OnceLock<Mutex<HashMap<&'static str, PackDlEntry>>> = OnceLock::new();
    MAP.get_or_init(Default::default)
}

pub fn pack_download_progress(pack_id: &str) -> Option<f32> {
    pack_downloads().lock().get(pack_id).map(|e| e.progress)
}

pub fn cancel_pack_download(pack_id: &str) {
    if let Some(entry) = pack_downloads().lock().get(pack_id) {
        entry.cancel.store(true, Ordering::SeqCst);
    }
}

/// Downloads a language pack (and Silero VAD if missing) from Settings in the background,
/// notifying visible pages on progress and completion.
pub fn download_pack_in_background(pack_id: &'static str, cx: &mut App) {
    #[cfg(not(feature = "voice-search"))]
    {
        let _ = (pack_id, cx);
        return;
    }

    #[cfg(feature = "voice-search")]
    {
        let cancel = Arc::new(AtomicBool::new(false));
        {
            let mut map = pack_downloads().lock();
            if map.contains_key(pack_id) {
                return;
            }
            map.insert(pack_id, PackDlEntry { progress: 0.0, cancel: Arc::clone(&cancel) });
        }
        crate::ui::app::notify_visible_pages(cx);

        let (tx, mut rx) = futures::channel::mpsc::unbounded::<Result<f32, String>>();
        let cancel_worker = Arc::clone(&cancel);
        let _ = std::thread::Builder::new()
            .name("voice-pack-dl".into())
            .spawn(move || {
                let mut last_pct = -1.0_f32;
                let tx_prog = tx.clone();
                let res = models::ensure_downloaded(pack_id, &cancel_worker, move |p| {
                    if (p - last_pct).abs() >= 0.02 || p >= 1.0 {
                        last_pct = p;
                        let _ = tx_prog.unbounded_send(Ok(p));
                    }
                });
                match res {
                    Ok(_) => {
                        let _ = tx.unbounded_send(Ok(2.0)); // sentinel: done
                    }
                    Err(e) => {
                        let msg = if cancel_worker.load(Ordering::Relaxed) {
                            String::new()
                        } else {
                            e.to_string()
                        };
                        let _ = tx.unbounded_send(Err(msg));
                    }
                }
            });

        cx.spawn(async move |cx| {
            use futures::StreamExt;
            while let Some(ev) = rx.next().await {
                match ev {
                    Ok(p) if p > 1.5 => {
                        pack_downloads().lock().remove(pack_id);
                        cx.update(|cx| {
                            crate::ui::toast(cx, crate::i18n::t("Voice model downloaded"));
                            crate::ui::app::notify_visible_pages(cx);
                        });
                        break;
                    }
                    Ok(p) => {
                        if let Some(entry) = pack_downloads().lock().get_mut(pack_id) {
                            entry.progress = p;
                        }
                        cx.update(crate::ui::app::notify_visible_pages);
                    }
                    Err(err) => {
                        pack_downloads().lock().remove(pack_id);
                        cx.update(|cx| {
                            if !err.is_empty() {
                                crate::ui::toast(cx, err);
                            }
                            crate::ui::app::notify_visible_pages(cx);
                        });
                        break;
                    }
                }
            }
        })
        .detach();
    }
}
