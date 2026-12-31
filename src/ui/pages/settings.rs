use crate::api::services::SB_CATEGORIES;
use crate::i18n::{AppLanguage, t, tf};
use crate::store::{self, Settings};
use crate::ui::widgets::*;
use crate::ui::*;
use gpui_kit::component::input::{Input, InputEvent, InputState};

#[derive(Clone, Copy, PartialEq)]
enum Section {
    General,
    Player,
    Captions,
    Feeds,
    SponsorBlock,
    Shortcuts,
    Downloads,
    PrivacyNetwork,
}

const SECTIONS: &[(Section, &str, &str)] = &[
    (Section::General, "General & appearance", "palette"),
    (Section::Player, "Player", "circle-play"),
    (Section::Captions, "Captions & translation", "captions"),
    (Section::Feeds, "Feeds & filters", "funnel"),
    (Section::SponsorBlock, "SponsorBlock & DeArrow", "shield-check"),
    (Section::Shortcuts, "Keyboard shortcuts", "keyboard"),
    (Section::Downloads, "Downloads & offline", "download"),
    (Section::PrivacyNetwork, "Privacy, network & data", "lock"),
];

pub struct SettingsPage {
    section: Section,
    focus: FocusHandle,
    recording: Option<crate::shortcuts::Action>,
    scroll: ScrollHandle,
    inputs: Vec<(&'static str, &'static str, Entity<InputState>)>,
    keyword: Entity<InputState>,
    ytdlp_version: Option<String>,
    /// whether FFmpeg was found (None until checked)
    ffmpeg_found: Option<bool>,
    /// external media players detected on this machine (populated asynchronously)
    detected_players: Vec<crate::downloads::DetectedPlayer>,
    /// downloads::tools_generation() when the tools were last looked for
    tools_gen: u64,
    /// open dropdown (by id) and when the last one closed (an outside click closes it
    /// right before the button's own click would reopen it)
    open_dd: Option<&'static str>,
    dd_other_langs: bool,
    dd_closed_at: std::time::Instant,
    dd_rects: std::rc::Rc<std::cell::RefCell<std::collections::HashMap<&'static str, Bounds<Pixels>>>>,
    dd_scroll: ScrollHandle,
    dd_scroll_pending: std::cell::Cell<bool>,
    dd_opened_scroll_y: Pixels,
    dd_clip: std::cell::Cell<Option<Bounds<Pixels>>>,
    dd_overlay: std::cell::RefCell<Option<AnyElement>>,
    rem_size: std::cell::Cell<Pixels>,
    cap_drag: Option<u32>,
    cap_bounds: std::rc::Rc<std::cell::Cell<Bounds<Pixels>>>,
    bg_opacity_drag: Option<f32>,
    bg_opacity_bounds: std::rc::Rc<std::cell::Cell<Bounds<Pixels>>>,
    show_layer_opacity: bool,
    layer_opacity_drag: Option<(crate::theme::OpacityLayer, f32)>,
    layer_opacity_bounds: [std::rc::Rc<std::cell::Cell<Bounds<Pixels>>>; 5],
    theme_slot: Option<crate::theme::ThemeSlot>,
    theme_drag: Option<(crate::theme::ThemeSlot, u8, Hsla)>,
    theme_slider_bounds: [std::rc::Rc<std::cell::Cell<Bounds<Pixels>>>; 4],
    theme_hex: Entity<InputState>,
    theme_hex_error: bool,
    search: Entity<InputState>,
    /// SponsorBlock contribution stats for the private ID (None while loading)
    sb_stats: Option<Result<crate::api::services::SbUserInfo, String>>,
    sb_serial: u64,
    data_counts: (usize, usize, usize),
    counts_gen: Option<u64>,
    counts_requested: Option<u64>,
    voice_packs_bytes: std::collections::HashMap<&'static str, u64>,
    voice_vad_ready: bool,
    voice_lid_bytes: Option<u64>,
    voice_gen: Option<u64>,
    voice_requested: Option<u64>,
    _subs: Vec<Subscription>,
}

type Setter = fn(&mut Settings, String);

impl SettingsPage {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let s = store::settings_snapshot();
        let fields: Vec<(&'static str, String, &'static str, Setter)> = vec![
            ("region", s.region.clone(), "US", |s, v| s.region = v.to_uppercase()),
            ("language", s.language.clone(), "en", |s, v| s.language = v),
            ("sb_server", s.sponsorblock_server.clone(), "https://sponsor.ajay.app", |s, v| s.sponsorblock_server = v),
            ("ytdlp", s.ytdlp_path.clone(), "yt-dlp (from PATH)", |s, v| s.ytdlp_path = v),
            ("ffmpeg", s.ffmpeg_path.clone(), "ffmpeg (from PATH)", |s, v| s.ffmpeg_path = v),
            ("proxy", s.proxy.clone(), "e.g. socks5://127.0.0.1:9050 or http://host:port", |s, v| s.proxy = v),
            ("external", s.external_player.clone(), "Automatic", |s, v| s.external_player = v),
            ("download_dir", s.download_dir.clone(), "Download folder", |s, v| {
                s.download_dir = v;
                if !s.download_dir.is_empty() {
                    s.download_dir_chosen = true;
                }
            }),
            ("download_name", s.download_name.clone(), "{title} [{id}]", |s, v| s.download_name = v),
            ("captions_lang", s.captions_lang.clone(), "en", |s, v| s.captions_lang = v),
            ("sb_min", format!("{}", s.sb_min_duration), "0", |s, v| s.sb_min_duration = v.parse().unwrap_or(0.0)),
            ("sb_user_id", s.sb_user_id.clone(), "Paste your private user ID", |s, v| s.sb_user_id = v),
            ("offline_warn_percent", s.offline_warn_percent.to_string(), "0 - 99", |s, v| {
                let n = v.trim_end_matches('%').trim().parse::<u8>().unwrap_or(0);
                s.offline_warn_percent = if n == 0 { 0 } else { n.clamp(1, 99) };
            }),
            ("offline_lock_percent", s.offline_lock_percent.to_string(), "0 - 99", |s, v| {
                let n = v.trim_end_matches('%').trim().parse::<u8>().unwrap_or(0);
                s.offline_lock_percent = if n == 0 { 0 } else { n.clamp(1, 99) };
            }),
        ];
        let mut inputs = Vec::new();
        let mut subs = Vec::new();
        for (key, val, ph, setter) in fields {
            let st = cx.new(|cx| {
                let mut i = InputState::new(window, cx).placeholder(t(ph));
                i.set_value(val, window, cx);
                i
            });
            subs.push(cx.subscribe_in(&st, window, move |this: &mut Self, st, ev: &InputEvent, _, cx| {
                if matches!(ev, InputEvent::Blur | InputEvent::PressEnter { .. }) {
                    let v = st.read(cx).value().trim().to_string();
                    let changed = key == "sb_user_id" && v != store::settings_snapshot().sb_user_id;
                    store::update_settings(|s| setter(s, v));
                    if key == "ytdlp" || key == "ffmpeg" {
                        crate::api::streams::reset_ytdlp_cache();
                        this.check_tools(cx);
                    }
                    if changed {
                        this.load_sb_stats(cx);
                    }
                    if matches!(ev, InputEvent::PressEnter { .. }) {
                        toast(cx, t("Saved"));
                    }
                }
            }));
            inputs.push((key, ph, st));
        }
        let keyword = cx.new(|cx| InputState::new(window, cx).placeholder(t("Add a keyword and press Enter")));
        subs.push(cx.subscribe_in(&keyword, window, |_, st, ev: &InputEvent, window, cx| {
            if let InputEvent::PressEnter { .. } = ev {
                let v = st.read(cx).value().trim().to_string();
                if !v.is_empty() {
                    store::update_settings(|s| {
                        if !s.blocked_keywords.contains(&v) {
                            s.blocked_keywords.push(v)
                        }
                    });
                    st.update(cx, |i, cx| i.set_value("", window, cx));
                    cx.refresh_windows();
                }
            }
        }));
        let search = cx.new(|cx| InputState::new(window, cx).placeholder(t("Search settings")));
        subs.push(cx.subscribe_in(&search, window, |_, _, ev: &InputEvent, _, cx| {
            if matches!(ev, InputEvent::Change) {
                cx.notify();
            }
        }));
        let theme_hex = cx.new(|cx| InputState::new(window, cx).placeholder("#RRGGBB"));
        subs.push(cx.subscribe_in(&theme_hex, window, |this: &mut Self, st, ev: &InputEvent, window, cx| {
            match ev {
                InputEvent::Change => {
                    let raw = st.read(cx).value().to_string();
                    this.theme_hex_error = !raw.trim().is_empty() && crate::theme::parse_hex_rgba(&raw).is_none();
                    cx.notify();
                }
                InputEvent::PressEnter { .. } => {
                    let raw = st.read(cx).value().to_string();
                    this.apply_hex_input(&raw, window, cx);
                }
                _ => {}
            }
        }));
        let mut page = Self {
            section: Section::General,
            focus: cx.focus_handle(),
            recording: None,
            scroll: ScrollHandle::new(),
            inputs,
            keyword,
            ytdlp_version: None,
            ffmpeg_found: None,
            detected_players: Vec::new(),
            tools_gen: crate::downloads::tools_generation(),
            open_dd: None,
            dd_other_langs: false,
            dd_closed_at: std::time::Instant::now() - std::time::Duration::from_secs(5),
            dd_rects: std::rc::Rc::new(std::cell::RefCell::new(std::collections::HashMap::new())),
            dd_scroll: ScrollHandle::new(),
            dd_scroll_pending: std::cell::Cell::new(false),
            dd_opened_scroll_y: px(0.),
            dd_clip: std::cell::Cell::new(None),
            dd_overlay: std::cell::RefCell::new(None),
            rem_size: std::cell::Cell::new(px(16.)),
            cap_drag: None,
            cap_bounds: std::rc::Rc::new(std::cell::Cell::new(Bounds::default())),
            bg_opacity_drag: None,
            bg_opacity_bounds: std::rc::Rc::new(std::cell::Cell::new(Bounds::default())),
            show_layer_opacity: false,
            layer_opacity_drag: None,
            layer_opacity_bounds: std::array::from_fn(|_| std::rc::Rc::new(std::cell::Cell::new(Bounds::default()))),
            theme_slot: None,
            theme_drag: None,
            theme_slider_bounds: std::array::from_fn(|_| std::rc::Rc::new(std::cell::Cell::new(Bounds::default()))),
            theme_hex,
            theme_hex_error: false,
            search,
            sb_stats: None,
            sb_serial: 0,
            data_counts: (0, 0, 0),
            counts_gen: None,
            counts_requested: None,
            voice_packs_bytes: std::collections::HashMap::new(),
            voice_vad_ready: false,
            voice_lid_bytes: None,
            voice_gen: None,
            voice_requested: None,
            _subs: subs,
        };
        page.load_sb_stats(cx);
        page.check_tools(cx);
        page.ensure_data_counts(cx);
        page.ensure_voice_packs(cx);
        page.section = Section::General;
        page
    }

    fn ensure_voice_packs(&mut self, cx: &mut Context<Self>) {
        if !crate::voice_search::is_supported() {
            return;
        }
        let generation = crate::voice_search::models::models_generation();
        if self.voice_gen == Some(generation) || self.voice_requested == Some(generation) {
            return;
        }
        self.voice_requested = Some(generation);
        cx.spawn(async move |this, cx| {
            let (vad_ready, lid_bytes, map) = cx
                .background_executor()
                .spawn(async move {
                    let vad = crate::voice_search::models::is_vad_installed();
                    let lid = crate::voice_search::models::installed_lid_bytes();
                    let mut map = std::collections::HashMap::new();
                    for pack in crate::voice_search::catalog::PACKS {
                        if let Some(bytes) = crate::voice_search::models::installed_pack_bytes(pack.id) {
                            map.insert(pack.id, bytes);
                        }
                    }
                    (vad, lid, map)
                })
                .await;
            let _ = this.update(cx, |t, cx| {
                if t.voice_requested == Some(generation) {
                    t.voice_requested = None;
                }
                if t.voice_gen.is_none_or(|g| g <= generation) {
                    t.voice_vad_ready = vad_ready;
                    t.voice_lid_bytes = lid_bytes;
                    t.voice_packs_bytes = map;
                    t.voice_gen = Some(generation);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn voice_language(&self, current: &str, app_lang: AppLanguage, cx: &mut Context<Self>) -> AnyElement {
        let (_, _, auto_resolved_label) = crate::voice_search::catalog::resolve_voice_target("", app_lang);
        let auto_label = t("Automatic (follow app language)").to_string();
        let mut label = if current.trim().is_empty() {
            format!("{auto_label} — {auto_resolved_label}")
        } else {
            String::new()
        };
        let mut items = Vec::with_capacity(crate::voice_search::catalog::LANGUAGE_OPTIONS.len() + 1);
        items.push((
            auto_label,
            auto_resolved_label.to_string(),
            current.trim().is_empty(),
            String::new(),
        ));
        for opt in crate::voice_search::catalog::LANGUAGE_OPTIONS {
            let selected = current.eq_ignore_ascii_case(opt.code);
            if selected {
                label = opt.label.to_string();
            }
            items.push((
                opt.label.to_string(),
                opt.pack_id.to_string(),
                selected,
                opt.code.to_string(),
            ));
        }
        if label.is_empty() {
            label = format!("{} — {auto_resolved_label}", t("Automatic (follow app language)"));
        }
        self.select("voice-lang", label, 300., items, |s, v| s.voice_search_lang = v, cx)
    }

    fn voice_secondary_language(&self, current: &str, primary_asr: &str, cx: &mut Context<Self>) -> AnyElement {
        let trimmed = current.trim();
        let auto_label = t("Automatic (English)").to_string();
        let auto_sub = if primary_asr.eq_ignore_ascii_case("en") {
            t("Off").to_string()
        } else {
            "English".to_string()
        };
        let off_label = t("Off (single language)").to_string();
        let mut label = if trimmed.is_empty() {
            format!("{auto_label} — {auto_sub}")
        } else if trimmed.eq_ignore_ascii_case(crate::voice_search::catalog::SECONDARY_OFF) {
            off_label.clone()
        } else {
            String::new()
        };
        let mut items = Vec::with_capacity(crate::voice_search::catalog::LANGUAGE_OPTIONS.len() + 2);
        items.push((auto_label, auto_sub, trimmed.is_empty(), String::new()));
        items.push((
            off_label,
            String::new(),
            trimmed.eq_ignore_ascii_case(crate::voice_search::catalog::SECONDARY_OFF),
            crate::voice_search::catalog::SECONDARY_OFF.to_string(),
        ));
        for opt in crate::voice_search::catalog::LANGUAGE_OPTIONS {
            if opt.asr_lang.eq_ignore_ascii_case(primary_asr) {
                continue;
            }
            let selected = trimmed.eq_ignore_ascii_case(opt.code);
            if selected {
                label = opt.label.to_string();
            }
            items.push((
                opt.label.to_string(),
                opt.pack_id.to_string(),
                selected,
                opt.code.to_string(),
            ));
        }
        if label.is_empty() {
            label = t("Automatic (English)").to_string();
        }
        self.select("voice-sec-lang", label, 300., items, |s, v| s.voice_search_secondary_lang = v, cx)
    }

    fn render_voice_search_group(&self, s: &Settings, cx: &mut Context<Self>) -> Option<Div> {
        if !crate::voice_search::is_supported() {
            return None;
        }
        let p = pal(cx);
        let (active_pack, primary_asr, _) = crate::voice_search::catalog::resolve_voice_target(&s.voice_search_lang, s.app_language);
        let secondary_target = crate::voice_search::catalog::resolve_secondary_target(primary_asr, &s.voice_search_secondary_lang);
        let secondary_pack_id = secondary_target.map(|(pack, _, _)| pack.id).filter(|&id| id != active_pack.id);
        let models_dir = crate::voice_search::models::models_dir();
        let models_dir_display = models_dir.display().to_string();
        let vad_ready = self.voice_vad_ready;

        // Show active primary pack, then distinct secondary pack (if bilingual), followed by other installed/downloading packs.
        let mut shown_packs: Vec<&'static crate::voice_search::catalog::VoicePack> = vec![active_pack];
        if let Some((sec_pack, _, _)) = secondary_target
            && sec_pack.id != active_pack.id
        {
            shown_packs.push(sec_pack);
        }
        for pack in crate::voice_search::catalog::PACKS {
            if !shown_packs.iter().any(|existing| existing.id == pack.id)
                && (self.voice_packs_bytes.contains_key(pack.id)
                    || crate::voice_search::pack_download_progress(pack.id).is_some())
            {
                shown_packs.push(pack);
            }
        }

        let mut pack_rows = div().flex().flex_col().gap_2().w_full();
        for pack in shown_packs {
            let pack_id = pack.id;
            let is_active = pack_id == active_pack.id;
            let is_secondary = secondary_pack_id == Some(pack_id);
            let installed_bytes = self.voice_packs_bytes.get(pack_id).copied();
            let dl_progress = crate::voice_search::pack_download_progress(pack_id);
            let ready = vad_ready && installed_bytes.is_some();

            let status_text = if let Some(prog) = dl_progress {
                let pct = (prog.clamp(0.0, 1.0) * 100.0).round() as u32;
                tf!("Downloading… {0}%", pct)
            } else if let Some(bytes) = installed_bytes {
                let mb = bytes as f64 / (1024.0 * 1024.0);
                if ready {
                    tf!("Installed ({0} MB)", format_args!("{mb:.1}"))
                } else {
                    tf!("Missing VAD ({0} MB)", format_args!("{mb:.1}"))
                }
            } else {
                t("Not downloaded (~35 MB)").to_string()
            };

            let action_el: AnyElement = if dl_progress.is_some() {
                div()
                    .id(SharedString::from(format!("vs-cancel-{pack_id}")))
                    .px_2p5()
                    .py_1()
                    .rounded(p.metrics.radius_control)
                    .bg(p.surface_3)
                    .border_1()
                    .border_color(p.border_subtle)
                    .text_xs()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(p.text_primary)
                    .cursor_pointer()
                    .hover(move |st| st.bg(p.hover))
                    .child(t("Cancel").to_string())
                    .on_click(move |_, _, _| {
                        crate::voice_search::cancel_pack_download(pack_id);
                    })
                    .into_any_element()
            } else if ready {
                div()
                    .id(SharedString::from(format!("vs-del-{pack_id}")))
                    .flex()
                    .items_center()
                    .gap_1()
                    .px_2p5()
                    .py_1()
                    .rounded(p.metrics.radius_control)
                    .bg(p.surface_3)
                    .border_1()
                    .border_color(p.border_subtle)
                    .text_xs()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(p.text_secondary)
                    .cursor_pointer()
                    .hover(move |st| st.bg(p.hover).text_color(p.text_primary))
                    .child(icon("trash-2").size_3p5().text_color(p.text_secondary))
                    .child(t("Delete").to_string())
                    .on_click(move |_, _, cx| {
                        match crate::voice_search::models::delete_pack(pack_id) {
                            Ok(()) => {
                                toast(cx, t("Voice model deleted"));
                                crate::ui::app::notify_visible_pages(cx);
                            }
                            Err(e) => toast(cx, e.to_string()),
                        }
                    })
                    .into_any_element()
            } else {
                div()
                    .id(SharedString::from(format!("vs-dl-{pack_id}")))
                    .flex()
                    .items_center()
                    .gap_1()
                    .px_2p5()
                    .py_1()
                    .rounded(p.metrics.radius_control)
                    .bg(p.accent)
                    .text_xs()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(white())
                    .cursor_pointer()
                    .hover(|st| st.opacity(0.9))
                    .child(icon("download").size_3p5().text_color(white()))
                    .child(t("Download").to_string())
                    .on_click(move |_, _, cx| {
                        crate::voice_search::download_pack_in_background(pack_id, cx);
                    })
                    .into_any_element()
            };

            pack_rows = pack_rows.child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_3()
                    .px_3()
                    .py_2()
                    .rounded(p.metrics.radius_control)
                    .bg(p.surface_1)
                    .border_1()
                    .border_color(if is_active { p.accent.opacity(0.45) } else { p.border_subtle })
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .min_w_0()
                            .gap_0p5()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .child(div().text_sm().font_weight(FontWeight::MEDIUM).text_color(p.text_primary).child(pack.label))
                                    .when(is_active, |d| {
                                        d.child(
                                            div()
                                                .px_1p5()
                                                .py_0p5()
                                                .rounded_sm()
                                                .bg(p.accent.opacity(0.16))
                                                .text_xs()
                                                .font_weight(FontWeight::MEDIUM)
                                                .text_color(p.accent)
                                                .child(t("Active").to_string()),
                                        )
                                    })
                                    .when(is_secondary, |d| {
                                        d.child(
                                            div()
                                                .px_1p5()
                                                .py_0p5()
                                                .rounded_sm()
                                                .bg(p.surface_3)
                                                .border_1()
                                                .border_color(p.border_subtle)
                                                .text_xs()
                                                .font_weight(FontWeight::MEDIUM)
                                                .text_color(p.text_secondary)
                                                .child(t("Secondary").to_string()),
                                        )
                                    }),
                            )
                            .child(div().text_xs().text_color(p.text_secondary).child(format!("{pack_id}.tzf · {status_text}"))),
                    )
                    .child(div().flex_none().child(action_el)),
            );
        }

        let lid_status: Option<AnyElement> = (secondary_pack_id.is_some() || self.voice_lid_bytes.is_some()).then(|| {
            let status = if let Some(bytes) = self.voice_lid_bytes {
                let mb = bytes as f64 / (1024.0 * 1024.0);
                tf!("Installed ({0} MB)", format_args!("{mb:.1}"))
            } else {
                t("Not downloaded (~4.4 MB)").to_string()
            };
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap_2()
                .px_3()
                .py_1p5()
                .rounded(p.metrics.radius_control)
                .bg(p.surface_1)
                .border_1()
                .border_color(p.border_subtle)
                .child(div().text_xs().text_color(p.text_secondary).child(format!("tinylid.bin · {status}")))
                .into_any_element()
        });

        let dir_for_open = models_dir.clone();
        let footer = div()
            .flex()
            .items_center()
            .justify_between()
            .flex_wrap()
            .gap_2()
            .pt_1()
            .child(div().text_xs().text_color(p.text_muted).truncate().child(models_dir_display))
            .child(
                pill("voice-open-dir", Some("folder-open"), "Open folder", cx).on_click(move |_, _, cx| {
                    let _ = std::fs::create_dir_all(&dir_for_open);
                    if let Err(e) = open::that_detached(&dir_for_open) {
                        toast(cx, e.to_string());
                    }
                }),
            );

        group(
            "Voice search",
            |c, cx| {
                c.child(row(
                    "Enable voice search",
                    "Show a microphone button in the search bar for on-device TinyASR speech recognition",
                    switch("voice-search-enabled", s.voice_search_enabled, |s, v| s.voice_search_enabled = v, cx),
                    cx,
                ))
                .child(row(
                    "Mute video while listening",
                    "Temporarily mute playing videos while the microphone is active",
                    switch("voice-search-mute", s.voice_search_mute_player, |s, v| s.voice_search_mute_player = v, cx),
                    cx,
                ))
                .child(row(
                    "Voice recognition language",
                    "Speech recognition model language (downloaded on demand)",
                    self.voice_language(&s.voice_search_lang, s.app_language, cx),
                    cx,
                ))
                .child(row(
                    "Bilingual auto-detect",
                    "Automatically detect a second spoken language using tinylid (~4.4 MB)",
                    self.voice_secondary_language(&s.voice_search_secondary_lang, primary_asr, cx),
                    cx,
                ))
                .child(row(
                    "Auto-correct with YouTube suggestions",
                    "Refine mixed-language queries and show quick suggestion chips while speaking",
                    switch("voice-search-autocorrect", s.voice_search_auto_correct, |s, v| s.voice_search_auto_correct = v, cx),
                    cx,
                ))
                .child(stacked_row(
                    "Voice model packs",
                    "Models are stored locally in the tinyasr folder (~35 MB per pack) and unloaded from RAM when idle",
                    div().flex().flex_col().gap_2().child(pack_rows).children(lid_status).child(footer),
                    cx,
                ))
            },
            cx,
        )
    }

    fn ensure_data_counts(&mut self, cx: &mut Context<Self>) {
        let generation = store::generation();
        if self.counts_gen == Some(generation) || self.counts_requested == Some(generation) {
            return;
        }
        self.counts_requested = Some(generation);
        cx.spawn(async move |this, cx| {
            let counts = cx.background_executor().spawn(async move { store::data_counts() }).await;
            let _ = this.update(cx, |t, cx| {
                if t.counts_requested == Some(generation) {
                    t.counts_requested = None;
                }
                if t.counts_gen.is_none_or(|g| g <= generation) {
                    t.data_counts = counts;
                    t.counts_gen = Some(generation);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Looks for yt-dlp and FFmpeg (again after either was downloaded).
    fn check_tools(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let v = blocking(|| {
                crate::api::streams::ytdlp_path().and_then(|p| {
                    let mut c = std::process::Command::new(p);
                    c.arg("--version");
                    crate::api::streams::hide_window(&mut c);
                    crate::api::http::output_with_timeout(&mut c, std::time::Duration::from_secs(5))
                        .ok()
                        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
                })
            })
            .await;
            let ff = blocking(|| crate::downloads::ffmpeg_path().is_some()).await;
            let players = blocking(crate::downloads::detect_players).await;
            let _ = this.update(cx, |t, cx| {
                t.ytdlp_version = v;
                t.ffmpeg_found = Some(ff);
                t.detected_players = players;
                cx.notify();
            });
        })
        .detach();
    }

    fn load_sb_stats(&mut self, cx: &mut Context<Self>) {
        let s = store::settings_snapshot();
        self.sb_serial += 1;
        let serial = self.sb_serial;
        self.sb_stats = None;
        if s.sb_user_id.trim().is_empty() {
            cx.notify();
            return;
        }
        let (server, id) = (s.sponsorblock_server.clone(), s.sb_user_id.clone());
        cx.spawn(async move |this, cx| {
            let r = blocking(move || crate::api::services::sponsor_user_info(&server, &id)).await;
            let _ = this.update(cx, |t, cx| {
                if t.sb_serial == serial {
                    t.sb_stats = Some(r.map_err(|e| crate::ui::friendly_error(&e.to_string())));
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }

    fn input(&self, key: &str) -> Entity<InputState> {
        self.inputs.iter().find(|(k, _, _)| *k == key).map(|(_, _, e)| e.clone()).unwrap()
    }

    fn on_shortcut_key(&mut self, ev: &KeyDownEvent, _window: &mut Window, cx: &mut Context<Self>) {
        let Some(action) = self.recording else { return };
        cx.stop_propagation();
        if crate::shortcuts::normalize_key_name(&ev.keystroke.key).eq_ignore_ascii_case("escape") {
            self.recording = None;
            cx.notify();
            return;
        }
        let Some(bind) = crate::shortcuts::KeyBind::from_event(ev) else { return };
        let canonical = bind.to_canonical();
        let display = bind.display();
        let mut cleared = None;
        store::update_settings(|s| {
            cleared = crate::shortcuts::set_binding(&mut s.shortcuts, action, &canonical);
        });
        self.recording = None;
        if let Some(other) = cleared {
            toast(cx, tf!("Assigned {0} to {1} (cleared from {2})", display, t(action.label()), t(other.label())));
        }
        cx.refresh_windows();
    }

    fn shortcuts(&self, cx: &mut Context<Self>) -> Div {
        use crate::shortcuts::{self, Category};
        let p = pal(cx);
        let s = store::settings_snapshot();
        let searching = QUERY.with(|q| !q.borrow().is_empty());
        let has_custom = !s.shortcuts.is_empty();
        let mut out = div().flex().flex_col().gap_5();

        if !searching {
            out = out.child(
                card(cx).child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .flex_wrap()
                        .gap_3()
                        .py_2()
                        .child(
                            div()
                                .text_xs()
                                .text_color(p.text2)
                                .child(t("Click a shortcut and press a new key combination. Press Esc to cancel.").to_string()),
                        )
                        .when(has_custom, |d| {
                            d.child(
                                pill("sc-reset-all", Some("rotate-ccw"), "Reset all to defaults", cx).on_click(cx.listener(|this, _, _, cx| {
                                    this.recording = None;
                                    store::update_settings(|s| shortcuts::reset_all(&mut s.shortcuts));
                                    toast(cx, t("Shortcuts reset to defaults"));
                                    cx.refresh_windows();
                                })),
                            )
                        }),
                ),
            );
        }

        for &cat in Category::ALL {
            let before = HITS.with(|h| h.get());
            let mut c = card(cx);
            for &action in shortcuts::ALL.iter().filter(|a| a.category() == cat) {
                let id = action.id();
                let is_rec = self.recording == Some(action);
                let binding = shortcuts::binding_for(&s.shortcuts, action);
                let display = shortcuts::display_for(&s.shortcuts, action);
                let custom = shortcuts::is_custom(&s.shortcuts, action);
                let label_text = if is_rec {
                    t("Press keys…").to_string()
                } else if display.is_empty() {
                    t("Unassigned").to_string()
                } else {
                    display.clone()
                };
                let key_btn = div()
                    .id(SharedString::from(format!("sc-bind-{id}")))
                    .flex()
                    .items_center()
                    .justify_center()
                    .min_w(px(96.))
                    .h_8()
                    .px_3()
                    .rounded_md()
                    .border_1()
                    .border_color(if is_rec { p.accent } else if custom { p.accent.opacity(0.6) } else { p.border })
                    .bg(if is_rec { p.accent } else { p.bg })
                    .hover(move |st| st.bg(if is_rec { p.accent } else { p.hover }))
                    .cursor_pointer()
                    .text_xs()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(if is_rec { white() } else if binding.is_empty() { p.text3 } else { p.text })
                    .child(label_text)
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(cx.listener(move |this, _, window, cx| {
                        if this.recording == Some(action) {
                            this.recording = None;
                        } else {
                            this.recording = Some(action);
                            window.focus(&this.focus, cx);
                        }
                        cx.notify();
                    }));

                let controls = div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .child(key_btn)
                    .when(custom, |d| {
                        d.child(
                            div()
                                .id(SharedString::from(format!("sc-reset-{id}")))
                                .flex()
                                .items_center()
                                .justify_center()
                                .size_8()
                                .rounded_md()
                                .cursor_pointer()
                                .hover(move |st| st.bg(p.hover))
                                .tooltip(|window, cx| component::tooltip::Tooltip::new(t("Reset")).build(window, cx))
                                .child(icon("rotate-ccw").size_4().text_color(p.text2))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.recording = None;
                                    let mut cleared = None;
                                    store::update_settings(|s| {
                                        cleared = shortcuts::reset_binding(&mut s.shortcuts, action);
                                    });
                                    if let Some(other) = cleared {
                                        let def = shortcuts::KeyBind::parse(action.default_binding()).map(|b| b.display()).unwrap_or_default();
                                        toast(cx, tf!("Assigned {0} to {1} (cleared from {2})", def, t(action.label()), t(other.label())));
                                    }
                                    cx.refresh_windows();
                                })),
                        )
                    })
                    .when(!binding.is_empty(), |d| {
                        d.child(
                            div()
                                .id(SharedString::from(format!("sc-clear-{id}")))
                                .flex()
                                .items_center()
                                .justify_center()
                                .size_8()
                                .rounded_md()
                                .cursor_pointer()
                                .hover(move |st| st.bg(p.hover))
                                .tooltip(|window, cx| component::tooltip::Tooltip::new(t("Clear")).build(window, cx))
                                .child(icon("x").size_4().text_color(p.text2))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.recording = None;
                                    store::update_settings(|s| shortcuts::clear_binding(&mut s.shortcuts, action));
                                    cx.refresh_windows();
                                })),
                        )
                    });

                c = c.child(shortcut_row(action.label(), &display, controls, cx));
            }
            let matched = !searching || HITS.with(|h| h.get()) > before;
            if matched {
                out = out.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_2()
                        .child(div().text_xs().font_weight(FontWeight::SEMIBOLD).text_color(p.text2).px_1().child(t(cat.title()).to_uppercase()))
                        .child(c),
                );
            }
        }

        const BUILTIN: &[(&str, &str)] = &[
            ("Play / pause (hold for 2x speed)", "Space"),
            ("Seek to 0%–90%", "0–9"),
            ("Start / end of video", "Home / End"),
            ("Switch to tab 1–9", "Ctrl+1–9"),
            ("Previous / next Short", "↑ / ↓"),
            ("Close menu / exit full screen / back", "Esc"),
        ];
        let before = HITS.with(|h| h.get());
        let mut builtin_card = card(cx);
        for &(label, keys) in BUILTIN {
            let badge = div()
                .flex()
                .items_center()
                .justify_center()
                .min_w(px(96.))
                .h_8()
                .px_3()
                .rounded_md()
                .bg(p.chip)
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .text_color(p.text2)
                .child(keys);
            builtin_card = builtin_card.child(shortcut_row(label, keys, badge, cx));
        }
        if !searching || HITS.with(|h| h.get()) > before {
            out = out.child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(div().text_xs().font_weight(FontWeight::SEMIBOLD).text_color(p.text2).px_1().child(t("Built-in shortcuts").to_uppercase()))
                    .child(builtin_card),
            );
        }
        out
    }
}

/// Applies a changed setting to the running app (theme, palette, current playback).
fn after_change(id: &str, window: &mut Window, cx: &mut App) {
    if id == "app-language" {
        crate::i18n::apply_component_locale();
        window.set_window_title(&format!("{} - TinyTube", t("Settings")));
    } else {
        if id == "pause-unfocused" {
            if store::settings_snapshot().pause_when_unfocused {
                if let Some(pip) = crate::ui::pip::handle(cx) {
                    cx.defer(move |cx| {
                        let _ = pip.update(cx, |_, w, cx| crate::ui::pip::close(w, cx));
                    });
                }
            } else {
                for p in crate::player::controller::tab_players(cx) {
                    p.update(cx, |pl, _| pl.clear_auto_pause());
                }
            }
        }
        if id == "sb2" {
            crate::api::streams::clear_cache();
        }
        apply_theme(Some(window), cx);
        crate::player::controller::apply_settings(cx);
    }
    crate::ui::app::refresh_all_pages(cx);
}

fn card(cx: &App) -> Div {
    let p = pal(cx);
    div()
        .flex()
        .flex_col()
        .rounded(p.metrics.radius_card)
        .bg(p.surface_2)
        .border_1()
        .border_color(p.border_subtle)
        .px_5()
        .py_2()
}

/// Builds a titled sub-group card that automatically hides itself when a
/// settings search is active and none of its rows matched.
fn group(title: &str, build: impl FnOnce(Div, &mut Context<SettingsPage>) -> Div, cx: &mut Context<SettingsPage>) -> Option<Div> {
    let searching = QUERY.with(|q| !q.borrow().is_empty());
    let before = HITS.with(|h| h.get());
    let body = build(card(cx), cx);
    if searching && HITS.with(|h| h.get()) == before {
        return None;
    }
    let p = pal(cx);
    Some(
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(p.text_secondary)
                    .px_1()
                    .child(t(title).to_uppercase()),
            )
            .child(body),
    )
}

thread_local! {
    /// Lower-case settings search text while rendering (rows that don't match hide).
    static QUERY: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) };
}

use crate::player::controller::{CAPTION_ALIGNS, CAPTION_COLORS, CAPTION_EDGES, CAPTION_FONTS, CAPTION_OPACITIES as OPACITIES, caption_size_at, caption_size_frac, caption_size_percent};

/// How captions will look with the current settings, over a stand-in for video.
fn caption_preview(s: &Settings, size: u32) -> AnyElement {
    let rgba = |rgb: u32, pct: u32| {
        let mut c: Hsla = rgb_to(rgb);
        c.a = pct.min(100) as f32 / 100.0;
        c
    };
    let text = div()
        .px_2()
        .py_0p5()
        .font_family(crate::player::controller::caption_font(&s.caption_font))
        // the player's caption size is for a 720p frame; this box is about a third of that
        .text_size(px(size as f32 * 0.45))
        .text_color(rgba(s.caption_color, s.caption_opacity))
        .when(s.caption_background, |d| d.bg(rgba(s.caption_bg_color, s.caption_bg_opacity)))
        .child(t("Captions look like this"));
    div()
        .w(px(320.))
        .h(px(90.))
        .flex()
        .items_end()
        .map(|d| match s.caption_align.as_str() {
            "left" => d.justify_start(),
            "right" => d.justify_end(),
            _ => d.justify_center(),
        })
        .px_3()
        .pb_3()
        .rounded_lg()
        .bg(gpui_kit::linear_gradient(
            135.,
            gpui_kit::linear_color_stop(rgb_to(0x5A7FA8), 0.),
            gpui_kit::linear_color_stop(rgb_to(0x2E4A3A), 1.),
        ))
        .child(text)
        .into_any_element()
}

fn rgb_to(c: u32) -> Hsla {
    rgb(c).into()
}

fn row(title: &str, desc: &str, control: impl IntoElement, cx: &App) -> Div {
    row_text(t(title), t(desc), control, cx)
}

/// Like `row`, but also matches the shortcut's active key label during settings search.
fn shortcut_row(title: &str, key_hint: &str, control: impl IntoElement, cx: &App) -> Div {
    let translated = t(title);
    if !matches_settings_search(&[translated, key_hint]) {
        return div();
    }
    let p = pal(cx);
    div()
        .flex()
        .items_center()
        .justify_between()
        .flex_wrap()
        .gap_x_6()
        .gap_y_2()
        .min_w_0()
        .py_3()
        .border_b_1()
        .border_color(p.border_subtle)
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w(px(240.))
                .gap_0p5()
                .child(div().text_sm().font_weight(FontWeight::MEDIUM).text_color(p.text_primary).child(translated.to_string())),
        )
        .child(div().flex_none().child(control))
}

fn settings_search_text(text: &str) -> String {
    text.replace(['İ', 'ı'], "i").to_lowercase()
}

thread_local! {
    /// rows that matched the settings search in the section being drawn
    static HITS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

fn matches_settings_search(labels: &[&str]) -> bool {
    QUERY.with(|query| {
        let query = query.borrow();
        if query.is_empty() {
            return true;
        }
        let hit = labels.iter().any(|label| settings_search_text(label).contains(query.as_str()));
        if hit {
            HITS.with(|h| h.set(h.get() + 1));
        }
        hit
    })
}

fn row_text(title: &str, desc: &str, control: impl IntoElement, cx: &App) -> Div {
    let p = pal(cx);
    if !matches_settings_search(&[title, desc]) {
        return div();
    }
    div()
        .flex()
        .items_center()
        .justify_between()
        // a control too wide to fit beside the text drops below it
        .flex_wrap()
        .gap_x_6()
        .gap_y_2()
        .min_w_0()
        .py_3()
        .border_b_1()
        .border_color(p.border_subtle)
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                // lets a long description wrap instead of widening the page,
                // but never narrower than this
                .min_w(px(240.))
                .gap_0p5()
                .child(div().text_sm().font_weight(FontWeight::MEDIUM).text_color(p.text_primary).child(title.to_string()))
                .when(!desc.is_empty(), |d| d.child(div().text_xs().text_color(p.text_secondary).child(desc.to_string()))),
        )
        .child(div().flex_none().child(control))
}

/// A setting whose control is too wide to sit beside its text: the control goes
/// underneath, across the full width of the card.
fn stacked_row(title: &str, desc: &str, control: impl IntoElement, cx: &App) -> Div {
    let title = t(title);
    let desc = t(desc);
    let p = pal(cx);
    if !matches_settings_search(&[title, desc]) {
        return div();
    }
    div()
        .flex()
        .flex_col()
        .gap_2()
        .py_3()
        .border_b_1()
        .border_color(p.border_subtle)
        .child(
            div()
                .flex()
                .flex_col()
                .gap_0p5()
                .child(div().text_sm().font_weight(FontWeight::MEDIUM).text_color(p.text_primary).child(title.to_string()))
                .when(!desc.is_empty(), |d| d.child(div().text_xs().text_color(p.text_secondary).child(desc.to_string()))),
        )
        .child(div().w_full().min_w_0().child(control))
}

fn switch(id: &'static str, on: bool, set: fn(&mut Settings, bool), cx: &App) -> impl IntoElement {
    let p = pal(cx);
    div()
        .id(id)
        .flex_none()
        .relative()
        .w(rems(2.5))
        .h(rems(1.375))
        .rounded_full()
        .cursor_pointer()
        .bg(if on { p.accent } else { p.hover })
        .child(crate::ui::motion::switch_knob(id, on))
        .on_click(move |_, window, cx| {
            store::update_settings(|s| set(s, !on));
            after_change(id, window, cx);
        })
}

/// Inline segmented control, for settings with a few (3 or fewer) options.
fn segmented<T: PartialEq + Clone + 'static>(id: &'static str, options: &[(T, &str)], cur: T, set: fn(&mut Settings, T), cx: &App) -> Div {
    let p = pal(cx);
    let mut d = div().flex().flex_none().p(px(3.)).gap(px(2.)).rounded_lg().bg(p.chip);
    for (i, (v, label)) in options.iter().enumerate() {
        let v2 = v.clone();
        let active = *v == cur;
        d = d.child(
            div()
                .id(SharedString::from(format!("{id}-{i}")))
                .px_3()
                .min_h(rems(1.75))
                .py_1()
                .flex()
                .items_center()
                .rounded_md()
                .cursor_pointer()
                .text_sm()
                .when(active, |d| d.bg(p.accent).text_color(white()).font_weight(FontWeight::MEDIUM))
                .when(!active, |d| d.text_color(p.text).hover(move |s| s.bg(p.hover)))
                .child(t(label).to_string())
                .on_click(move |_, window, cx| {
                    let v3 = v2.clone();
                    store::update_settings(|s| set(s, v3));
                    after_change(id, window, cx);
                }),
        );
    }
    d
}

/// Direct 5-preset UI style selector (`Obsidian`, `Cinema`, `Bento`, `Tiling`, `Editorial`).
/// Also updates the active custom theme's `ui_style` so each saved theme remembers its layout style.
fn ui_style_selector(id_prefix: &'static str, cur: store::UiStyle, cx: &App) -> Div {
    let p = pal(cx);
    let mut bar = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap_1()
        .p(px(3.))
        .rounded(p.metrics.radius_control)
        .bg(p.canvas)
        .border_1()
        .border_color(p.border_subtle);
    for (i, &style) in store::UiStyle::ALL.iter().enumerate() {
        let active = style == cur;
        bar = bar.child(
            div()
                .id(SharedString::from(format!("{id_prefix}-{i}")))
                .px_3()
                .min_h(rems(1.75))
                .py_1()
                .flex()
                .items_center()
                .rounded(p.metrics.radius_control)
                .cursor_pointer()
                .text_sm()
                .when(active, |d| d.bg(p.accent).text_color(white()).font_weight(FontWeight::SEMIBOLD))
                .when(!active, |d| {
                    d.text_color(p.text_secondary)
                        .hover(move |s| s.bg(p.surface_3).text_color(p.text_primary))
                })
                .child(style.label())
                .on_click(move |_, window, cx| {
                    store::update_settings(|s| {
                        s.ui_style = style;
                        if let Some(ct) = s.active_custom_theme_mut() {
                            ct.ui_style = Some(style);
                        }
                    });
                    after_change("ui-style", window, cx);
                }),
        );
    }
    bar
}

fn accent_swatches(cur: u32, cx: &App) -> Div {
    let p = pal(cx);
    let mut d = div().flex().flex_none().items_center().gap_2();
    for (c, name) in [(0xff0033u32, "Red"), (0xf0307e, "Pink"), (0xab47bc, "Purple"), (0x3ea6ff, "Blue"), (0x00bfa5, "Teal"), (0x2ba640, "Green"), (0xffa000, "Amber")] {
        let active = c == cur;
        d = d.child(
            div()
                .id(SharedString::from(format!("accent-{name}")))
                .size(rems(1.75))
                .rounded_full()
                .p(px(3.))
                .border_2()
                .border_color(if active { p.text } else { hsla(0., 0., 0., 0.) })
                .cursor_pointer()
                .child(div().size_full().rounded_full().bg(rgb(c)).flex().items_center().justify_center().when(active, |d| d.child(icon("check").size_3().text_color(white()))))
                .on_click(move |_, window, cx| {
                    store::update_settings(|s| {
                        s.accent = c;
                        if let Some(ct) = s.active_custom_theme_mut() {
                            let r = ((c >> 16) & 0xff) as u8;
                            let g = ((c >> 8) & 0xff) as u8;
                            let b = (c & 0xff) as u8;
                            ct.colors.accent = Some(crate::theme::format_hex_rgba(r, g, b, 255));
                        }
                    });
                    after_change("accent", window, cx);
                    crate::ui::app_icon::apply(cx);
                }),
        );
    }
    d
}

fn text_field(st: &Entity<InputState>, w: f32, cx: &App) -> impl IntoElement {
    let p = pal(cx);
    div().w(rems(w / 16.0)).px_3().py_1().rounded_lg().border_1().border_color(p.border).bg(p.bg).child(Input::new(st).appearance(false))
}

impl SettingsPage {
    /// The right control for a choice: inline buttons for up to 3 options, a dropdown above that.
    fn choice<T: PartialEq + Clone + 'static>(&self, id: &'static str, options: &[(T, &str)], cur: T, set: fn(&mut Settings, T), cx: &mut Context<Self>) -> AnyElement {
        if options.len() <= 3 {
            return segmented(id, options, cur, set, cx).into_any_element();
        }
        let items: Vec<(String, String, bool, T)> = options.iter().map(|(v, l)| (t(l).to_string(), String::new(), *v == cur, v.clone())).collect();
        let label = items.iter().find(|i| i.2).map(|i| i.0.clone()).unwrap_or_default();
        let max_chars = items.iter().map(|i| i.0.chars().count()).max().unwrap_or(0);
        let width = (max_chars as f32 * 7.5 + 56.0).clamp(200.0, 300.0);
        self.select(id, label, width, items, set, cx)
    }

    fn caption_size_slider(&self, size: u32, cx: &mut Context<Self>) -> AnyElement {
        let p = pal(cx);
        let frac = caption_size_frac(size);
        let bounds = self.cap_bounds.clone();
        let at = |this: &Self, x: Pixels| {
            let b = this.cap_bounds.get();
            let w: f32 = b.size.width.into();
            let dx: f32 = (x - b.origin.x).into();
            caption_size_at(if w > 0.0 { dx / w } else { 0.0 })
        };
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap_3()
            .child(div().text_xs().text_color(p.text2).child("A"))
            .child(
                div()
                    .id("capsize")
                    .relative()
                    .w(px(200.))
                    .py_3()
                    .cursor_pointer()
                    .child(canvas(move |b, _, _| bounds.set(b), |_, _, _, _| {}).absolute().size_full())
                    .child(
                        div()
                            .relative()
                            .w_full()
                            .h(px(4.))
                            .rounded_full()
                            .bg(p.hover)
                            .child(div().h_full().rounded_full().w(relative(frac)).bg(p.accent))
                            .child(div().absolute().top(px(-5.)).left(relative(frac)).ml(px(-7.)).size(px(14.)).rounded_full().bg(p.accent)),
                    )
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, ev: &MouseDownEvent, _, cx| {
                            this.cap_drag = Some(at(this, ev.position.x));
                            cx.notify();
                        }),
                    )
                    .on_mouse_move(cx.listener(move |this, ev: &MouseMoveEvent, window, cx| {
                        if this.cap_drag.is_none() {
                            return;
                        }
                        if ev.pressed_button != Some(MouseButton::Left) {
                            this.finish_caption_drag(window, cx);
                            return;
                        }
                        let size = at(this, ev.position.x);
                        if this.cap_drag != Some(size) {
                            this.cap_drag = Some(size);
                            cx.notify();
                        }
                    }))
                    .on_mouse_up(MouseButton::Left, cx.listener(|this, _: &MouseUpEvent, window, cx| this.finish_caption_drag(window, cx)))
                    .on_mouse_up_out(MouseButton::Left, cx.listener(|this, _: &MouseUpEvent, window, cx| this.finish_caption_drag(window, cx))),
            )
            .child(div().text_xl().text_color(p.text2).child("A"))
            .child(div().flex_none().w_12().text_right().text_sm().text_color(p.text2).child(format!("{}%", caption_size_percent(size))))
            .into_any_element()
    }

    fn background_opacity_slider(&self, opacity: f32, cx: &mut Context<Self>) -> AnyElement {
        let p = pal(cx);
        let cur = store::clamp_bg_opacity(self.bg_opacity_drag.unwrap_or(opacity));
        let span = store::BG_OPACITY_MAX - store::BG_OPACITY_MIN;
        let frac = ((cur - store::BG_OPACITY_MIN) / span).clamp(0.0, 1.0);
        let bounds = self.bg_opacity_bounds.clone();
        let at = |this: &Self, x: Pixels| {
            let b = this.bg_opacity_bounds.get();
            let w: f32 = b.size.width.into();
            let dx: f32 = (x - b.origin.x).into();
            let t = if w > 0.0 { (dx / w).clamp(0.0, 1.0) } else { 1.0 };
            let raw = store::BG_OPACITY_MIN + t * (store::BG_OPACITY_MAX - store::BG_OPACITY_MIN);
            (raw * 100.0).round() / 100.0
        };
        let pct = (cur * 100.0).round() as u32;
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap_3()
            .child(div().text_xs().text_color(p.text_muted).child(format!("{}%", (store::BG_OPACITY_MIN * 100.0).round() as u32)))
            .child(
                div()
                    .id("bg-opacity-slider")
                    .relative()
                    .w(px(200.))
                    .py_3()
                    .cursor_pointer()
                    .child(canvas(move |b, _, _| bounds.set(b), |_, _, _, _| {}).absolute().size_full())
                    .child(
                        div()
                            .relative()
                            .w_full()
                            .h(px(4.))
                            .rounded_full()
                            .bg(p.border_strong)
                            .child(div().h_full().rounded_full().w(relative(frac)).bg(p.accent))
                            .child(div().absolute().top(px(-5.)).left(relative(frac)).ml(px(-7.)).size(px(14.)).rounded_full().bg(p.accent)),
                    )
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                            let val = at(this, ev.position.x);
                            this.bg_opacity_drag = Some(val);
                            crate::ui::preview_background_opacity(val, window, cx);
                            cx.notify();
                        }),
                    )
                    .on_mouse_move(cx.listener(move |this, ev: &MouseMoveEvent, window, cx| {
                        if this.bg_opacity_drag.is_none() {
                            return;
                        }
                        if ev.pressed_button != Some(MouseButton::Left) {
                            this.finish_bg_opacity_drag(window, cx);
                            return;
                        }
                        let val = at(this, ev.position.x);
                        if this.bg_opacity_drag.is_none_or(|prev| (prev - val).abs() > 0.005) {
                            this.bg_opacity_drag = Some(val);
                            crate::ui::preview_background_opacity(val, window, cx);
                            cx.notify();
                        }
                    }))
                    .on_mouse_up(MouseButton::Left, cx.listener(|this, _: &MouseUpEvent, window, cx| this.finish_bg_opacity_drag(window, cx)))
                    .on_mouse_up_out(MouseButton::Left, cx.listener(|this, _: &MouseUpEvent, window, cx| this.finish_bg_opacity_drag(window, cx))),
            )
            .child(div().text_xs().text_color(p.text_muted).child("100%"))
            .child(div().flex_none().w_12().text_right().text_sm().font_weight(FontWeight::MEDIUM).text_color(p.text_primary).child(format!("{pct}%")))
            .into_any_element()
    }

    fn finish_bg_opacity_drag(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(val) = self.bg_opacity_drag.take() {
            let val = store::clamp_bg_opacity(val);
            store::update_settings(|s| {
                s.background_opacity = val;
                if let Some(ct) = s.active_custom_theme_mut() {
                    ct.background_opacity = Some(val);
                }
            });
            after_change("bg-opacity", window, cx);
            cx.notify();
        }
    }

    fn finish_layer_opacity_drag(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some((layer, val)) = self.layer_opacity_drag.take() {
            let val = store::clamp_bg_opacity(val);
            store::update_settings(|s| {
                layer.set(&mut s.layer_opacity, Some(val));
                if let Some(ct) = s.active_custom_theme_mut() {
                    layer.set(&mut ct.layer_opacity, Some(val));
                    // If the active custom theme stored an explicit #RRGGBBAA on this slot,
                    // keep its RGB and let the per-layer slider own alpha cleanly.
                    let slot = layer.slot();
                    if let Some(hex) = slot.get(&ct.colors).map(str::to_string)
                        && let Some((r, g, b, a)) = crate::theme::parse_hex_rgba(&hex)
                        && a < 255
                    {
                        slot.set(&mut ct.colors, Some(crate::theme::format_hex_rgba(r, g, b, 255)));
                    }
                }
            });
            after_change("layer-opacity", window, cx);
            if let Some(slot) = self.theme_slot
                && slot == layer.slot()
            {
                let hex = crate::theme::hsla_to_hex(pal(cx).slot_color(slot));
                self.theme_hex.update(cx, |i, cx| i.set_value(hex, window, cx));
            }
            cx.notify();
        }
    }

    fn render_layer_opacity_panel(&self, s: &Settings, cx: &mut Context<Self>) -> AnyElement {
        use crate::theme::OpacityLayer;
        let p = pal(cx);
        let layers = s.layer_opacity;
        let drag = self.layer_opacity_drag;
        let mut col = div()
            .flex()
            .flex_col()
            .gap_2()
            .p_3()
            .rounded(p.metrics.radius_control)
            .bg(p.canvas)
            .border_1()
            .border_color(p.border_subtle);

        for &layer in OpacityLayer::ALL {
            let idx = layer.index();
            let is_custom = layer.get(&layers).is_some();
            let cur = drag
                .filter(|(l, _)| *l == layer)
                .map(|(_, v)| v)
                .or_else(|| layer.get(&layers))
                .unwrap_or_else(|| p.slot_color(layer.slot()).a)
                .clamp(0.0, 1.0);
            let pct = (cur * 100.0).round() as u32;
            let bounds = self.layer_opacity_bounds[idx].clone();
            let val_at = move |this: &Self, x: Pixels| {
                let b = this.layer_opacity_bounds[idx].get();
                let w: f32 = b.size.width.into();
                let dx: f32 = (x - b.origin.x).into();
                let raw = if w > 0.0 { (dx / w).clamp(0.0, 1.0) } else { cur };
                (raw * 100.0).round() / 100.0
            };

            col = col.child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(
                        div()
                            .w(px(148.))
                            .flex_none()
                            .flex()
                            .items_center()
                            .gap_1p5()
                            .text_xs()
                            .font_weight(if is_custom { FontWeight::SEMIBOLD } else { FontWeight::NORMAL })
                            .text_color(if is_custom { p.text_primary } else { p.text_secondary })
                            .child(div().truncate().child(t(layer.label()).to_string()))
                            .when(is_custom, |d| d.child(div().flex_none().size(px(5.)).rounded_full().bg(p.accent))),
                    )
                    .child(
                        div()
                            .id(SharedString::from(format!("lo-sl-{}", layer.key())))
                            .relative()
                            .flex_1()
                            .py_2()
                            .cursor_pointer()
                            .child(canvas(move |b, _, _| bounds.set(b), |_, _, _, _| {}).absolute().size_full())
                            .child(
                                div()
                                    .relative()
                                    .w_full()
                                    .h(px(4.))
                                    .rounded_full()
                                    .bg(p.border_strong)
                                    .child(div().h_full().rounded_full().w(relative(cur)).bg(p.accent))
                                    .child(div().absolute().top(px(-5.)).left(relative(cur)).ml(px(-7.)).size(px(14.)).rounded_full().bg(p.accent)),
                            )
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                                    let v = val_at(this, ev.position.x);
                                    this.layer_opacity_drag = Some((layer, v));
                                    let mut draft = store::settings_snapshot().layer_opacity;
                                    layer.set(&mut draft, Some(v));
                                    crate::ui::preview_layer_opacity(draft, window, cx);
                                    cx.notify();
                                }),
                            )
                            .on_mouse_move(cx.listener(move |this, ev: &MouseMoveEvent, window, cx| {
                                if !matches!(this.layer_opacity_drag, Some((l, _)) if l == layer) {
                                    return;
                                }
                                if ev.pressed_button != Some(MouseButton::Left) {
                                    this.finish_layer_opacity_drag(window, cx);
                                    return;
                                }
                                let v = val_at(this, ev.position.x);
                                if this.layer_opacity_drag.is_none_or(|(_, prev)| (prev - v).abs() > 0.005) {
                                    this.layer_opacity_drag = Some((layer, v));
                                    let mut draft = store::settings_snapshot().layer_opacity;
                                    layer.set(&mut draft, Some(v));
                                    crate::ui::preview_layer_opacity(draft, window, cx);
                                    cx.notify();
                                }
                            }))
                            .on_mouse_up(MouseButton::Left, cx.listener(|this, _: &MouseUpEvent, window, cx| this.finish_layer_opacity_drag(window, cx)))
                            .on_mouse_up_out(MouseButton::Left, cx.listener(|this, _: &MouseUpEvent, window, cx| this.finish_layer_opacity_drag(window, cx))),
                    )
                    .child(div().w_10().flex_none().text_right().text_xs().font_weight(FontWeight::MEDIUM).text_color(p.text_primary).child(format!("{pct}%")))
                    .child(
                        div().w_7().flex_none().flex().justify_end().when(is_custom, |d| {
                            d.child(
                                icon_button(SharedString::from(format!("lo-rst-{}", layer.key())), "rotate-ccw", cx)
                                    .size_6()
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        store::update_settings(|s| {
                                            layer.set(&mut s.layer_opacity, None);
                                            if let Some(ct) = s.active_custom_theme_mut() {
                                                layer.set(&mut ct.layer_opacity, None);
                                            }
                                        });
                                        after_change("layer-opacity", window, cx);
                                        if let Some(slot) = this.theme_slot
                                            && slot == layer.slot()
                                        {
                                            let hex = crate::theme::hsla_to_hex(pal(cx).slot_color(slot));
                                            this.theme_hex.update(cx, |i, cx| i.set_value(hex, window, cx));
                                        }
                                        cx.notify();
                                    })),
                            )
                        }),
                    ),
            );
        }

        if layers.any_custom() {
            col = col.child(
                div().flex().justify_end().pt_1().child(
                    pill("lo-reset-all", Some("rotate-ccw"), "Reset layers", cx).on_click(cx.listener(|_, _, window, cx| {
                        store::update_settings(|s| {
                            s.layer_opacity = crate::theme::LayerOpacity::default();
                            if let Some(ct) = s.active_custom_theme_mut() {
                                ct.layer_opacity = crate::theme::LayerOpacity::default();
                            }
                        });
                        after_change("layer-opacity", window, cx);
                    })),
                ),
            );
        }
        col.into_any_element()
    }

    /// Ensures a custom theme is active (auto-creating one from the current palette if Built-in is selected),
    /// updates `slot` to `hex`, and applies the theme live across all windows.
    fn commit_slot_hex(&mut self, slot: crate::theme::ThemeSlot, hex: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        let p_now = pal(cx);
        let snap_colors = p_now.snapshot_colors();
        let snap_dark = p_now.dark;
        let snap_style = p_now.style;
        let snap_opacity = p_now.bg_opacity;
        store::update_settings(|s| {
            if s.active_custom_theme_ref().is_none() {
                let mut idx = 1usize;
                let base_name = t("Custom theme").to_string();
                let mut name = base_name.clone();
                while s.custom_themes.iter().any(|ct| ct.name == name) {
                    idx += 1;
                    name = format!("{base_name} {idx}");
                }
                let id = crate::theme::new_theme_id();
                let cur_layers = s.layer_opacity;
                s.custom_themes.push(crate::theme::CustomTheme {
                    id: id.clone(),
                    name,
                    dark: snap_dark,
                    ui_style: Some(snap_style),
                    background_opacity: Some(snap_opacity),
                    layer_opacity: cur_layers,
                    colors: snap_colors.clone(),
                });
                s.active_custom_theme = Some(id);
            }
            if let Some(ct) = s.active_custom_theme_mut() {
                slot.set(&mut ct.colors, hex.clone());
                if let Some(layer) = crate::theme::OpacityLayer::from_slot(slot) {
                    let next_alpha = hex.as_deref().and_then(crate::theme::parse_hex_rgba).and_then(|(_, _, _, a)| {
                        (a < 255).then(|| (a as f32 / 255.0 * 100.0).round() / 100.0)
                    });
                    if let Some(a_val) = next_alpha {
                        layer.set(&mut ct.layer_opacity, Some(a_val));
                        layer.set(&mut s.layer_opacity, Some(a_val));
                    } else if hex.is_none() {
                        layer.set(&mut ct.layer_opacity, None);
                        layer.set(&mut s.layer_opacity, None);
                    }
                }
            }
        });
        after_change("custom-theme", window, cx);
        let resolved_hex = crate::theme::hsla_to_hex(pal(cx).slot_color(slot));
        self.theme_hex_error = false;
        self.theme_hex.update(cx, |i, cx| i.set_value(resolved_hex, window, cx));
        cx.notify();
    }

    fn apply_hex_input(&mut self, raw: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(slot) = self.theme_slot else {
            return;
        };
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            self.commit_slot_hex(slot, None, window, cx);
            return;
        }
        if let Some((r, g, b, a)) = crate::theme::parse_hex_rgba(trimmed) {
            let formatted = crate::theme::format_hex_rgba(r, g, b, a);
            self.theme_hex_error = false;
            self.commit_slot_hex(slot, Some(formatted), window, cx);
        } else {
            self.theme_hex_error = true;
            toast(cx, t("Invalid hex color (use #RRGGBB or #RRGGBBAA)"));
            cx.notify();
        }
    }

    fn preview_slot_hsla(&mut self, slot: crate::theme::ThemeSlot, c: Hsla, window: &mut Window, cx: &mut Context<Self>) {
        let hex = crate::theme::hsla_to_hex(c);
        let p_now = pal(cx);
        let s = store::settings_snapshot();
        let mut draft = s.active_custom_theme_ref().cloned().unwrap_or_else(|| crate::theme::CustomTheme {
            id: "preview".into(),
            name: "Preview".into(),
            dark: p_now.dark,
            ui_style: Some(p_now.style),
            background_opacity: Some(p_now.bg_opacity),
            layer_opacity: s.layer_opacity,
            colors: p_now.snapshot_colors(),
        });
        slot.set(&mut draft.colors, Some(hex.clone()));
        crate::ui::preview_custom_theme(&draft, window, cx);
        self.theme_hex_error = false;
        self.theme_hex.update(cx, |i, cx| i.set_value(hex, window, cx));
        cx.notify();
    }

    fn finish_theme_drag(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some((slot, _, c)) = self.theme_drag.take() {
            let hex = crate::theme::hsla_to_hex(c);
            self.commit_slot_hex(slot, Some(hex), window, cx);
        }
    }

    fn render_custom_themes_group(&self, s: &Settings, cx: &mut Context<Self>) -> Option<Div> {
        use crate::theme::{CURATED_SWATCHES, CustomTheme, ThemeSlot, ThemeSlotGroup};
        let p = pal(cx);
        let active_id = s.active_custom_theme.clone();
        let active_theme = s.active_custom_theme_ref().cloned();
        let custom_themes = s.custom_themes.clone();
        let selected_slot = self.theme_slot;
        let hex_err = self.theme_hex_error;
        let drag_state = self.theme_drag;

        group(
            "Custom themes",
            |c, cx| {
                // 1. Theme library bar (Built-in + saved custom themes)
                let is_builtin = active_id.is_none();
                let mut library = div().flex().flex_wrap().items_center().gap_2();
                library = library.child(
                    div()
                        .id("ct-builtin")
                        .flex()
                        .items_center()
                        .gap_2()
                        .px_3()
                        .h_8()
                        .rounded(p.metrics.radius_control)
                        .border_1()
                        .border_color(if is_builtin { p.accent } else { p.border_subtle })
                        .bg(if is_builtin { p.accent_soft } else { p.canvas })
                        .text_xs()
                        .font_weight(if is_builtin { FontWeight::SEMIBOLD } else { FontWeight::MEDIUM })
                        .text_color(if is_builtin { p.text_primary } else { p.text_secondary })
                        .cursor_pointer()
                        .hover(move |st| st.bg(if is_builtin { p.accent_soft } else { p.surface_3 }))
                        .child(icon("sparkles").size_3p5().text_color(if is_builtin { p.accent } else { p.text_muted }))
                        .child(t("Built-in").to_string())
                        .on_click(cx.listener(|this, _, window, cx| {
                            store::update_settings(|s| s.active_custom_theme = None);
                            after_change("custom-theme", window, cx);
                            if let Some(slot) = this.theme_slot {
                                let hex = crate::theme::hsla_to_hex(pal(cx).slot_color(slot));
                                this.theme_hex.update(cx, |i, cx| i.set_value(hex, window, cx));
                            }
                            cx.notify();
                        })),
                );
                for (idx, ct) in custom_themes.iter().enumerate() {
                    let is_act = active_id.as_deref() == Some(ct.id.as_str());
                    let tid = ct.id.clone();
                    let style_opt = ct.ui_style;
                    let op_opt = ct.background_opacity;
                    let layers_opt = ct.layer_opacity;
                    let dot_canvas = ct.colors.canvas.as_deref().and_then(crate::theme::hex_to_hsla).unwrap_or(p.canvas);
                    let dot_s2 = ct.colors.surface_2.as_deref().and_then(crate::theme::hex_to_hsla).unwrap_or(p.surface_2);
                    let dot_acc = ct.colors.accent.as_deref().and_then(crate::theme::hex_to_hsla).unwrap_or(p.accent);
                    library = library.child(
                        div()
                            .id(SharedString::from(format!("ct-item-{idx}")))
                            .flex()
                            .items_center()
                            .gap_2()
                            .px_3()
                            .h_8()
                            .rounded(p.metrics.radius_control)
                            .border_1()
                            .border_color(if is_act { p.accent } else { p.border_subtle })
                            .bg(if is_act { p.accent_soft } else { p.canvas })
                            .text_xs()
                            .font_weight(if is_act { FontWeight::SEMIBOLD } else { FontWeight::MEDIUM })
                            .text_color(if is_act { p.text_primary } else { p.text_secondary })
                            .cursor_pointer()
                            .hover(move |st| st.bg(if is_act { p.accent_soft } else { p.surface_3 }))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_0p5()
                                    .child(div().size(px(8.)).rounded_full().bg(dot_canvas).border_1().border_color(p.border_strong))
                                    .child(div().size(px(8.)).rounded_full().bg(dot_s2).border_1().border_color(p.border_strong))
                                    .child(div().size(px(8.)).rounded_full().bg(dot_acc)),
                            )
                            .child(ct.name.clone())
                            .when_some(style_opt, |d, st| {
                                d.child(
                                    div()
                                        .px_1p5()
                                        .py_0p5()
                                        .rounded(p.metrics.radius_control)
                                        .bg(p.surface_3)
                                        .text_size(rems(0.625))
                                        .text_color(p.text_muted)
                                        .child(st.label()),
                                )
                            })
                            .on_click(cx.listener(move |this, _, window, cx| {
                                let tid2 = tid.clone();
                                store::update_settings(|s| {
                                    s.active_custom_theme = Some(tid2);
                                    if let Some(st) = style_opt {
                                        s.ui_style = st;
                                    }
                                    if let Some(op) = op_opt {
                                        s.background_opacity = store::clamp_bg_opacity(op);
                                    }
                                    s.layer_opacity = layers_opt.clamped();
                                });
                                after_change("custom-theme", window, cx);
                                if let Some(slot) = this.theme_slot {
                                    let hex = crate::theme::hsla_to_hex(pal(cx).slot_color(slot));
                                    this.theme_hex.update(cx, |i, cx| i.set_value(hex, window, cx));
                                }
                                cx.notify();
                            })),
                    );
                }

                // 2. Action buttons: New / Import / Export / Duplicate / Rename / Reset / Delete
                let export_theme_snap = match active_theme.clone() {
                    Some(mut ct) => {
                        ct.ui_style = Some(s.ui_style);
                        ct.background_opacity = Some(s.background_opacity);
                        ct.layer_opacity = s.layer_opacity;
                        ct
                    }
                    None => CustomTheme {
                        id: crate::theme::new_theme_id(),
                        name: format!("{} ({})", p.style.label(), if p.dark { "Dark" } else { "Light" }),
                        dark: p.dark,
                        ui_style: Some(p.style),
                        background_opacity: Some(p.bg_opacity),
                        layer_opacity: s.layer_opacity,
                        colors: p.snapshot_colors(),
                    },
                };
                let mut actions = div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_2()
                    .child(
                        pill("ct-new", Some("plus"), "New theme", cx).on_click(cx.listener(|_, _, window, cx| {
                            crate::ui::app::prompt_text("New custom theme", "Theme name", window, cx, |name, window, cx| {
                                let p_cur = pal(cx);
                                let cur_layers = store::settings_snapshot().layer_opacity;
                                let id = crate::theme::new_theme_id();
                                let ct = CustomTheme {
                                    id: id.clone(),
                                    name: name.trim().to_string(),
                                    dark: p_cur.dark,
                                    ui_style: Some(p_cur.style),
                                    background_opacity: Some(p_cur.bg_opacity),
                                    layer_opacity: cur_layers,
                                    colors: p_cur.snapshot_colors(),
                                };
                                store::update_settings(|s| {
                                    s.custom_themes.push(ct);
                                    s.active_custom_theme = Some(id);
                                });
                                after_change("custom-theme", window, cx);
                                toast(cx, t("Custom theme created"));
                            });
                        })),
                    )
                    .child(
                        pill("ct-import", Some("upload"), "Import theme…", cx).on_click(|_, window, cx| {
                            let rx = cx.prompt_for_paths(PathPromptOptions {
                                files: true,
                                directories: false,
                                multiple: false,
                                prompt: Some(t("Import theme").into()),
                            });
                            let win_handle = window.window_handle();
                            cx.spawn(async move |cx| {
                                if let Ok(Ok(Some(paths))) = rx.await
                                    && let Some(path) = paths.into_iter().next()
                                {
                                    let res = blocking(move || crate::theme::import_theme_from_path(&path)).await;
                                    cx.update(|cx| match res {
                                        Ok(mut theme) => {
                                            let imported_name = theme.name.clone();
                                            let style_opt = theme.ui_style;
                                            let op_opt = theme.background_opacity;
                                            let layers_opt = theme.layer_opacity;
                                            store::update_settings(|s| {
                                                if s.custom_themes.iter().any(|t| t.id == theme.id) {
                                                    theme.id = crate::theme::new_theme_id();
                                                }
                                                let id = theme.id.clone();
                                                s.custom_themes.push(theme);
                                                s.active_custom_theme = Some(id);
                                                if let Some(st) = style_opt {
                                                    s.ui_style = st;
                                                }
                                                if let Some(op) = op_opt {
                                                    s.background_opacity = store::clamp_bg_opacity(op);
                                                }
                                                s.layer_opacity = layers_opt.clamped();
                                            });
                                            let _ = win_handle.update(cx, |_, window, cx| {
                                                after_change("custom-theme", window, cx);
                                            });
                                            toast(cx, tf!("Imported theme “{0}”", imported_name));
                                        }
                                        Err(e) => toast(cx, tf!("Import failed: {0}", e)),
                                    });
                                }
                            })
                            .detach();
                        }),
                    )
                    .child(
                        pill("ct-export", Some("download"), "Export theme…", cx).on_click(move |_, _, cx| {
                            let theme_to_save = export_theme_snap.clone();
                            let filename = crate::theme::export_filename(&theme_to_save.name);
                            let dir = dirs::document_dir().unwrap_or_else(std::env::temp_dir);
                            let rx = cx.prompt_for_new_path(&dir, Some(&filename));
                            cx.spawn(async move |cx| {
                                if let Ok(Ok(Some(path))) = rx.await {
                                    let p2 = path.clone();
                                    let res = blocking(move || crate::theme::export_theme_to_path(&theme_to_save, &p2)).await;
                                    cx.update(|cx| match res {
                                        Ok(()) => toast(cx, tf!("Exported to {0}", path.display())),
                                        Err(e) => toast(cx, tf!("Export failed: {0}", e)),
                                    });
                                }
                            })
                            .detach();
                        }),
                    );

                if let Some(cur_ct) = active_theme.clone() {
                    let cur_dark = cur_ct.dark;
                    let cur_name = cur_ct.name.clone();
                    let cur_id = cur_ct.id.clone();
                    actions = actions
                        .child(
                            pill("ct-mode", Some(if cur_dark { "moon" } else { "sun" }), if cur_dark { "Dark" } else { "Light" }, cx)
                                .on_click(cx.listener(move |_, _, window, cx| {
                                    store::update_settings(|s| {
                                        if let Some(ct) = s.active_custom_theme_mut() {
                                            ct.dark = !ct.dark;
                                        }
                                    });
                                    after_change("custom-theme", window, cx);
                                })),
                        )
                        .child(
                            pill("ct-dup", Some("copy"), "Duplicate", cx).on_click(cx.listener(|_, _, window, cx| {
                                store::update_settings(|s| {
                                    if let Some(mut copy) = s.active_custom_theme_ref().cloned() {
                                        copy.id = crate::theme::new_theme_id();
                                        copy.name = format!("{} (copy)", copy.name);
                                        let id = copy.id.clone();
                                        s.custom_themes.push(copy);
                                        s.active_custom_theme = Some(id);
                                    }
                                });
                                after_change("custom-theme", window, cx);
                            })),
                        )
                        .child(
                            pill("ct-rename", Some("pencil"), "Rename", cx).on_click(cx.listener(move |_, _, window, cx| {
                                crate::ui::app::prompt_text("Rename theme", &cur_name, window, cx, |new_name, window, cx| {
                                    let trimmed = new_name.trim().to_string();
                                    if !trimmed.is_empty() {
                                        store::update_settings(|s| {
                                            if let Some(ct) = s.active_custom_theme_mut() {
                                                ct.name = trimmed;
                                            }
                                        });
                                        after_change("custom-theme", window, cx);
                                    }
                                });
                            })),
                        )
                        .child(
                            pill("ct-reset", Some("rotate-ccw"), "Reset colors", cx).on_click(cx.listener(|this, _, window, cx| {
                                store::update_settings(|s| {
                                    if let Some(ct) = s.active_custom_theme_mut() {
                                        ct.colors = crate::theme::ThemeColors::default();
                                    }
                                });
                                after_change("custom-theme", window, cx);
                                if let Some(slot) = this.theme_slot {
                                    let hex = crate::theme::hsla_to_hex(pal(cx).slot_color(slot));
                                    this.theme_hex.update(cx, |i, cx| i.set_value(hex, window, cx));
                                }
                                cx.notify();
                            })),
                        )
                        .child(
                            pill("ct-del", Some("trash-2"), "Delete", cx).on_click(cx.listener(move |_, _, window, cx| {
                                let del_id = cur_id.clone();
                                crate::ui::app::confirm(
                                    "Delete custom theme?",
                                    "This cannot be undone.",
                                    "Delete",
                                    window,
                                    cx,
                                    move |window, cx| {
                                        store::update_settings(|s| {
                                            s.custom_themes.retain(|t| t.id != del_id);
                                            if s.active_custom_theme.as_deref() == Some(del_id.as_str()) {
                                                s.active_custom_theme = None;
                                            }
                                        });
                                        after_change("custom-theme", window, cx);
                                    },
                                );
                            })),
                        );
                }

                // 3. All 14 UI component color tiles grouped into 4 categories
                let mut groups_col = div().flex().flex_col().gap_3();
                for &grp in ThemeSlotGroup::ALL {
                    let mut grid_el = div().flex().flex_wrap().gap_2();
                    for &slot in ThemeSlot::ALL.iter().filter(|s| s.group() == grp) {
                        let is_selected = selected_slot == Some(slot);
                        let color = drag_state
                            .filter(|(s, _, _)| *s == slot)
                            .map(|(_, _, c)| c)
                            .unwrap_or_else(|| p.slot_color(slot));
                        let hex_label = crate::theme::hsla_to_hex(color);
                        let is_overridden = active_theme.as_ref().is_some_and(|ct| slot.get(&ct.colors).is_some());
                        grid_el = grid_el.child(
                            div()
                                .id(SharedString::from(format!("ct-slot-{}", slot.key())))
                                .flex()
                                .items_center()
                                .gap_2p5()
                                .w(px(244.))
                                .px_2p5()
                                .py_2()
                                .rounded(p.metrics.radius_control)
                                .border_1()
                                .border_color(if is_selected { p.accent } else { p.border_subtle })
                                .bg(if is_selected { p.accent_soft } else { p.canvas })
                                .cursor_pointer()
                                .hover(move |st| st.bg(if is_selected { p.accent_soft } else { p.surface_3 }))
                                .child(
                                    div()
                                        .flex_none()
                                        .size(px(26.))
                                        .rounded(p.metrics.radius_control)
                                        .bg(color)
                                        .border_1()
                                        .border_color(p.border_strong),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .flex_1()
                                        .min_w_0()
                                        .child(
                                            div()
                                                .text_xs()
                                                .font_weight(FontWeight::MEDIUM)
                                                .text_color(p.text_primary)
                                                .truncate()
                                                .child(t(slot.label()).to_string()),
                                        )
                                        .child(
                                            div()
                                                .flex()
                                                .items_center()
                                                .gap_1p5()
                                                .text_size(rems(0.6875))
                                                .text_color(p.text_muted)
                                                .child(hex_label)
                                                .when(is_overridden, |d| {
                                                    d.child(div().size(px(5.)).rounded_full().bg(p.accent))
                                                }),
                                        ),
                                )
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    if this.theme_slot == Some(slot) {
                                        this.theme_slot = None;
                                        this.theme_drag = None;
                                    } else {
                                        this.theme_slot = Some(slot);
                                        this.theme_drag = None;
                                        this.theme_hex_error = false;
                                        let hex = crate::theme::hsla_to_hex(pal(cx).slot_color(slot));
                                        this.theme_hex.update(cx, |i, cx| i.set_value(hex, window, cx));
                                    }
                                    cx.notify();
                                })),
                        );
                    }
                    groups_col = groups_col.child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1p5()
                            .child(
                                div()
                                    .text_size(rems(0.6875))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(p.text_muted)
                                    .child(t(grp.label()).to_uppercase()),
                            )
                            .child(grid_el),
                    );
                }

                // 4. Inline Color Picker + Manual Hex Input + 28-color Palette for the selected slot
                let editor = selected_slot.map(|slot| {
                    let cur_color = drag_state
                        .filter(|(s, _, _)| *s == slot)
                        .map(|(_, _, c)| c)
                        .unwrap_or_else(|| p.slot_color(slot));
                    let (h, sat, l, a) = (
                        cur_color.h.rem_euclid(1.0),
                        cur_color.s.clamp(0.0, 1.0),
                        cur_color.l.clamp(0.0, 1.0),
                        cur_color.a.clamp(0.0, 1.0),
                    );
                    let make_slider = |ch: u8, label: &'static str, val: f32, val_text: String, track: Div, cx: &mut Context<Self>| {
                        let bounds = self.theme_slider_bounds[ch as usize].clone();
                        let frac_for = move |this: &Self, x: Pixels| {
                            let b = this.theme_slider_bounds[ch as usize].get();
                            let w: f32 = b.size.width.into();
                            let dx: f32 = (x - b.origin.x).into();
                            if w > 0.0 { (dx / w).clamp(0.0, 1.0) } else { val }
                        };
                        let updated_hsla = move |base: Hsla, f: f32| match ch {
                            0 => hsla(f, base.s.max(0.01), base.l.clamp(0.05, 0.95), base.a),
                            1 => hsla(base.h, f, base.l, base.a),
                            2 => hsla(base.h, base.s, f, base.a),
                            _ => hsla(base.h, base.s, base.l, f),
                        };
                        div()
                            .flex()
                            .items_center()
                            .gap_3()
                            .child(div().w(px(72.)).flex_none().text_xs().text_color(p.text_secondary).child(t(label).to_string()))
                            .child(
                                div()
                                    .id(SharedString::from(format!("ct-sl-{ch}")))
                                    .relative()
                                    .flex_1()
                                    .py_2()
                                    .cursor_pointer()
                                    .child(canvas(move |b, _, _| bounds.set(b), |_, _, _, _| {}).absolute().size_full())
                                    .child(
                                        track
                                            .relative()
                                            .w_full()
                                            .h(px(10.))
                                            .rounded_full()
                                            .border_1()
                                            .border_color(p.border_strong)
                                            .child(
                                                div()
                                                    .absolute()
                                                    .top(px(-4.))
                                                    .left(relative(val))
                                                    .ml(px(-8.))
                                                    .size(px(16.))
                                                    .rounded_full()
                                                    .bg(white())
                                                    .border_2()
                                                    .border_color(black())
                                                    .shadow_sm(),
                                            ),
                                    )
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                                            let base = this.theme_drag.map(|(_, _, c)| c).unwrap_or_else(|| pal(cx).slot_color(slot));
                                            let f = frac_for(this, ev.position.x);
                                            let next = updated_hsla(base, f);
                                            this.theme_drag = Some((slot, ch, next));
                                            this.preview_slot_hsla(slot, next, window, cx);
                                        }),
                                    )
                                    .on_mouse_move(cx.listener(move |this, ev: &MouseMoveEvent, window, cx| {
                                        if !matches!(this.theme_drag, Some((s, c, _)) if s == slot && c == ch) {
                                            return;
                                        }
                                        if ev.pressed_button != Some(MouseButton::Left) {
                                            this.finish_theme_drag(window, cx);
                                            return;
                                        }
                                        let base = this.theme_drag.map(|(_, _, c)| c).unwrap_or_else(|| pal(cx).slot_color(slot));
                                        let f = frac_for(this, ev.position.x);
                                        let next = updated_hsla(base, f);
                                        this.theme_drag = Some((slot, ch, next));
                                        this.preview_slot_hsla(slot, next, window, cx);
                                    }))
                                    .on_mouse_up(MouseButton::Left, cx.listener(|this, _: &MouseUpEvent, window, cx| this.finish_theme_drag(window, cx)))
                                    .on_mouse_up_out(MouseButton::Left, cx.listener(|this, _: &MouseUpEvent, window, cx| this.finish_theme_drag(window, cx))),
                            )
                            .child(div().w_12().flex_none().text_right().text_xs().text_color(p.text_muted).child(val_text))
                    };

                    // Rainbow hue track built from 6 seamless linear-gradient stops
                    let hue_track = div()
                        .flex()
                        .overflow_hidden()
                        .child(div().flex_1().h_full().bg(linear_gradient(90., linear_color_stop(rgb(0xff0000), 0.), linear_color_stop(rgb(0xffff00), 1.))))
                        .child(div().flex_1().h_full().bg(linear_gradient(90., linear_color_stop(rgb(0xffff00), 0.), linear_color_stop(rgb(0x00ff00), 1.))))
                        .child(div().flex_1().h_full().bg(linear_gradient(90., linear_color_stop(rgb(0x00ff00), 0.), linear_color_stop(rgb(0x00ffff), 1.))))
                        .child(div().flex_1().h_full().bg(linear_gradient(90., linear_color_stop(rgb(0x00ffff), 0.), linear_color_stop(rgb(0x0000ff), 1.))))
                        .child(div().flex_1().h_full().bg(linear_gradient(90., linear_color_stop(rgb(0x0000ff), 0.), linear_color_stop(rgb(0xff00ff), 1.))))
                        .child(div().flex_1().h_full().bg(linear_gradient(90., linear_color_stop(rgb(0xff00ff), 0.), linear_color_stop(rgb(0xff0000), 1.))));
                    let sat_track = div().bg(linear_gradient(
                        90.,
                        linear_color_stop(hsla(h, 0.0, l.clamp(0.15, 0.85), 1.0), 0.),
                        linear_color_stop(hsla(h, 1.0, l.clamp(0.15, 0.85), 1.0), 1.),
                    ));
                    let light_track = div()
                        .flex()
                        .overflow_hidden()
                        .child(div().flex_1().h_full().bg(linear_gradient(90., linear_color_stop(black(), 0.), linear_color_stop(hsla(h, sat.max(0.15), 0.5, 1.0), 1.))))
                        .child(div().flex_1().h_full().bg(linear_gradient(90., linear_color_stop(hsla(h, sat.max(0.15), 0.5, 1.0), 0.), linear_color_stop(white(), 1.))));
                    let alpha_track = div().bg(linear_gradient(
                        90.,
                        linear_color_stop(hsla(h, sat, l, 0.0), 0.),
                        linear_color_stop(hsla(h, sat, l, 1.0), 1.),
                    ));

                    let mut swatches = div().flex().flex_wrap().gap_1p5();
                    for (si, &hex_u32) in CURATED_SWATCHES.iter().enumerate() {
                        let r = ((hex_u32 >> 16) & 0xff) as u8;
                        let g = ((hex_u32 >> 8) & 0xff) as u8;
                        let b = (hex_u32 & 0xff) as u8;
                        let sw_hex = crate::theme::format_hex_rgba(r, g, b, 255);
                        swatches = swatches.child(
                            div()
                                .id(SharedString::from(format!("ct-sw-{si}")))
                                .size(px(24.))
                                .rounded(p.metrics.radius_control)
                                .bg(rgb(hex_u32))
                                .border_1()
                                .border_color(p.border_strong)
                                .cursor_pointer()
                                .hover(|st| st.opacity(0.85))
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.theme_drag = None;
                                    this.commit_slot_hex(slot, Some(sw_hex.clone()), window, cx);
                                })),
                        );
                    }

                    div()
                        .flex()
                        .flex_col()
                        .gap_3()
                        .p_4()
                        .rounded(p.metrics.radius_card)
                        .bg(p.canvas)
                        .border_1()
                        .border_color(p.border_strong)
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap_3()
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap_2p5()
                                        .child(
                                            div()
                                                .size(px(32.))
                                                .rounded(p.metrics.radius_control)
                                                .bg(cur_color)
                                                .border_1()
                                                .border_color(p.border_strong),
                                        )
                                        .child(
                                            div()
                                                .flex()
                                                .flex_col()
                                                .child(div().text_sm().font_weight(FontWeight::SEMIBOLD).text_color(p.text_primary).child(t(slot.label()).to_string()))
                                                .child(div().text_xs().text_color(p.text_muted).child(slot.key())),
                                        ),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap_2()
                                        .child(
                                            pill("ct-slot-reset", Some("rotate-ccw"), "Reset", cx).on_click(cx.listener(move |this, _, window, cx| {
                                                this.theme_drag = None;
                                                this.commit_slot_hex(slot, None, window, cx);
                                            })),
                                        )
                                        .child(icon_button("ct-slot-close", "x", cx).on_click(cx.listener(|this, _, _, cx| {
                                            this.theme_slot = None;
                                            this.theme_drag = None;
                                            cx.notify();
                                        }))),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .items_center()
                                .gap_2()
                                .child(div().text_xs().font_weight(FontWeight::MEDIUM).text_color(p.text_secondary).child("Hex"))
                                .child(
                                    div()
                                        .w(px(150.))
                                        .px_2p5()
                                        .py_1()
                                        .rounded(p.metrics.radius_control)
                                        .border_1()
                                        .border_color(if hex_err { rgb(0xef4444).into() } else { p.border_strong })
                                        .bg(p.surface_2)
                                        .child(Input::new(&self.theme_hex).appearance(false)),
                                )
                                .child(
                                    div()
                                        .id("ct-hex-apply")
                                        .flex()
                                        .items_center()
                                        .gap_1p5()
                                        .h_8()
                                        .px_3()
                                        .rounded(p.metrics.radius_control)
                                        .bg(p.accent)
                                        .text_xs()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(white())
                                        .cursor_pointer()
                                        .hover(|st| st.opacity(0.9))
                                        .child(icon("check").size_3p5().text_color(white()))
                                        .child(t("Apply"))
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            let raw = this.theme_hex.read(cx).value().to_string();
                                            this.apply_hex_input(&raw, window, cx);
                                        })),
                                )
                                .when(hex_err, |d| {
                                    d.child(div().text_xs().text_color(rgb(0xef4444)).child(t("Invalid hex color (use #RRGGBB or #RRGGBBAA)")))
                                }),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap_1()
                                .child(make_slider(0, "Hue", h, format!("{}°", (h * 360.0).round() as u32), hue_track, cx))
                                .child(make_slider(1, "Saturation", sat, format!("{}%", (sat * 100.0).round() as u32), sat_track, cx))
                                .child(make_slider(2, "Lightness", l, format!("{}%", (l * 100.0).round() as u32), light_track, cx))
                                .child(make_slider(3, "Opacity", a, format!("{}%", (a * 100.0).round() as u32), alpha_track, cx)),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap_1p5()
                                .child(div().text_xs().font_weight(FontWeight::MEDIUM).text_color(p.text_secondary).child(t("Color palette").to_string()))
                                .child(swatches),
                        )
                });

                let active_style = active_theme
                    .as_ref()
                    .and_then(|ct| ct.ui_style)
                    .unwrap_or(s.ui_style);
                let style_row = div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_2p5()
                    .pt_1()
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(p.text_secondary)
                            .child(t("UI style").to_string()),
                    )
                    .child(ui_style_selector("ct-ui-style", active_style, cx));

                c.child(stacked_row(
                    "Theme presets",
                    "Create, switch, import, or export custom themes as JSON",
                    div().flex().flex_col().gap_2p5().child(library).child(actions).child(style_row),
                    cx,
                ))
                .child(stacked_row(
                    "Component colors",
                    "Click any UI element to pick a color from the palette, adjust sliders, or enter a hex code",
                    div().flex().flex_col().gap_3().child(groups_col).children(editor),
                    cx,
                ))
            },
            cx,
        )
    }

    fn finish_caption_drag(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(size) = self.cap_drag.take() {
            store::update_settings(|s| s.caption_size = size);
            after_change("capsize", window, cx);
            cx.notify();
        }
    }

    fn app_language(&self, current: AppLanguage, cx: &mut Context<Self>) -> AnyElement {
        let mut label = String::new();
        let items = AppLanguage::OPTIONS.iter().map(|&(language, name)| {
            let selected = language == current;
            if selected {
                label = name.to_string();
            }
            let credit = match language {
                AppLanguage::Azerbaijani => "POMI (MrPOMIDOR4EK)",
                AppLanguage::Russian => "Kushida",
                AppLanguage::Vietnamese => "byocao",
                AppLanguage::PortugueseBrazil => "reginaldosevero",
                _ => "",
            };
            (name.to_string(), credit.to_string(), selected, language)
        }).collect();
        self.select("app-language", label, 280., items, set_app_language, cx)
    }

    /// Positions an open dropdown outside `page_scroll` so it is never clipped by the
    /// scroll viewport or topbar, flipping above its button when room below is tighter.
    /// On open, scrolls the list so the currently selected item (`active_idx`) sits at
    /// the top (or cleanly in view near the bottom if it is at the end of the list).
    fn mount_dropdown(
        &self,
        id: &'static str,
        width: f32,
        list: Stateful<Div>,
        active_idx: Option<usize>,
        item_count: usize,
        cx: &mut Context<Self>,
    ) {
        let rem = f32::from(self.rem_size.get()).max(8.0);
        let row_h = rem * 2.0; // matches h_8() at every UI scale
        let scaled_w = width * (rem / 16.0);
        let p = pal(cx);
        let Some(btn) = self.dd_rects.borrow().get(id).copied().filter(|b| b.size.height > px(0.)) else {
            return;
        };
        let clip = self.dd_clip.get();
        let vp_h: f32 = cx.global::<crate::ui::app::UiState>().viewport.height.into();
        let top_limit = clip.map(|c| f32::from(c.top()) + 8.0).unwrap_or(rem * 4.0);
        let bottom_limit = clip.map(|c| f32::from(c.bottom()) - 8.0).unwrap_or(vp_h - 12.0);
        let space_below = (bottom_limit - f32::from(btn.bottom()) - 4.0).max(0.0);
        let space_above = (f32::from(btn.top()) - top_limit - 4.0).max(0.0);
        let open_below = space_below >= 220.0 * (rem / 16.0) || space_below >= space_above;
        let avail_h = if open_below { space_below } else { space_above };
        let max_h = avail_h.min(340.0 * (rem / 16.0)).max(96.0);

        if self.dd_scroll_pending.replace(false) {
            let content_h = item_count as f32 * row_h + 8.0;
            let max_scroll = (content_h - max_h).max(0.0);
            let target_y = active_idx
                .map(|idx| (idx as f32 * row_h).min(max_scroll))
                .unwrap_or(0.0);
            self.dd_scroll.set_offset(point(px(0.), px(-target_y)));
        }

        let body = div()
            .relative()
            .w(px(scaled_w))
            .rounded(p.metrics.radius_control)
            .bg(p.surface_overlay)
            .border_1()
            .border_color(p.border_strong)
            .shadow_xl()
            .overflow_hidden()
            .occlude()
            .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                this.open_dd = None;
                this.dd_other_langs = false;
                this.dd_closed_at = std::time::Instant::now();
                cx.notify();
            }))
            .child(
                list.w_full()
                    .max_h(px(max_h))
                    .overflow_y_scroll()
                    .track_scroll(&self.dd_scroll)
                    .py_1()
                    .pr_2(),
            )
            .child(
                div().absolute().inset_0().child(
                    gpui_kit::component::scroll::Scrollbar::vertical(&self.dd_scroll)
                        .id(SharedString::from(format!("{id}-sb")))
                        .mode(gpui_kit::component::scroll::ScrollbarMode::Hover)
                        .viewport_from_layout(),
                ),
            );
        let animated = if open_below {
            crate::ui::motion::popover_in(SharedString::from(format!("{id}-in")), body)
        } else {
            crate::ui::motion::panel_up_in(SharedString::from(format!("{id}-in")), body)
        };
        let (anchor, pos) = if open_below {
            (Anchor::TopLeft, point(btn.left(), btn.bottom() + px(4.)))
        } else {
            (Anchor::BottomLeft, point(btn.left(), btn.top() - px(4.)))
        };
        let overlay = deferred(
            anchored()
                .anchor(anchor)
                .position(pos)
                .snap_to_window_with_margin(px(8.))
                .child(nested_scroll(SharedString::from(format!("{id}-wrap")), animated)),
        )
        .with_priority(5)
        .into_any_element();
        *self.dd_overlay.borrow_mut() = Some(overlay);
    }

    /// A dropdown button: `items` are (label, detail, active, value).
    fn select<T: Clone + 'static>(&self, id: &'static str, label: String, width: f32, items: Vec<(String, String, bool, T)>, set: fn(&mut Settings, T), cx: &mut Context<Self>) -> AnyElement {
        let p = pal(cx);
        let open = self.open_dd == Some(id);
        let rects = self.dd_rects.clone();
        let el = div().relative().flex_none().w(rems(width / 16.0)).child(
            div()
                .id(id)
                .relative()
                .flex()
                .items_center()
                .justify_between()
                .gap_2()
                .px_3()
                .h_9()
                .rounded(p.metrics.radius_control)
                .border_1()
                .border_color(if open { p.accent } else { p.border })
                .bg(p.bg)
                .cursor_pointer()
                .hover(move |s| s.bg(p.hover))
                .child(
                    canvas(
                        move |b, _, _| {
                            rects.borrow_mut().insert(id, b);
                        },
                        |_, _, _, _| {},
                    )
                    .absolute()
                    .inset_0(),
                )
                .child(div().flex_1().min_w_0().truncate().text_sm().text_color(p.text).child(label))
                .child(icon(if open { "chevron-up" } else { "chevron-down" }).size_4().text_color(p.text2))
                .on_click(cx.listener(move |this, _, _, cx| {
                    let just_closed = this.dd_closed_at.elapsed() < std::time::Duration::from_millis(300);
                    let opening = !(this.open_dd == Some(id) || just_closed);
                    this.open_dd = opening.then_some(id);
                    if opening {
                        this.dd_scroll_pending.set(true);
                        this.dd_opened_scroll_y = this.scroll.offset().y;
                    }
                    cx.notify();
                })),
        );
        if open {
            let active_idx = items.iter().position(|(_, _, active, _)| *active);
            let item_count = items.len();
            let mut list = div().id(SharedString::from(format!("{id}-list"))).flex().flex_col();
            for (i, (name, detail, active, v)) in items.into_iter().enumerate() {
                list = list.child(
                    div()
                        .id(SharedString::from(format!("{id}-opt{i}")))
                        .flex()
                        .flex_none()
                        .items_center()
                        .gap_3()
                        .h_8()
                        .mx_1()
                        .px_2p5()
                        .rounded(p.metrics.radius_control)
                        .cursor_pointer()
                        .text_sm()
                        .text_color(p.text)
                        .when(active, |d| d.bg(p.hover).font_weight(FontWeight::MEDIUM))
                        .hover(move |s| s.bg(p.hover))
                        .child(div().w_4().flex_none().child(if active { icon("check").size_4().text_color(p.accent).into_any_element() } else { div().into_any_element() }))
                        .child(div().flex_1().min_w_0().truncate().child(name))
                        .when(!detail.is_empty(), |d| d.child(div().flex_none().text_xs().text_color(p.text2).child(detail)))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            let v = v.clone();
                            store::update_settings(|s| set(s, v));
                            if id == "dd-ext-player" {
                                let val = store::settings_snapshot().external_player.clone();
                                this.input("external").update(cx, |i, cx| i.set_value(val, window, cx));
                            }
                            this.open_dd = None;
                            after_change(id, window, cx);
                            cx.notify();
                        })),
                );
            }
            self.mount_dropdown(id, width, list, active_idx, item_count, cx);
        }
        el.into_any_element()
    }

    /// A dropdown listing `list` (code, name); picks are written with `set`.
    fn dropdown(&self, id: &'static str, list: &'static [(&'static str, &'static str)], cur: String, set: fn(&mut Settings, String), cx: &mut Context<Self>) -> AnyElement {
        let label = format!("{} ({cur})", t(crate::locale::name(list, &cur)));
        let items = list.iter().map(|(code, name)| (t(name).to_string(), code.to_string(), code.eq_ignore_ascii_case(&cur), code.to_string())).collect();
        self.select(id, label, 280., items, set, cx)
    }

    /// Translation language dropdown (source or target): shows app-supported languages
    /// at the top level, with all remaining languages grouped inside an "Other languages" sub-menu.
    fn translation_dropdown(&self, id: &'static str, is_source: bool, cur: String, set: fn(&mut Settings, String), cx: &mut Context<Self>) -> AnyElement {
        let p = pal(cx);
        let open = self.open_dd == Some(id);
        let full_list = if is_source { crate::locale::source_languages() } else { crate::locale::translation_languages() };
        let app_list = if is_source { crate::locale::app_source_languages() } else { crate::locale::app_translation_languages() };
        let label = format!("{} ({cur})", t(crate::locale::name(full_list, &cur)));
        let width = 280.;
        let rects = self.dd_rects.clone();
        let el = div().relative().flex_none().w(rems(width / 16.0)).child(
            div()
                .id(id)
                .relative()
                .flex()
                .items_center()
                .justify_between()
                .gap_2()
                .px_3()
                .h_9()
                .rounded(p.metrics.radius_control)
                .border_1()
                .border_color(if open { p.accent } else { p.border })
                .bg(p.bg)
                .cursor_pointer()
                .hover(move |s| s.bg(p.hover))
                .child(
                    canvas(
                        move |b, _, _| {
                            rects.borrow_mut().insert(id, b);
                        },
                        |_, _, _, _| {},
                    )
                    .absolute()
                    .inset_0(),
                )
                .child(div().flex_1().min_w_0().truncate().text_sm().text_color(p.text).child(label))
                .child(icon(if open { "chevron-up" } else { "chevron-down" }).size_4().text_color(p.text2))
                .on_click(cx.listener(move |this, _, _, cx| {
                    let just_closed = this.dd_closed_at.elapsed() < std::time::Duration::from_millis(300);
                    let opening = !(this.open_dd == Some(id) || just_closed);
                    this.open_dd = opening.then_some(id);
                    this.dd_other_langs = false;
                    if opening {
                        this.dd_scroll_pending.set(true);
                        this.dd_opened_scroll_y = this.scroll.offset().y;
                    }
                    cx.notify();
                })),
        );
        if open {
            let mut list = div().id(SharedString::from(format!("{id}-list"))).flex().flex_col();
            let render_opt = |list: Stateful<Div>, key: String, code: &'static str, name: &'static str, active: bool| {
                list.child(
                    div()
                        .id(SharedString::from(key))
                        .flex()
                        .flex_none()
                        .items_center()
                        .gap_3()
                        .h_8()
                        .mx_1()
                        .px_2p5()
                        .rounded(p.metrics.radius_control)
                        .cursor_pointer()
                        .text_sm()
                        .text_color(p.text)
                        .when(active, |d| d.bg(p.hover).font_weight(FontWeight::MEDIUM))
                        .hover(move |s| s.bg(p.hover))
                        .child(div().w_4().flex_none().child(if active { icon("check").size_4().text_color(p.accent).into_any_element() } else { div().into_any_element() }))
                        .child(div().flex_1().min_w_0().truncate().child(t(name).to_string()))
                        .child(div().flex_none().text_xs().text_color(p.text2).child(code.to_string()))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            store::update_settings(|s| set(s, code.to_string()));
                            this.open_dd = None;
                            this.dd_other_langs = false;
                            after_change(id, window, cx);
                            cx.notify();
                        })),
                )
            };
            let (active_idx, item_count) = if self.dd_other_langs {
                list = list.child(
                    div()
                        .id(SharedString::from(format!("{id}-back")))
                        .flex()
                        .flex_none()
                        .items_center()
                        .gap_2()
                        .h_8()
                        .px_3()
                        .border_b_1()
                        .border_color(p.border)
                        .cursor_pointer()
                        .text_sm()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(p.text)
                        .hover(move |s| s.bg(p.hover))
                        .child(icon("chevron-left").size_4().text_color(p.text2))
                        .child(div().flex_1().min_w_0().truncate().child(t("Other languages").to_string()))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.dd_other_langs = false;
                            this.dd_scroll_pending.set(true);
                            cx.notify();
                        })),
                );
                let others = crate::locale::other_translation_languages();
                let mut found = None;
                for (i, &(code, name)) in others.iter().enumerate() {
                    let active = code.eq_ignore_ascii_case(&cur);
                    if active {
                        found = Some(i + 1);
                    }
                    list = render_opt(list, format!("{id}-o{i}"), code, name, active);
                }
                (found, others.len() + 1)
            } else {
                let mut found = None;
                for (i, &(code, name)) in app_list.iter().enumerate() {
                    let active = code.eq_ignore_ascii_case(&cur);
                    if active {
                        found = Some(i);
                    }
                    list = render_opt(list, format!("{id}-opt{i}"), code, name, active);
                }
                let other_active = crate::locale::other_translation_languages()
                    .iter()
                    .any(|&(code, _)| code.eq_ignore_ascii_case(&cur));
                if found.is_none() && other_active {
                    found = Some(app_list.len());
                }
                list = list.child(
                    div()
                        .id(SharedString::from(format!("{id}-other")))
                        .flex()
                        .flex_none()
                        .items_center()
                        .gap_3()
                        .h_8()
                        .px_3()
                        .border_t_1()
                        .border_color(p.border)
                        .cursor_pointer()
                        .text_sm()
                        .text_color(p.text)
                        .when(other_active, |d| d.bg(p.hover).font_weight(FontWeight::MEDIUM))
                        .hover(move |s| s.bg(p.hover))
                        .child(div().w_4().flex_none().child(if other_active { icon("check").size_4().text_color(p.accent).into_any_element() } else { icon("globe").size_4().text_color(p.text2).into_any_element() }))
                        .child(div().flex_1().min_w_0().truncate().child(t("Other languages").to_string()))
                        .child(icon("chevron-right").size_4().text_color(p.text2))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.dd_other_langs = true;
                            this.dd_scroll_pending.set(true);
                            cx.notify();
                        })),
                );
                (found, app_list.len() + 1)
            };
            self.mount_dropdown(id, width, list, active_idx, item_count, cx);
        }
        el.into_any_element()
    }

    fn general(&self, cx: &mut Context<Self>) -> Div {
        let s = store::settings_snapshot();
        let incognito = crate::incognito::active();
        let account = crate::api::auth::stored_account().filter(|_| crate::api::auth::has_stored_account());
        let account_ctl = if incognito {
            pill("acct-incognito-off", Some("incognito"), "Turn off Incognito", cx)
                .on_click(|_, _, cx| crate::ui::app::set_incognito(false, cx))
                .into_any_element()
        } else if account.is_some() {
            div()
                .flex()
                .gap_2()
                .child(pill("acct-add", Some("user-plus"), "Add account", cx).on_click(|_, window, cx| crate::ui::app::open_sign_in(window, cx)))
                .child(pill("acct-out", Some("log-out"), "Sign out", cx).on_click(|_, _, cx| crate::ui::app::sign_out(cx)))
                .into_any_element()
        } else {
            pill("acct-in", Some("circle-user"), "Sign in", cx).on_click(|_, window, cx| crate::ui::app::open_sign_in(window, cx)).into_any_element()
        };
        let account_desc = if incognito {
            match account {
                Some(a) => tf!("{0} · Paused while Incognito is on", a.name),
                None => t("Paused while Incognito is on").into(),
            }
        } else {
            account.map(|a| a.name).unwrap_or_else(|| t("Personal recommendations, subscriptions, likes and history").into())
        };
        // 50–150% in 5% steps (21 values), shared with Ctrl + + / - / 0
        let scale_options: Vec<(f32, String)> = (0..=20)
            .map(|i| {
                let percent = 50 + i * 5;
                (percent as f32 / 100.0, format!("{percent}%"))
            })
            .collect();
        let scale_refs: Vec<(f32, &str)> = scale_options.iter().map(|(v, l)| (*v, l.as_str())).collect();

        let account_group = group(
            "Account & startup",
            |c, cx| {
                c.child(row_text(t("YouTube account"), &account_desc, account_ctl, cx))
                    .child({
                        let (desc, ctl) = if incognito {
                            let desc = match crate::api::web::stored_account_name().filter(|_| crate::api::web::has_stored_session()) {
                                Some(name) => tf!("{0} · Paused while Incognito is on", name),
                                None => t("Paused while Incognito is on").into(),
                            };
                            (
                                desc,
                                pill("web-incognito-off", Some("incognito"), "Turn off Incognito", cx)
                                    .on_click(|_, _, cx| crate::ui::app::set_incognito(false, cx)),
                            )
                        } else {
                            match crate::api::web::account_name().filter(|_| crate::api::web::connected()) {
                                Some(name) if crate::api::web::expired() => (
                                    tf!("{0}: YouTube no longer accepts this browser session, so videos you watch here don't reach your YouTube history. Connect it again", name),
                                    pill("web-in", Some("history"), "Connect", cx).on_click(|_, _, cx| crate::ui::app::open_web_sign_in(cx)),
                                ),
                                Some(name) => (
                                    tf!("Connected as {0}. Videos you watch here show in your YouTube history and resume where you stopped on your other devices", name),
                                    pill("web-out", Some("unlink"), "Disconnect", cx).on_click(|_, _, cx| crate::ui::app::disconnect_web(cx)),
                                ),
                                None if crate::api::auth::signed_in() => (
                                    "Your YouTube sign-in already does this: videos you watch here show in your YouTube history and resume on your phone. A browser session is a fallback for when that stops working".to_string(),
                                    pill("web-in", Some("history"), "Connect", cx).on_click(|_, _, cx| crate::ui::app::open_web_sign_in(cx)),
                                ),
                                None => (
                                    "Sign in through your browser so videos you watch here show in your YouTube history and resume on your phone. It also plays age-restricted videos and ones YouTube shows a bot check for".to_string(),
                                    pill("web-in", Some("history"), "Connect", cx).on_click(|_, _, cx| crate::ui::app::open_web_sign_in(cx)),
                                ),
                            }
                        };
                        row("YouTube watch history", &desc, ctl, cx)
                    })
                    .child(row(
                        "Show only YouTube playlists when saving",
                        "Hide local playlists in the Save to playlist menu when signed in",
                        switch("yt-pl-only", s.only_youtube_playlists_in_save, |s, v| s.only_youtube_playlists_in_save = v, cx),
                        cx,
                    ))
                    .child(row(
                        "Start page",
                        "",
                        self.choice(
                            "start",
                            &[
                                ("home".to_string(), "Home"),
                                ("subscriptions".to_string(), "Subscriptions"),
                                ("history".to_string(), "History"),
                                ("last".to_string(), "Restore previous session"),
                            ],
                            s.start_page.clone(),
                            |s, v| s.start_page = v,
                            cx,
                        ),
                        cx,
                    ))
                    .child(row(
                        "Cast over LAN",
                        crate::lan_cast::url(cx).unwrap_or("Send a YouTube link from your phone"),
                        if let Some(url) = crate::lan_cast::url(cx).map(str::to_owned) {
                            div()
                                .flex()
                                .gap_2()
                                .child(pill("cast-copy", Some("copy"), "Copy link", cx).on_click(move |_, _, cx| copy_to_clipboard(url.clone(), cx)))
                                .child(pill("cast-stop", None, "Stop", cx).on_click(|_, _, cx| crate::lan_cast::stop(cx)))
                        } else {
                            div().child(pill("cast-start", Some("play"), "Start", cx).on_click(|event, window, cx| {
                                let launch = |address, window: &mut Window, cx: &mut App| {
                                    if crate::lan_cast::start(address, window.window_handle(), cx).is_err() {
                                        toast(cx, t("Couldn't connect to the local network"));
                                    }
                                };
                                let addresses = crate::lan_cast::addresses().unwrap_or_default();
                                match addresses.as_slice() {
                                    [] => toast(cx, t("Couldn't connect to the local network")),
                                    [address] => launch(*address, window, cx),
                                    _ => {
                                        let choices = addresses
                                            .into_iter()
                                            .map(|address| {
                                                crate::ui::app::MenuItem::new("network", address.to_string(), move |window, cx| launch(address, window, cx))
                                            })
                                            .collect();
                                        crate::ui::app::open_menu(event.position(), choices, window, cx);
                                    }
                                }
                            }))
                        },
                        cx,
                    ))
                    .child(row(
                        "Always show tab bar",
                        "Keep the tab bar visible even when only one tab is open",
                        switch("tbar", s.always_show_tab_bar, |s, v| s.always_show_tab_bar = v, cx),
                        cx,
                    ))
                    .when(cfg!(windows), |card| {
                        card.child(row(
                            "Minimize to tray",
                            "Keep TinyTube open in the Windows notification area when you minimize or close it",
                            switch("minimize-to-tray", s.minimize_to_tray, |s, v| s.minimize_to_tray = v, cx),
                            cx,
                        ))
                    })
            },
            cx,
        );

        let appearance_group = group(
            "Appearance & layout",
            |c, cx| {
                c.child(row(
                    "UI style",
                    "Layout density, surfaces, and visual character",
                    ui_style_selector("ui-style", s.ui_style, cx),
                    cx,
                ))
                .child(row(
                    "Theme",
                    "",
                    self.choice("theme", &[("dark".to_string(), "Dark"), ("light".to_string(), "Light"), ("system".to_string(), "System")], s.theme.clone(), |s, v| {
                        s.theme = v;
                        s.active_custom_theme = None;
                    }, cx),
                    cx,
                ))
                .child(row(
                    "Background opacity",
                    "Adjust window background transparency (100% is fully opaque)",
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap_2()
                        .child(self.background_opacity_slider(s.background_opacity, cx))
                        .child(
                            pill(
                                "lo-toggle",
                                Some(if self.show_layer_opacity { "chevron-up" } else { "sliders-horizontal" }),
                                if self.show_layer_opacity { "Hide layers" } else { "Per layer" },
                                cx,
                            )
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.show_layer_opacity = !this.show_layer_opacity;
                                cx.notify();
                            })),
                        ),
                    cx,
                ))
                .when(self.show_layer_opacity, |d| {
                    d.child(stacked_row(
                        "Per-layer opacity",
                        "Override transparency independently for each background layer",
                        self.render_layer_opacity_panel(&s, cx),
                        cx,
                    ))
                })
                .child(row("Accent color", "Switches, highlights, progress and the seek bar", accent_swatches(s.accent, cx), cx))
                .child(row(
                    "Animations",
                    "Transition style for menus, panels, player controls and pages",
                    self.choice(
                        "animations",
                        &crate::ui::motion::OPTIONS.iter().map(|&(k, l)| (k.to_string(), l)).collect::<Vec<_>>(),
                        s.animations.clone(),
                        |s, v| s.animations = v,
                        cx,
                    ),
                    cx,
                ))
                .child(row("Interface size", "", self.choice("scale", &scale_refs, s.ui_scale, |s, v| s.ui_scale = v, cx), cx))
                .child(row(
                    "Density",
                    "",
                    self.choice("density", &[("compact".to_string(), "Compact"), ("default".to_string(), "Default"), ("comfortable".to_string(), "Comfortable")], s.density.clone(), |s, v| s.density = v, cx),
                    cx,
                ))
                .child(row(
                    "Thumbnail corners",
                    "",
                    self.choice("radius", &[(0.0f32, "Square"), (6.0, "Small"), (12.0, "Rounded"), (18.0, "Large")], s.thumb_radius, |s, v| s.thumb_radius = v, cx),
                    cx,
                ))
                .child(row(
                    "Up next thumbnail size",
                    "",
                    self.choice("up-next-thumbnail-size", store::UP_NEXT_THUMBNAIL_SIZES, s.up_next_thumbnail_width, |s, v| s.up_next_thumbnail_width = v, cx),
                    cx,
                ))
                .child(row(
                    "Grid columns",
                    "",
                    self.choice("cols", &[(0u32, "Auto"), (3, "3"), (4, "4"), (5, "5"), (6, "6")], s.grid_columns, |s, v| s.grid_columns = v, cx),
                    cx,
                ))
                .child(row("Play videos on hover", "Muted preview when the pointer rests on a thumbnail", switch("hovp", s.hover_preview, |s, v| s.hover_preview = v, cx), cx))
                .child(row(
                    "Show video quality on thumbnails",
                    "Display the highest playable online resolution on video thumbnails",
                    switch("thumb-q", s.show_thumbnail_quality, |s, v| s.show_thumbnail_quality = v, cx),
                    cx,
                ))
                .child(row(
                    "Always show scrollbars",
                    "Otherwise they appear when the pointer is over a page. Drag one, or click its track, to scroll",
                    switch("sbar", s.always_scrollbars, |s, v| s.always_scrollbars = v, cx),
                    cx,
                ))
                .child(row(
                    "Smooth scrolling",
                    "Glide the page after each mouse-wheel notch or scroll key. Turn off if the motion is uncomfortable",
                    switch("smooth-scroll", s.smooth_scrolling, set_smooth_scrolling, cx),
                    cx,
                ))
                .child(row(
                    "Middle-click autoscroll",
                    "Hold the middle button and move the pointer to scroll, then release to stop. You can also middle-click to start and click again to stop.",
                    switch("middle-click-scroll", s.middle_click_scroll, |s, v| s.middle_click_scroll = v, cx),
                    cx,
                ))
            },
            cx,
        );

        let locale_group = group(
            "Language & region",
            |c, cx| {
                c.child(row("App language", "", self.app_language(s.app_language, cx), cx))
                    .child(row("Region", "Trending, Explore and search results", self.dropdown("dd-region", crate::locale::REGIONS, s.region.clone(), |s, v| s.region = v, cx), cx))
                    .child(row("YouTube language", "Titles, dates and YouTube's text", self.dropdown("dd-lang", crate::locale::LANGUAGES, s.language.clone(), |s, v| s.language = v, cx), cx))
                    .child(row(
                        "Original video titles",
                        "Use the creator's title when you open a video",
                        switch("original-video-titles", s.original_video_titles, |s, v| s.original_video_titles = v, cx),
                        cx,
                    ))
            },
            cx,
        );

        let custom_themes_group = self.render_custom_themes_group(&s, cx);
        let voice_search_group = self.render_voice_search_group(&s, cx);

        div()
            .flex()
            .flex_col()
            .gap_5()
            .children(account_group)
            .children(appearance_group)
            .children(custom_themes_group)
            .children(locale_group)
            .children(voice_search_group)
    }

    fn player(&self, cx: &mut Context<Self>) -> Div {
        let s = store::settings_snapshot();
        let p = pal(cx);

        let playback_group = group(
            "Playback & quality",
            |c, cx| {
                c.child(row(
                    "Default quality",
                    "Maximum resolution to start videos at. Above 4K, videos are scaled down to 4K",
                    self.choice(
                        "q",
                        &[(4320u32, "8K"), (2160, "4K"), (1440, "1440p"), (1080, "1080p"), (720, "720p"), (480, "480p"), (360, "360p")],
                        s.default_quality,
                        |s, v| s.default_quality = v,
                        cx,
                    ),
                    cx,
                ))
                .child(row("Remember last quality", "Use the quality you picked last as the default", switch("rq", s.remember_quality, |s, v| s.remember_quality = v, cx), cx))
                .child(row("Enhanced bitrate", "Picks the highest-bitrate stream YouTube offers for the chosen quality", switch("ebr", s.enhanced_bitrate, |s, v| s.enhanced_bitrate = v, cx), cx))
                .child(row(
                    "Preferred codec",
                    "",
                    self.choice("codec", &[("vp9".to_string(), "VP9"), ("av1".to_string(), "AV1"), ("h264".to_string(), "H.264")], s.codec_pref.clone(), |s, v| s.codec_pref = v, cx),
                    cx,
                ))
                .child(row("Hardware decoding", "Takes effect after restart", switch("hw", s.hwdec, |s, v| s.hwdec = v, cx), cx))
                .child(row(
                    "Full-resolution rendering",
                    "Render video at its native size, up to 4K, instead of downscaling it to the player. Sharper, but uses more CPU and GPU",
                    switch("fullres", s.full_resolution, |s, v| s.full_resolution = v, cx),
                    cx,
                ))
                .child(row(
                    "Default speed",
                    "",
                    self.choice("speed", &[(0.75f64, "0.75x"), (1.0, "1x"), (1.25, "1.25x"), (1.5, "1.5x"), (1.75, "1.75x"), (2.0, "2x")], s.default_speed, |s, v| s.default_speed = v, cx),
                    cx,
                ))
                .child(row("Remember speed across videos", "", switch("rspeed", s.remember_speed, |s, v| s.remember_speed = v, cx), cx))
                .child(row("Remember speed per channel", "", switch("rsp", s.remember_speed_per_channel, |s, v| s.remember_speed_per_channel = v, cx), cx))
                .child(row("Autoplay next video", "", switch("autoplay", s.autoplay_next, |s, v| s.autoplay_next = v, cx), cx))
                .child(row("Resume where you left off", "", switch("resume", s.resume_playback, |s, v| s.resume_playback = v, cx), cx))
                .child(row("Loop videos by default", "", switch("loop", s.loop_video, |s, v| s.loop_video = v, cx), cx))
                .child(row(
                    "Background play",
                    "Keep playing when the window is minimized (off: pause, resume on restore)",
                    switch("bgp", s.background_play, |s, v| s.background_play = v, cx),
                    cx,
                ))
                .child(row(
                    "Independent tab playback",
                    "Play up to three tabs at once. Restart TinyTube to apply.",
                    switch("independent-tab-playback", s.independent_tab_playback, |s, v| s.independent_tab_playback = v, cx),
                    cx,
                ))
                .child(row("Audio only mode", "", switch("ao", s.audio_only, |s, v| s.audio_only = v, cx), cx))
                .child(row("Force original audio", "Play the original language instead of auto-dubbed tracks", switch("orig", s.original_audio, |s, v| s.original_audio = v, cx), cx))
                .child(row(
                    "Normalize volume",
                    "Turn loud videos down to YouTube's level. Works with the equalizer",
                    switch("norm-vol", s.normalize_volume, |s, v| s.normalize_volume = v, cx),
                    cx,
                ))
            },
            cx,
        );

        let window_group = group(
            "Window & controls",
            |c, cx| {
                c.child(row("Theater mode", "Use the wider player layout when opening a video", switch("theater-mode", s.theater_mode, |s, v| s.theater_mode = v, cx), cx))
                    .child(row(
                        "Full-height theater mode",
                        "Fit the video in the space below the top bar and tabs.",
                        switch("theater-full-height", s.theater_full_height, |s, v| s.theater_full_height = v, cx),
                        cx,
                    ))
                    .child(row(
                        "Minimize to miniplayer / Picture-in-Picture when closing a video",
                        "Keep playing in the mini player after you leave a video page or close its tab. Off: stop playback.",
                        switch("miniplayer-on-leave", s.miniplayer_on_leave, |s, v| s.miniplayer_on_leave = v, cx),
                        cx,
                    ))
                    .child(row(
                        "Mini player while scrolling",
                        "Show the mini player when scrolling down past the video on a watch page",
                        switch("miniplayer-while-scrolling", s.miniplayer_while_scrolling, |s, v| s.miniplayer_while_scrolling = v, cx),
                        cx,
                    ))
                    .child(row(
                        "Picture-in-picture above other apps",
                        "",
                        switch("pip-always-on-top", s.pip_always_on_top, |s, v| s.pip_always_on_top = v, cx),
                        cx,
                    ))
                    .child(row(
                        "Automatic picture-in-picture",
                        "Open picture-in-picture when you minimize the window while a video plays, and close it when you bring the window back",
                        switch(
                            "auto-pip",
                            s.auto_pip,
                            |s, v| {
                                s.auto_pip = v;
                                if v {
                                    s.pause_when_unfocused = false;
                                }
                            },
                            cx,
                        ),
                        cx,
                    ))
                    .child(row(
                        "Pause when window is minimized or unfocused",
                        "Automatically pause video when the window is minimized or covered by another window, and resume when brought back to front. Cannot be enabled together with Picture-in-Picture.",
                        switch(
                            "pause-unfocused",
                            s.pause_when_unfocused,
                            |s, v| {
                                s.pause_when_unfocused = v;
                                if v {
                                    s.auto_pip = false;
                                }
                            },
                            cx,
                        ),
                        cx,
                    ))
                    .child(row(
                        "Aspect ratio",
                        "Crop the black bars of letterboxed films to fill an ultrawide screen, or zoom the picture. Z changes it while watching",
                        self.choice("aspect", &crate::player::aspect::MODES.iter().map(|&(v, l)| (v.to_string(), l)).collect::<Vec<_>>(), s.aspect_mode.clone(), |s, v| s.aspect_mode = v, cx),
                        cx,
                    ))
                    .child(row("Show video title in player", "Display the title in the upper-left corner of the player", switch("spt", s.show_player_title, |s, v| s.show_player_title = v, cx), cx))
                    .child(row("Double-click for fullscreen", "", switch("dcf", s.double_click_fullscreen, |s, v| s.double_click_fullscreen = v, cx), cx))
                    .child(row("Scroll over video to change volume", "", switch("video-wheel-volume", s.video_wheel_volume, |s, v| s.video_wheel_volume = v, cx), cx))
                    .child(row("Exit fullscreen when a video ends", "", switch("efe", s.exit_fullscreen_at_end, |s, v| s.exit_fullscreen_at_end = v, cx), cx))
                    .child(row(
                        "Controls shade",
                        "Gradient behind the player controls",
                        self.choice("shade", &[("light".to_string(), "Subtle"), ("default".to_string(), "Default"), ("strong".to_string(), "Strong")], s.controls_shade.clone(), |s, v| s.controls_shade = v, cx),
                        cx,
                    ))
                    .child(row("Hide controls after", "", self.choice("hide", &[(1500u64, "1.5s"), (2500, "2.5s"), (4000, "4s"), (8000, "8s")], s.controls_hide_ms, |s, v| s.controls_hide_ms = v, cx), cx))
                    .child(row("Seek bar preview thumbnails", "", switch("sbprev", s.show_storyboard, |s, v| s.show_storyboard = v, cx), cx))
                    .child(row("Arrow key seek step", "", self.choice("step", &[(5.0f64, "5s"), (10.0, "10s"), (15.0, "15s"), (30.0, "30s")], s.seek_step, |s, v| s.seek_step = v, cx), cx))
                    .child({
                        let ext_input = self.input("external");
                        let ext_input_browse = ext_input.clone();
                        let ext_input_reset = ext_input.clone();
                        let cur_ext = s.external_player.trim().to_string();
                        let first_detected = self.detected_players.first();
                        let auto_label = match first_detected {
                            Some(dp) => format!("{} ({})", t("Automatic"), dp.name),
                            None => t("Automatic").to_string(),
                        };
                        let dd_label = if cur_ext.is_empty() {
                            auto_label.clone()
                        } else if let Some(dp) = self.detected_players.iter().find(|dp| {
                            if cfg!(windows) {
                                dp.command.eq_ignore_ascii_case(&cur_ext)
                            } else {
                                dp.command == cur_ext
                            }
                        }) {
                            dp.name.to_string()
                        } else if let Some(app_id) = cur_ext.strip_prefix("flatpak:") {
                            app_id.rsplit('.').next().unwrap_or(app_id).to_string()
                        } else {
                            std::path::Path::new(&cur_ext)
                                .file_name()
                                .map(|f| f.to_string_lossy().into_owned())
                                .unwrap_or_else(|| cur_ext.clone())
                        };
                        let mut dd_items: Vec<(String, String, bool, String)> = vec![(
                            auto_label,
                            String::new(),
                            cur_ext.is_empty(),
                            String::new(),
                        )];
                        for dp in &self.detected_players {
                            let active = !cur_ext.is_empty()
                                && if cfg!(windows) {
                                    dp.command.eq_ignore_ascii_case(&cur_ext)
                                } else {
                                    dp.command == cur_ext
                                };
                            dd_items.push((dp.name.to_string(), String::new(), active, dp.command.clone()));
                        }
                        let desc = match first_detected {
                            Some(dp) => tf!("Leave empty to use {0}, which is installed. Or enter the path to another player", dp.name),
                            None => t("Leave empty to use VLC or mpv when installed, or your default player. Or enter the path to another player").to_string(),
                        };
                        let p = pal(cx);
                        stacked_row(
                            "External player",
                            &desc,
                            div()
                                .flex()
                                .flex_col()
                                .gap_2()
                                .w_full()
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .flex_wrap()
                                        .gap_2()
                                        .child(self.select(
                                            "dd-ext-player",
                                            dd_label,
                                            260.,
                                            dd_items,
                                            |s, v| s.external_player = v,
                                            cx,
                                        ))
                                        .child(
                                            pill("ext-browse", Some("folder-open"), "Choose player", cx)
                                                .flex_none()
                                                .on_click(move |_, window, cx| {
                                                    let win_handle = window.window_handle();
                                                    let input = ext_input_browse.clone();
                                                    let rx = cx.prompt_for_paths(PathPromptOptions {
                                                        files: true,
                                                        directories: false,
                                                        multiple: false,
                                                        prompt: Some(t("External player").into()),
                                                    });
                                                    cx.spawn(async move |cx| {
                                                        if let Ok(Ok(Some(paths))) = rx.await
                                                            && let Some(path) = paths.into_iter().next()
                                                        {
                                                            let chosen = path.to_string_lossy().into_owned();
                                                            store::update_settings(|s| s.external_player = chosen.clone());
                                                            let _ = win_handle.update(cx, |_, window, cx| {
                                                                input.update(cx, |i, cx| i.set_value(chosen, window, cx));
                                                                toast(cx, t("Saved"));
                                                                cx.refresh_windows();
                                                            });
                                                        }
                                                    })
                                                    .detach();
                                                }),
                                        )
                                        .when(!cur_ext.is_empty(), |d| {
                                            d.child(
                                                pill("ext-reset", Some("rotate-ccw"), "Reset", cx)
                                                    .flex_none()
                                                    .on_click(move |_, window, cx| {
                                                        store::update_settings(|s| s.external_player.clear());
                                                        ext_input_reset.update(cx, |i, cx| i.set_value("", window, cx));
                                                        cx.refresh_windows();
                                                    }),
                                            )
                                        }),
                                )
                                .child(
                                    div()
                                        .w_full()
                                        .px_3()
                                        .py_1()
                                        .rounded_lg()
                                        .border_1()
                                        .border_color(p.border)
                                        .bg(p.bg)
                                        .child(Input::new(&ext_input).appearance(false)),
                                ),
                            cx,
                        )
                    })
            },
            cx,
        );

        let features_group = group(
            "Features & enhancements",
            |c, cx| {
                let note = QUERY.with(|q| q.borrow().is_empty()).then(|| {
                    div()
                        .flex()
                        .items_center()
                        .gap_3()
                        .my_2()
                        .px_4()
                        .py_3()
                        .rounded_lg()
                        .bg(p.accent.opacity(0.12))
                        .child(icon("sparkles").size_5().text_color(p.accent))
                        .child(
                            div()
                                .text_sm()
                                .text_color(p.text)
                                .child(t("These are built into TinyTube, so they work without YouTube Premium and without signing in.")),
                        )
                });
                c.children(note)
                    .child(row("Most replayed graph", "Heat line above the seek bar", switch("heat", s.show_heatmap, |s, v| s.show_heatmap = v, cx), cx))
                    .child(row("Jump ahead", "Button to skip to the most replayed part", switch("jump", s.jump_ahead, |s, v| s.jump_ahead = v, cx), cx))
                    .child(row("Ambient mode", "Soft glow of the video's colors around the player", switch("amb", s.ambient_mode, |s, v| s.ambient_mode = v, cx), cx))
                    .child(row(
                        "Annotations",
                        "Notes and links on older videos, restored from the Annotations Restored archive",
                        switch("ann", s.annotations, |s, v| s.annotations = v, cx),
                        cx,
                    ))
            },
            cx,
        );

        let shorts_group = group(
            "Shorts",
            |c, cx| {
                c.child(row("Shorts: play next automatically", "Move to the next Short when one ends", switch("sha", s.shorts_autoadvance, |s, v| s.shorts_autoadvance = v, cx), cx))
                    .child(row(
                        "Preload upcoming Shorts",
                        "Buffer the start of this many videos ahead of playback",
                        self.choice(
                            "shorts-preload",
                            &[(0, "Off"), (1, "1"), (2, "2"), (3, "3"), (4, "4"), (5, "5")],
                            s.shorts_preload.min(crate::player::shorts_preload::MAX_AHEAD),
                            |s, v| s.shorts_preload = v,
                            cx,
                        ),
                        cx,
                    ))
                    .child(row("Open Shorts in the regular player", "", switch("shp", s.shorts_in_player, |s, v| s.shorts_in_player = v, cx), cx))
                    .child(row(
                        "YouTube-style Shorts layout",
                        "Place channel info outside the video (like YouTube) with customizable controls",
                        switch("shyt", s.shorts_yt_layout, |s, v| s.shorts_yt_layout = v, cx),
                        cx,
                    ))
                    .when(s.shorts_yt_layout, |d| {
                        d.child(row(
                            "Edge navigation buttons",
                            "Place the up/down Short buttons on the far right edge",
                            switch("shen", s.shorts_edge_nav, |s, v| s.shorts_edge_nav = v, cx),
                            cx,
                        ))
                        .child(row("Show Subscribe button", "", switch("shsub", s.shorts_show_subscribe, |s, v| s.shorts_show_subscribe = v, cx), cx))
                        .child(row("Show Dislike button", "", switch("shdis", s.shorts_show_dislike, |s, v| s.shorts_show_dislike = v, cx), cx))
                    })
            },
            cx,
        );

        div()
            .flex()
            .flex_col()
            .gap_5()
            .children(playback_group)
            .children(window_group)
            .children(features_group)
            .children(shorts_group)
    }

    fn captions(&self, cx: &mut Context<Self>) -> Div {
        let s = store::settings_snapshot();
        let caption_size = self.cap_drag.unwrap_or(s.caption_size);

        let subtitles_group = group(
            "Subtitles/CC",
            |c, cx| {
                c.child(row("Captions on by default", "", switch("cc", s.captions_enabled, |s, v| s.captions_enabled = v, cx), cx))
                    .child(row("Caption language", "Preferred subtitle track", self.dropdown("dd-cap", crate::locale::CAPTION_LANGUAGES, s.captions_lang.clone(), |s, v| s.captions_lang = v, cx), cx))
                    .child(row("Caption size", "", self.caption_size_slider(caption_size, cx), cx))
                    .child(row(
                        "Caption alignment",
                        "",
                        self.choice("capalign", &CAPTION_ALIGNS.iter().map(|&(v, l)| (v.to_string(), l)).collect::<Vec<_>>(), s.caption_align.clone(), |s, v| s.caption_align = v, cx),
                        cx,
                    ))
                    .child(row(
                        "Caption font",
                        "",
                        self.choice("capfont", &CAPTION_FONTS.iter().map(|&(v, l)| (v.to_string(), l)).collect::<Vec<_>>(), s.caption_font.clone(), |s, v| s.caption_font = v, cx),
                        cx,
                    ))
                    .child(row("Caption color", "", self.choice("capcolor", CAPTION_COLORS, s.caption_color, |s, v| s.caption_color = v, cx), cx))
                    .child(row("Caption opacity", "", self.choice("capop", OPACITIES, s.caption_opacity, |s, v| s.caption_opacity = v, cx), cx))
                    .child(row("Caption background", "", switch("capbg", s.caption_background, |s, v| s.caption_background = v, cx), cx))
                    .when(s.caption_background, |d| {
                        d.child(row("Background color", "", self.choice("capbgc", CAPTION_COLORS, s.caption_bg_color, |s, v| s.caption_bg_color = v, cx), cx))
                            .child(row("Background opacity", "", self.choice("capbgo", OPACITIES, s.caption_bg_opacity, |s, v| s.caption_bg_opacity = v, cx), cx))
                    })
                    .when(!s.caption_background, |d| {
                        d.child(row(
                            "Character edge",
                            "Around the text when there's no background",
                            self.choice(
                                "capedge",
                                &CAPTION_EDGES.iter().map(|&(v, l)| (v.to_string(), l)).collect::<Vec<_>>(),
                                s.caption_edge.clone(),
                                |s, v| s.caption_edge = v,
                                cx,
                            ),
                            cx,
                        ))
                    })
                    .child(row("Preview", "", caption_preview(&s, caption_size), cx))
            },
            cx,
        );

        let text_tr_group = group(
            "Text translation",
            |c, cx| {
                c.child(row(
                    "Source language",
                    "Source language for translation (Auto-detect by default)",
                    self.translation_dropdown("dd-trans-src-lang", true, s.translate_source_lang.clone(), |s, v| s.translate_source_lang = v, cx),
                    cx,
                ))
                .child(row(
                    "Translation language",
                    "Target language for translating comments and video descriptions",
                    self.translation_dropdown("dd-trans-lang", false, s.translate_lang.clone(), |s, v| s.translate_lang = v, cx),
                    cx,
                ))
                .child(row(
                    "Translation engine",
                    "Automatic fallback to the other engine if one fails",
                    self.choice(
                        "tr-engine",
                        &crate::api::translate::ENGINES.iter().map(|&(k, l)| (k.to_string(), l)).collect::<Vec<_>>(),
                        s.translate_engine.clone(),
                        |s, v| s.translate_engine = v,
                        cx,
                    ),
                    cx,
                ))
            },
            cx,
        );

        let sub_tr_group = group(
            "Real-time subtitle translation",
            |c, cx| {
                c.child(row(
                    "Real-time subtitle translation",
                    "Translates active subtitles live using the configured translation language and engine",
                    switch("sub-tr", s.sub_translate, |s, v| s.sub_translate = v, cx),
                    cx,
                ))
                .when(s.sub_translate, |d| {
                    d.child(row(
                        "Subtitle translation language",
                        "Target language for real-time subtitle translation (separate from general translation)",
                        self.translation_dropdown("dd-sub-tr-lang", false, s.sub_translate_lang.clone(), |s, v| s.sub_translate_lang = v, cx),
                        cx,
                    ))
                    .child(row(
                        "Subtitle translation engine",
                        "Engine for real-time subtitle translation (separate from general translation)",
                        self.choice(
                            "sub-tr-engine",
                            &crate::api::translate::ENGINES.iter().map(|&(v, l)| (v.to_string(), l)).collect::<Vec<_>>(),
                            s.sub_translate_engine.clone(),
                            |s, v| s.sub_translate_engine = v,
                            cx,
                        ),
                        cx,
                    ))
                    .child(row(
                        "Bilingual subtitles",
                        "Show the original subtitle above the translation",
                        switch("sub-bi", s.sub_bilingual, |s, v| s.sub_bilingual = v, cx),
                        cx,
                    ))
                })
            },
            cx,
        );

        let chat_tr_group = group(
            "Live chat translation",
            |c, cx| {
                c.child(row(
                    "Live chat translation language",
                    "Target language for live chat translation (separate from general & subtitle translation)",
                    self.translation_dropdown("dd-chat-tr-lang", false, s.chat_translate_lang.clone(), |s, v| s.chat_translate_lang = v, cx),
                    cx,
                ))
                .child(row(
                    "Live chat translation engine",
                    "Engine for live chat translation (separate from general & subtitle translation)",
                    self.choice(
                        "chat-tr-engine",
                        &crate::api::translate::ENGINES.iter().map(|&(v, l)| (v.to_string(), l)).collect::<Vec<_>>(),
                        s.chat_translate_engine.clone(),
                        |s, v| s.chat_translate_engine = v,
                        cx,
                    ),
                    cx,
                ))
                .child(row(
                    "Bilingual live chat",
                    "Show the original message below the translation",
                    switch("chat-bi", s.chat_bilingual, |s, v| s.chat_bilingual = v, cx),
                    cx,
                ))
            },
            cx,
        );

        div()
            .flex()
            .flex_col()
            .gap_5()
            .children(subtitles_group)
            .children(text_tr_group)
            .children(sub_tr_group)
            .children(chat_tr_group)
    }

    fn sponsorblock(&self, cx: &mut Context<Self>) -> Div {
        let s = store::settings_snapshot();
        let sb_group = group(
            "SponsorBlock",
            |mut c, cx| {
                c = c
                    .child(row("Enable SponsorBlock", "", switch("sb", s.sponsorblock, |s, v| s.sponsorblock = v, cx), cx))
                    .child(row("Show skip notifications", "With an “Unskip” button", switch("sbn", s.sb_notify, |s, v| s.sb_notify = v, cx), cx))
                    .child(row("Minimum segment duration (seconds)", "", text_field(&self.input("sb_min"), 100., cx), cx))
                    .child(row("Server", "", text_field(&self.input("sb_server"), 320., cx), cx))
                    .child(stacked_row(
                        "Private user ID",
                        "Paste the ID from the SponsorBlock extension or another app, or generate one. Keep it secret.",
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .w_full()
                            .child({
                                let p = pal(cx);
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .px_3()
                                    .py_1()
                                    .rounded_lg()
                                    .border_1()
                                    .border_color(p.border)
                                    .bg(p.bg)
                                    .child(Input::new(&self.input("sb_user_id")).appearance(false))
                            })
                            .when(!s.sb_user_id.is_empty(), |d| {
                                let id = s.sb_user_id.clone();
                                d.child(pill("sbid-copy", Some("copy"), "Copy", cx).flex_none().on_click(move |_, _, cx| {
                                    copy_to_clipboard(id.clone(), cx);
                                    toast(cx, t("Private ID copied"));
                                }))
                            })
                            .child(pill("sbid-gen", Some("key-round"), "Generate", cx).flex_none().on_click(cx.listener(|this, _, window, cx| {
                                let id = crate::api::services::new_sb_user_id();
                                store::update_settings(|s| s.sb_user_id = id.clone());
                                this.input("sb_user_id").update(cx, |i, cx| i.set_value(id, window, cx));
                                toast(cx, t("New SponsorBlock ID created"));
                                this.load_sb_stats(cx);
                                after_change("sbid", window, cx);
                            }))),
                        cx,
                    ));
                for (cat, name, color) in SB_CATEGORIES {
                    let cur = s.sb_actions.get(*cat).cloned().unwrap_or_else(|| "off".into());
                    let opts: Vec<(String, &str)> = [("skip", "Auto skip"), ("ask", "Ask"), ("show", "Show in seek bar"), ("off", "Off")]
                        .into_iter()
                        .filter(|(v, _)| !(*cat == "poi_highlight" && (*v == "skip" || *v == "ask")))
                        .map(|(v, l)| (v.to_string(), l))
                        .collect();
                    let items = opts.iter().map(|(v, l)| (t(l).to_string(), String::new(), *v == cur, (cat.to_string(), v.clone()))).collect();
                    let label = opts.iter().find(|(v, _)| *v == cur).map(|(_, l)| t(l).to_string()).unwrap_or_default();
                    let id: &'static str = Box::leak(format!("sbcat-{cat}").into_boxed_str());
                    let ctl = self.select(
                        id,
                        label,
                        180.,
                        items,
                        |s, (c, v): (String, String)| {
                            s.sb_actions.insert(c, v);
                        },
                        cx,
                    );
                    c = c.child(row(name, "", div().flex().items_center().gap_3().child(div().size_3().rounded_full().bg(rgb(*color))).child(ctl), cx));
                }
                c
            },
            cx,
        );

        let dearrow_group = group(
            "DeArrow & Dislikes",
            |c, cx| {
                c.child(row("DeArrow titles", "", switch("dat", s.dearrow_titles, |s, v| s.dearrow_titles = v, cx), cx))
                    .child(row("DeArrow thumbnails", "", switch("dath", s.dearrow_thumbnails, |s, v| s.dearrow_thumbnails = v, cx), cx))
                    .child(row("Return YouTube Dislike", "", switch("ryd", s.ryd, |s, v| s.ryd = v, cx), cx))
            },
            cx,
        );

        div().flex().flex_col().gap_5().child(self.sb_stats_card(cx)).children(sb_group).children(dearrow_group)
    }

    /// Contribution stats for the private ID, like the extension's popup.
    fn sb_stats_card(&self, cx: &mut Context<Self>) -> AnyElement {
        let p = pal(cx);
        let s = store::settings_snapshot();
        if s.sb_user_id.trim().is_empty() || !matches_settings_search(&[t("sponsorblock stats contributions segments saved")]) {
            return div().into_any_element();
        }
        let stat = |value: String, label: &str| {
            div()
                .flex()
                .flex_col()
                .flex_1()
                .gap_1()
                .p_4()
                .rounded_lg()
                .bg(p.bg)
                .child(div().text_xl().font_weight(FontWeight::BOLD).text_color(p.text).child(value))
                .child(div().text_xs().text_color(p.text2).child(t(label).to_string()))
        };
        let body = match &self.sb_stats {
            None => div().py_3().text_sm().text_color(p.text2).child(t("Loading your stats…")).into_any_element(),
            Some(Err(e)) => div()
                .flex()
                .items_center()
                .justify_between()
                .py_3()
                .child(div().text_sm().text_color(p.text2).child(tf!("Couldn't load stats: {0}", e)))
                .child(pill("sb-retry", Some("refresh-cw"), "Retry", cx).on_click(cx.listener(|this, _, _, cx| this.load_sb_stats(cx))))
                .into_any_element(),
            Some(Ok(u)) => {
                let fmt = crate::api::services::compact_count;
                div()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .py_3()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .text_sm()
                            .text_color(p.text)
                            .child(icon("shield-check").size_4().text_color(p.accent))
                            .child(if u.user_name.is_empty() { t("Your contributions").to_string() } else { tf!("{0}, your contributions", u.user_name) })
                            .when(u.vip, |d| d.child(div().px_2().rounded_full().bg(p.accent).text_xs().text_color(white()).child("VIP"))),
                    )
                    .child(
                        div()
                            .flex()
                            .gap_3()
                            .child(stat(fmt(u.segments), "segments submitted"))
                            .child(stat(fmt(u.views), "skips by others"))
                            .child(stat(crate::api::services::format_saved_minutes(u.minutes_saved), "of people's time saved"))
                            .child(stat(format!("{:.1}", u.reputation), "reputation")),
                    )
                    .when(u.segments == 0, |d| d.child(div().text_xs().text_color(p.text2).child(t("No submissions yet for this ID. Segments you submit will count here."))))
                    .when(u.warnings > 0, |d| d.child(div().text_xs().text_color(p.text2).child(tf!("{0} active warning(s) on this account", u.warnings))))
                    .into_any_element()
            }
        };
        card(cx)
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .pt_2()
                    .child(div().text_sm().font_weight(FontWeight::SEMIBOLD).text_color(p.text).child(t("Your SponsorBlock stats")))
                    .child(icon_button("sb-refresh", "refresh-cw", cx).on_click(cx.listener(|this, _, _, cx| this.load_sb_stats(cx)))),
            )
            .child(body)
            .into_any_element()
    }

    fn feeds(&self, cx: &mut Context<Self>) -> Div {
        let p = pal(cx);
        let s = store::settings_snapshot();
        let searching = QUERY.with(|q| !q.borrow().is_empty());

        let subs_group = group(
            "Subscriptions",
            |c, cx| {
                c.child(row(
                    "Feed source",
                    "",
                    self.choice("fs", &[("full".to_string(), "Full"), ("rss".to_string(), "RSS")], s.feed_source.clone(), |s, v| s.feed_source = v, cx),
                    cx,
                ))
                .child(row("Include Shorts in feed", "Extra request per channel", switch("fis", s.feed_include_shorts, |s, v| s.feed_include_shorts = v, cx), cx))
                .child(row("Include live streams in feed", "", switch("fil", s.feed_include_live, |s, v| s.feed_include_live = v, cx), cx))
                .child(row("Group videos by day", "", switch("fgd", s.feed_group_by_day, |s, v| s.feed_group_by_day = v, cx), cx))
            },
            cx,
        );

        let filters_group = group(
            "Content filters",
            |c, cx| {
                c.child(row("Hide Home feed", "Keep recommendations off Home until you select a category", switch("hhf", s.hide_home_feed, |s, v| s.hide_home_feed = v, cx), cx))
                    .child(row(
                        "Mark AI & suspected AI videos",
                        "Show badges on videos that are AI-generated, use AI tools, or appear to be AI in search and feeds",
                        switch("mai", s.mark_ai_videos, |s, v| s.mark_ai_videos = v, cx),
                        cx,
                    ))
                    .child(row("Hide Shorts", "", switch("hs", s.hide_shorts, |s, v| s.hide_shorts = v, cx), cx))
                    .child(row("Hide live streams", "", switch("hl", s.hide_live, |s, v| s.hide_live = v, cx), cx))
                    .child(row("Hide scheduled live", "", switch("hu", s.hide_upcoming, |s, v| s.hide_upcoming = v, cx), cx))
                    .child(row("Hide members-only videos", "", switch("hmo", s.hide_members_only, |s, v| s.hide_members_only = v, cx), cx))
                    .child(row("Hide comments", "", switch("hc", s.hide_comments, |s, v| s.hide_comments = v, cx), cx))
                    .child(row("Hide related videos", "", switch("hr", s.hide_related, |s, v| s.hide_related = v, cx), cx))
                    .child(row("Hide description", "", switch("hd", s.hide_description, |s, v| s.hide_description = v, cx), cx))
                    .child(row("Hide view counts", "", switch("hv", s.hide_view_counts, |s, v| s.hide_view_counts = v, cx), cx))
                    .child(row("Show Shorts upload date", "", switch("ssd", s.show_shorts_date, |s, v| s.show_shorts_date = v, cx), cx))
                    .child(row("Show Shorts view count", "", switch("ssv", s.show_shorts_views, |s, v| s.show_shorts_views = v, cx), cx))
                    .child(row("Show live viewer count", "", switch("slv", s.show_live_viewers, |s, v| s.show_live_viewers = v, cx), cx))
                    .child(row("Hide subscriber counts", "", switch("hsc", s.hide_subscriber_counts, |s, v| s.hide_subscriber_counts = v, cx), cx))
                    .child(row("Hide channel avatars", "", switch("ha", s.hide_channel_avatars, |s, v| s.hide_channel_avatars = v, cx), cx))
                    .child(row("Hide chapters", "", switch("hch", s.hide_chapters, |s, v| s.hide_chapters = v, cx), cx))
                    .child(row("Hide Explore / trending", "", switch("he", s.hide_explore, |s, v| s.hide_explore = v, cx), cx))
                    .child(row("Hide watched videos in feeds", "", switch("hw2", s.hide_watched_in_feed, |s, v| s.hide_watched_in_feed = v, cx), cx))
            },
            cx,
        );

        let mut kw = div().flex().flex_wrap().gap_2();
        for k in s.blocked_keywords.iter() {
            let k2 = k.clone();
            kw = kw.child(
                div()
                    .id(SharedString::from(format!("kw-{k}")))
                    .flex()
                    .items_center()
                    .gap_1()
                    .px_3()
                    .py_1()
                    .rounded_full()
                    .bg(p.chip)
                    .text_sm()
                    .cursor_pointer()
                    .child(k.clone())
                    .child(icon("x").size_3().text_color(p.text2))
                    .on_click(move |_, _, cx| {
                        let k3 = k2.clone();
                        store::update_settings(|s| s.blocked_keywords.retain(|x| *x != k3));
                        cx.refresh_windows();
                    }),
            );
        }
        let mut chans = div().flex().flex_col();
        for (id, name) in s.blocked_channels.iter() {
            let id2 = id.clone();
            chans = chans.child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .py_1()
                    .child(div().text_sm().child(name.clone()))
                    .child(pill(SharedString::from(format!("unb-{id}")), None, "Unblock", cx).on_click(move |_, _, cx| {
                        let i = id2.clone();
                        store::update_settings(|s| s.blocked_channels.retain(|(c, _)| *c != i));
                        cx.refresh_windows();
                    })),
            );
        }
        let mut hidden = div().flex().flex_col();
        for (id, title) in s.hidden_videos.iter() {
            let id2 = id.clone();
            hidden = hidden.child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .py_1()
                    .child(div().min_w_0().flex_1().truncate().text_sm().child(title.clone()))
                    .child(pill(SharedString::from(format!("unh-{id}")), None, "Unhide", cx).on_click(move |_, _, cx| {
                        let i = id2.clone();
                        store::update_settings(|s| s.hidden_videos.retain(|(v, _)| *v != i));
                        cx.refresh_windows();
                    })),
            );
        }

        let blocked_group = group(
            "Blocked & hidden",
            |mut c, cx| {
                let b_kw = HITS.with(|h| h.get());
                c = c.child(row("Blocked keywords", "", div().border_b_1().border_color(p.border).w(px(280.)).child(Input::new(&self.keyword).appearance(false)), cx));
                if !searching || HITS.with(|h| h.get()) > b_kw {
                    c = c.child(div().py_3().child(kw));
                }

                let b_ch = HITS.with(|h| h.get());
                c = c.child(row(
                    "Blocked channels",
                    "",
                    pill("imp-freetube-hidden", Some("upload"), "Import from FreeTube", cx).on_click(|_, _, cx| {
                        let rx = cx.prompt_for_paths(PathPromptOptions {
                            files: true,
                            directories: false,
                            multiple: false,
                            prompt: Some(t("Choose FreeTube's settings.db").into()),
                        });
                        cx.spawn(async move |cx| {
                            if let Ok(Ok(Some(paths))) = rx.await
                                && let Some(path) = paths.into_iter().next()
                            {
                                let res = blocking(move || crate::import::import_freetube_blocked_channels(&path)).await;
                                cx.update(|cx| match res {
                                    Ok(n) if n > 0 => {
                                        toast(cx, tf!("Imported {0} blocked channels", n));
                                        cx.refresh_windows();
                                    }
                                    Ok(_) => toast(cx, t("No new blocked channels in this file")),
                                    Err(e) => toast(cx, tf!("Import failed: {0}", e)),
                                });
                            }
                        })
                        .detach();
                    }),
                    cx,
                ));
                if !searching || HITS.with(|h| h.get()) > b_ch {
                    c = c.child(div().py_2().child(if s.blocked_channels.is_empty() {
                        div().text_xs().text_color(p.text2).child(t("None")).into_any_element()
                    } else {
                        chans.into_any_element()
                    }));
                }

                let b_hid = HITS.with(|h| h.get());
                c = c.child(row("Hidden videos", "", div(), cx));
                if !searching || HITS.with(|h| h.get()) > b_hid {
                    c = c.child(div().py_2().child(if s.hidden_videos.is_empty() {
                        div().text_xs().text_color(p.text2).child(t("None")).into_any_element()
                    } else {
                        hidden.into_any_element()
                    }));
                }

                c.child(row(
                    "Show hide button on video cards",
                    "A × in the top-right corner hides a video, with a moment to undo it",
                    switch("hbc", s.hide_button_on_cards, |s, v| s.hide_button_on_cards = v, cx),
                    cx,
                ))
            },
            cx,
        );

        div().flex().flex_col().gap_5().children(subs_group).children(filters_group).children(blocked_group)
    }

    fn downloads(&self, cx: &mut Context<Self>) -> Div {
        let s = store::settings_snapshot();
        let dir = crate::offline::offline_dir();
        let dir_str = dir.to_string_lossy().into_owned();
        let dir_open = dir_str.clone();
        let portable = store::is_portable();
        let qualities: Vec<(String, &'static str)> = crate::offline::QUALITIES.iter().map(|&(k, l)| (k.to_string(), l)).collect();

        let dl_input = self.input("download_dir");
        let dl_dir_open = if s.download_dir.trim().is_empty() {
            dirs::download_dir()
                .map(|d| d.join("TinyTube").to_string_lossy().into_owned())
                .unwrap_or_else(|| ".".into())
        } else {
            s.download_dir.clone()
        };

        let dl_group = group(
            "Downloads",
            |c, cx| {
                let p = pal(cx);
                let dl_input_pick = dl_input.clone();
                c.child(stacked_row(
                    "Download folder",
                    "",
                    div()
                        .flex()
                        .items_center()
                        .flex_wrap()
                        .gap_2()
                        .w_full()
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(220.))
                                .px_3()
                                .py_1()
                                .rounded_lg()
                                .border_1()
                                .border_color(p.border)
                                .bg(p.bg)
                                .child(Input::new(&dl_input).appearance(false)),
                        )
                        .child(
                            pill("dl-dir-choose", Some("folder-cog"), "Change folder", cx)
                                .flex_none()
                                .on_click(move |_, window, cx| {
                                    let win_handle = window.window_handle();
                                    let input = dl_input_pick.clone();
                                    let rx = cx.prompt_for_paths(PathPromptOptions {
                                        files: false,
                                        directories: true,
                                        multiple: false,
                                        prompt: Some(t("Download folder").into()),
                                    });
                                    cx.spawn(async move |cx| {
                                        if let Ok(Ok(Some(paths))) = rx.await
                                            && let Some(d) = paths.into_iter().next()
                                        {
                                            let chosen = d.to_string_lossy().into_owned();
                                            store::update_settings(|s| {
                                                s.download_dir = chosen.clone();
                                                s.download_dir_chosen = true;
                                            });
                                            let _ = win_handle.update(cx, |_, window, cx| {
                                                input.update(cx, |i, cx| i.set_value(chosen, window, cx));
                                                toast(cx, t("Saved"));
                                                cx.refresh_windows();
                                            });
                                        }
                                    })
                                    .detach();
                                }),
                        )
                        .child(
                            pill("dl-dir-open", Some("folder-open"), "Open folder", cx)
                                .flex_none()
                                .on_click(move |_, _, _| {
                                    let dir = dl_dir_open.clone();
                                    std::thread::spawn(move || {
                                        let _ = std::fs::create_dir_all(&dir);
                                        let _ = open::that_detached(&dir);
                                    });
                                }),
                        ),
                    cx,
                ))
                    .child(row("File name", "Use {title}, {channel} and {id}. Leave empty for the default", text_field(&self.input("download_name"), 360., cx), cx))
                    .child(row(
                        "Default format",
                        "",
                        self.choice("df", &crate::downloads::FORMATS.iter().map(|&(k, l, _)| (k.to_string(), l)).collect::<Vec<_>>(), s.download_format.clone(), |s, v| s.download_format = v, cx),
                        cx,
                    ))
            },
            cx,
        );

        let offline_group = group(
            "Offline",
            |c, cx| {
                c.child(row(
                    "Enable offline viewing",
                    "Save videos to watch without an internet connection",
                    switch("off-en", s.offline_enabled, |s, v| s.offline_enabled = v, cx),
                    cx,
                ))
                .child(row(
                    "Offline storage folder",
                    &dir_str,
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .when(portable, |d| {
                            d.child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_1p5()
                                    .px_2p5()
                                    .py_1()
                                    .rounded_md()
                                    .bg(pal(cx).chip)
                                    .text_xs()
                                    .text_color(pal(cx).text2)
                                    .child(icon("lock").size_3p5().text_color(pal(cx).text2))
                                    .child(t("Portable mode — fixed folder")),
                            )
                        })
                        .when(!portable, |d| {
                            d.child(pill("off-dir-change", Some("folder-cog"), "Change folder", cx).on_click(|_, window, cx| {
                                let win_handle = window.window_handle();
                                let rx = cx.prompt_for_paths(PathPromptOptions {
                                    files: false,
                                    directories: true,
                                    multiple: false,
                                    prompt: Some(t("Offline storage folder").into()),
                                });
                                cx.spawn(async move |cx| {
                                    if let Ok(Ok(Some(paths))) = rx.await
                                        && let Some(d) = paths.into_iter().next()
                                    {
                                        let new_dir = d.to_string_lossy().into_owned();
                                        let cur_dir = crate::offline::offline_dir().to_string_lossy().into_owned();
                                        if new_dir == cur_dir {
                                            return;
                                        }
                                        let _ = win_handle.update(cx, |_, window, cx| {
                                            let count = crate::offline::ready_videos(cx).len();
                                            if count > 0 {
                                                crate::ui::app::open_dialog(
                                                    crate::ui::app::Dialog::OfflineDirChange { new_dir, count },
                                                    window,
                                                    cx,
                                                );
                                            } else {
                                                store::update_settings(|s| {
                                                    s.offline_dir = new_dir;
                                                });
                                                cx.refresh_windows();
                                            }
                                        });
                                    }
                                })
                                .detach();
                            }))
                        })
                        .child(pill("off-dir-open", Some("folder-open"), "Open folder", cx).on_click(move |_, _, _| {
                            let dir = dir_open.clone();
                            std::thread::spawn(move || {
                                let _ = std::fs::create_dir_all(&dir);
                                let _ = open::that_detached(&dir);
                            });
                        })),
                    cx,
                ))
                .child(row(
                    "Offline video quality",
                    "Resolution used when saving videos for offline viewing",
                    self.choice("off-q", &qualities, s.offline_quality.clone(), |s, v| s.offline_quality = v, cx),
                    cx,
                ))
                .child(row(
                    "Low disk space warning",
                    "Warn when the offline storage drive reaches this usage percentage",
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(text_field(&self.input("offline_warn_percent"), 96., cx))
                        .child(div().text_sm().text_color(pal(cx).text2).child(format!("% (0 = {})", t("Off")))),
                    cx,
                ))
                .child(row(
                    "Offline save limit",
                    "Lock saving offline videos when the drive reaches this usage percentage",
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(text_field(&self.input("offline_lock_percent"), 96., cx))
                        .child(div().text_sm().text_color(pal(cx).text2).child(format!("% (0 = {})", t("Off")))),
                    cx,
                ))
            },
            cx,
        );

        let tools_group = group(
            "External tools",
            |c, cx| {
                c.child(row(
                    "yt-dlp",
                    &match &self.ytdlp_version {
                        Some(v) => tf!("Installed ({0}). Downloads in every quality, with SponsorBlock chapters", v),
                        None => "Needed for downloads above 360p. TinyTube can fetch it for you".into(),
                    },
                    if let Some(f) = crate::downloads::ytdlp_fetch() {
                        fetch_progress("ytdlp-prog", f, cx)
                    } else if self.ytdlp_version.is_some() {
                        pill("ytu", Some("refresh-cw"), "Update", cx)
                            .on_click(|_, _, cx| {
                                cx.spawn(async move |cx| {
                                    let out = blocking(|| {
                                        crate::api::streams::ytdlp_path().map(|p| {
                                            let mut c = std::process::Command::new(p);
                                            c.arg("-U");
                                            crate::api::streams::hide_window(&mut c);
                                            c.output().map(|o| String::from_utf8_lossy(&o.stdout).lines().last().unwrap_or("").to_string()).unwrap_or_else(|e| e.to_string())
                                        })
                                    })
                                    .await;
                                    cx.update(|cx| toast(cx, out.unwrap_or_else(|| "yt-dlp not found".into())));
                                })
                                .detach();
                            })
                            .into_any_element()
                    } else {
                        pill("get-ytdlp", Some("download"), tf!("Get yt-dlp ({0})", crate::downloads::YTDLP_SIZE), cx)
                            .on_click(|_, _, cx| crate::downloads::fetch_ytdlp(cx))
                            .into_any_element()
                    },
                    cx,
                ))
                .child(row(
                    "yt-dlp path",
                    &match &self.ytdlp_version {
                        Some(v) => tf!("Detected yt-dlp {0}", v),
                        None => "yt-dlp not found — install it for downloads in all qualities and the fallback extractor".into(),
                    },
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(text_field(&self.input("ytdlp"), 280., cx))
                        .child(icon_button("ytdlp-browse", "folder-open", cx).on_click(cx.listener(|this, _, window, cx| {
                            let input = this.input("ytdlp");
                            let win_handle = window.window_handle();
                            let rx = cx.prompt_for_paths(PathPromptOptions {
                                files: true,
                                directories: false,
                                multiple: false,
                                prompt: Some(t("yt-dlp path").into()),
                            });
                            cx.spawn(async move |this, cx| {
                                if let Ok(Ok(Some(paths))) = rx.await
                                    && let Some(p) = paths.into_iter().next()
                                {
                                    let path_str = p.to_string_lossy().into_owned();
                                    store::update_settings(|s| s.ytdlp_path = path_str.clone());
                                    crate::api::streams::reset_ytdlp_cache();
                                    let _ = win_handle.update(cx, |_, window, cx| {
                                        input.update(cx, |i, cx| i.set_value(path_str, window, cx));
                                    });
                                    let _ = this.update(cx, |this, cx| this.check_tools(cx));
                                }
                            })
                            .detach();
                        }))),
                    cx,
                ))
                .child(row(
                    "FFmpeg",
                    match self.ffmpeg_found {
                        Some(true) => "Installed. Joins the video and audio of downloads above 360p",
                        Some(false) => "Needed to join video and audio above 360p. TinyTube can fetch it for you",
                        None => "",
                    },
                    if let Some(f) = crate::downloads::ffmpeg_fetch() {
                        fetch_progress("ffmpeg-prog", f, cx)
                    } else if self.ffmpeg_found == Some(false) {
                        pill("get-ffmpeg", Some("download"), tf!("Get FFmpeg ({0})", crate::downloads::FFMPEG_SIZE), cx)
                            .on_click(|_, _, cx| crate::downloads::fetch_ffmpeg(cx))
                            .into_any_element()
                    } else {
                        div().into_any_element()
                    },
                    cx,
                ))
                .child(row(
                    "FFmpeg path",
                    match self.ffmpeg_found {
                        Some(true) => "Detected FFmpeg (used for downloads above 360p and music recognition)",
                        Some(false) => "FFmpeg not found — needed for downloads above 360p and music recognition",
                        None => "",
                    },
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(text_field(&self.input("ffmpeg"), 280., cx))
                        .child(icon_button("ffmpeg-browse", "folder-open", cx).on_click(cx.listener(|this, _, window, cx| {
                            let input = this.input("ffmpeg");
                            let win_handle = window.window_handle();
                            let rx = cx.prompt_for_paths(PathPromptOptions {
                                files: true,
                                directories: false,
                                multiple: false,
                                prompt: Some(t("FFmpeg path").into()),
                            });
                            cx.spawn(async move |this, cx| {
                                if let Ok(Ok(Some(paths))) = rx.await
                                    && let Some(p) = paths.into_iter().next()
                                {
                                    let path_str = p.to_string_lossy().into_owned();
                                    store::update_settings(|s| s.ffmpeg_path = path_str.clone());
                                    let _ = win_handle.update(cx, |_, window, cx| {
                                        input.update(cx, |i, cx| i.set_value(path_str, window, cx));
                                    });
                                    let _ = this.update(cx, |this, cx| this.check_tools(cx));
                                }
                            })
                            .detach();
                        }))),
                    cx,
                ))
            },
            cx,
        );

        div().flex().flex_col().gap_5().children(dl_group).children(offline_group).children(tools_group)
    }

    fn privacy_network(&self, cx: &mut Context<Self>) -> Div {
        let p = pal(cx);
        let s = store::settings_snapshot();
        let searching = QUERY.with(|q| !q.borrow().is_empty());
        let (n_subs, n_hist, n_pl) = self.data_counts;
        let mpv = crate::player::mpv::available();

        let privacy_group = group(
            "Privacy",
            |c, cx| {
                c.child(row(
                    "Save watch history",
                    "Kept on this computer, and in your YouTube history when connected in General",
                    switch("he2", s.history_enabled, |s, v| s.history_enabled = v, cx),
                    cx,
                ))
                .child(row("Save search history", "", switch("se", s.search_history_enabled, |s, v| s.search_history_enabled = v, cx), cx))
                .child(row(
                    "Clear search history",
                    "",
                    pill("csh", Some("trash-2"), "Clear", cx).on_click(|_, _, cx| {
                        store::search_history_clear();
                        toast(cx, t("Search history cleared"));
                    }),
                    cx,
                ))
                .child(row(
                    "Clear watch history",
                    "",
                    pill("cwh", Some("trash-2"), "Clear", cx).on_click(|_, _, cx| {
                        store::history_clear();
                        cx.default_global::<crate::ui::cards::Watched>().0.clear();
                        toast(cx, t("Watch history cleared"));
                    }),
                    cx,
                ))
            },
            cx,
        );

        let data_group = group(
            "Import / export",
            |c, cx| {
                c.when(!searching, |d| {
                    d.child(
                        div()
                            .py_2()
                            .text_xs()
                            .text_color(p.text2)
                            .border_b_1()
                            .border_color(p.border)
                            .child(tf!("{0} subscriptions, {1} history entries, {2} playlists, stored in {3}", n_subs, n_hist, n_pl, store::data_dir().display())),
                    )
                })
                .child(row(
                    "Import",
                    "Takeout, NewPipe, FreeTube, OPML or TinyTube backup",
                    pill("imp", Some("upload"), "Choose file…", cx).on_click(|_, _, cx| {
                        let rx = cx.prompt_for_paths(PathPromptOptions {
                            files: true,
                            directories: false,
                            multiple: true,
                            prompt: Some("Import".into()),
                        });
                        cx.spawn(async move |cx| {
                            if let Ok(Ok(Some(paths))) = rx.await {
                                for path in paths {
                                    let res = blocking(move || crate::import::import_file(&path)).await;
                                    cx.update(|cx| {
                                        match res {
                                            Ok(r) => toast(cx, r.to_string()),
                                            Err(e) => toast(cx, tf!("Import failed: {0}", e)),
                                        }
                                        cx.set_global(crate::ui::cards::Watched(store::progress_map()));
                                        apply_theme(None, cx);
                                    });
                                }
                            }
                        })
                        .detach();
                    }),
                    cx,
                ))
                .child(row("Export full backup", "", export_button("exp-all", "tinytube-backup.json", ExportKind::Backup, cx), cx))
                .child(row("Export subscriptions (NewPipe JSON)", "", export_button("exp-np", "subscriptions.json", ExportKind::Subs, cx), cx))
                .child(row("Export subscriptions (YouTube CSV)", "", export_button("exp-csv", "subscriptions.csv", ExportKind::Subs, cx), cx))
                .child(row("Export subscriptions (OPML)", "For RSS readers", export_button("exp-opml", "subscriptions.opml", ExportKind::Subs, cx), cx))
            },
            cx,
        );

        let network_group = group(
            "Backend & network",
            |c, cx| {
                c.child(row(
                    "Playback client",
                    "Which YouTube app TinyTube presents itself as to get video streams. Try another one if videos stop playing or fail to load.",
                    self.choice(
                        "sb2",
                        &[
                            ("auto".to_string(), "Auto (recommended)"),
                            ("tv".to_string(), "TV (plays with your sign-in)"),
                            ("visionos".to_string(), "visionOS"),
                            ("android_vr".to_string(), "Android VR"),
                            ("ytdlp".to_string(), "yt-dlp"),
                        ],
                        if s.stream_backend == "innertube" { "visionos".to_string() } else { s.stream_backend.clone() },
                        |s, v| {
                            s.stream_backend = v;
                        },
                        cx,
                    ),
                    cx,
                ))
                .when(cfg!(target_os = "linux"), |d| {
                    d.child(row(
                        "Display server",
                        "On Wayland desktops, X11 runs through XWayland. Choose X11 if the window doesn't appear. Takes effect after restart",
                        self.choice(
                            "display",
                            &[("auto".to_string(), "Auto"), ("wayland".to_string(), "Wayland"), ("x11".to_string(), "X11")],
                            s.display_server.clone(),
                            |s, v| s.display_server = v,
                            cx,
                        ),
                        cx,
                    ))
                })
                .child(row("Use IPv4 only", "Force IPv4 for new requests. Turn this off if YouTube flags your IPv4 connection.", switch("ipv4", s.ipv4_only, |s, v| s.ipv4_only = v, cx), cx))
                .child(row("Proxy", "Restart required", text_field(&self.input("proxy"), 320., cx), cx))
                .child(row(
                    "YouTube challenge solver",
                    &tf!("Version {0} · auto-updates only if solving fails", crate::api::jsc::solver_version()),
                    pill("ejs-u", Some("refresh-cw"), "Update", cx).on_click(|_, _, cx| {
                        toast(cx, t("Updating YouTube challenge solver…"));
                        cx.spawn(async move |cx| {
                            let res = blocking(crate::api::jsc::update_solver).await;
                            cx.update(|cx| {
                                match res {
                                    Ok(tag) => toast(cx, tf!("YouTube challenge solver updated to {0}", tag)),
                                    Err(e) => toast(cx, tf!("Could not update solver: {0}", crate::ui::friendly_error(&e.to_string()))),
                                }
                                cx.refresh_windows();
                            });
                        })
                        .detach();
                    }),
                    cx,
                ))
            },
            cx,
        );

        let about_group = group(
            "About",
            |c, cx| {
                c.child(row("TinyTube", &tf!("Version {0}", crate::APP_VERSION), div(), cx))
                    .child(row("Video engine", if mpv { "libmpv" } else if cfg!(windows) { "libmpv-2.dll not found" } else { "libmpv not found (install the libmpv package)" }, div(), cx))
                    .child(row("yt-dlp", self.ytdlp_version.as_deref().unwrap_or("not installed"), div(), cx))
            },
            cx,
        );

        div()
            .flex()
            .flex_col()
            .gap_5()
            .children(privacy_group)
            .children(data_group)
            .children(network_group)
            .children(about_group)
    }
}

#[derive(Clone, Copy)]
enum ExportKind {
    Backup,
    Subs,
}

fn export_button(id: &'static str, name: &'static str, kind: ExportKind, cx: &App) -> Stateful<Div> {
    pill(id, Some("download"), "Export…", cx).on_click(move |_, _, cx| {
        let dir = dirs::document_dir().unwrap_or_else(std::env::temp_dir);
        let rx = cx.prompt_for_new_path(&dir, Some(name));
        cx.spawn(async move |cx| {
            if let Ok(Ok(Some(path))) = rx.await {
                let p2 = path.clone();
                let res = blocking(move || match kind {
                    ExportKind::Backup => crate::import::export_backup(&p2),
                    ExportKind::Subs => crate::import::export_subscriptions(&p2),
                })
                .await;
                cx.update(|cx| match res {
                    Ok(_) => toast(cx, tf!("Exported to {0}", path.display())),
                    Err(e) => toast(cx, tf!("Export failed: {0}", e)),
                });
            }
        })
        .detach();
    })
}

impl Render for SettingsPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        localize_placeholder(&self.search, "Search settings", window, cx);
        localize_placeholder(&self.keyword, "Add a keyword and press Enter", window, cx);
        for (_, source, input) in &self.inputs {
            localize_placeholder(input, source, window, cx);
        }
        let tools_gen = crate::downloads::tools_generation();
        if tools_gen != self.tools_gen {
            // a tool finished downloading: show it as installed without a reload
            self.tools_gen = tools_gen;
            self.check_tools(cx);
        }
        if self.recording.is_some() && !self.focus.is_focused(window) {
            self.recording = None;
        }
        if self.open_dd.is_some() && (self.scroll.offset().y - self.dd_opened_scroll_y).abs() > px(2.) {
            self.open_dd = None;
            self.dd_other_langs = false;
        }
        self.rem_size.set(window.rem_size());
        self.dd_clip.set(cx.global::<crate::ui::slot::PageClip>().for_window(window).get());
        *self.dd_overlay.borrow_mut() = None;
        let p = pal(cx);
        let query = settings_search_text(self.search.read(cx).value().trim());
        QUERY.with(|q| *q.borrow_mut() = query.clone());
        let mut nav = div()
            .id("settings-nav")
            .flex()
            .flex_col()
            .gap_1()
            .w(rems(15.))
            .h_full()
            .flex_none()
            .pt_6()
            .pb_6()
            .overflow_y_scroll()
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap_2()
                    .mb_3()
                    .px_3()
                    .h_9()
                    .rounded(p.metrics.radius_control)
                    .border_1()
                    .border_color(p.border_subtle)
                    .bg(p.surface_2)
                    .child(icon("search").size_4().flex_none().text_color(p.text_muted))
                    .child(div().flex_1().min_w_0().overflow_hidden().child(Input::new(&self.search).appearance(false).cleanable(true))),
            );
        for (sec, name, ic) in SECTIONS {
            let active = *sec == self.section;
            let sec = *sec;
            nav = nav.child(
                div()
                    .id(SharedString::from(format!("sec-{name}")))
                    .relative()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap_3()
                    .px_3()
                    .h_10()
                    .rounded(p.metrics.radius_control)
                    .cursor_pointer()
                    .text_sm()
                    .text_color(if active { p.text_primary } else { p.text_secondary })
                    .when(active, |d| {
                        d.bg(p.accent_soft)
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(
                                div()
                                    .absolute()
                                    .left_0()
                                    .top_0()
                                    .bottom_0()
                                    .my_auto()
                                    .w(px(3.))
                                    .h(rems(1.125))
                                    .rounded_r_full()
                                    .bg(p.accent),
                            )
                    })
                    .hover(move |s| s.bg(if active { p.accent_soft } else { p.surface_3 }))
                    .child(icon(ic).size_5().flex_none().text_color(if active { p.accent } else { p.text_secondary }))
                    .child(div().flex_1().min_w_0().truncate().child(t(name).to_string()))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.section = sec;
                        this.recording = None;
                        this.open_dd = None;
                        this.dd_other_langs = false;
                        this.scroll.set_offset(Point::default());
                        cx.notify();
                    })),
            );
        }
        if self.section == Section::General || !query.is_empty() {
            self.ensure_voice_packs(cx);
        }
        if self.section == Section::PrivacyNetwork || !query.is_empty() {
            self.ensure_data_counts(cx);
        }
        let render_section = |this: &Self, sec: Section, cx: &mut Context<Self>| match sec {
            Section::General => this.general(cx),
            Section::Player => this.player(cx),
            Section::Captions => this.captions(cx),
            Section::Feeds => this.feeds(cx),
            Section::SponsorBlock => this.sponsorblock(cx),
            Section::Shortcuts => this.shortcuts(cx),
            Section::Downloads => this.downloads(cx),
            Section::PrivacyNetwork => this.privacy_network(cx),
        };
        if !query.is_empty() {
            // search: matching rows from every section
            let mut all = div().flex().flex_col().gap_6();
            let mut any = false;
            for (sec, name, _) in SECTIONS {
                // only the sections with a matching row (an empty card read as a broken page)
                HITS.with(|h| h.set(0));
                let section = render_section(self, *sec, cx);
                if HITS.with(|h| h.get()) > 0 {
                    any = true;
                    all = all.child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_3()
                            .child(div().text_sm().font_weight(FontWeight::SEMIBOLD).text_color(p.text_primary).child(t(name).to_string()))
                            .child(section),
                    );
                }
            }
            if !any {
                all = all.child(div().text_sm().text_color(p.text_secondary).child(t("No settings match your search")));
            }
            QUERY.with(|q| q.borrow_mut().clear());
            let dd_overlay = self.dd_overlay.borrow_mut().take();
            return div()
                .relative()
                .size_full()
                .track_focus(&self.focus)
                .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| {
                    if this.recording.take().is_some() {
                        cx.notify();
                    }
                }))
                .on_key_down(cx.listener(Self::on_shortcut_key))
                .child(
                    div().size_full().flex().justify_center().px_6().child(
                        div()
                            .w_full()
                            .max_w(px(1132.))
                            .h_full()
                            .flex()
                            .gap_8()
                            .child(nav)
                            .child(
                                div().flex_1().min_w_0().h_full().child(
                                    page_scroll("settings-scroll", &self.scroll).child(
                                        div()
                                            .flex()
                                            .flex_col()
                                            .gap_4()
                                            .pt_6()
                                            .pb_24()
                                            .child(section_title(tf!("Results for “{0}”", query), cx).text_2xl())
                                            .child(all),
                                    ),
                                ),
                            ),
                    ),
                )
                .children(dd_overlay);
        }
        let content = crate::ui::motion::section_in(
            SharedString::from(format!("settings-sec-{}", self.section as u8)),
            render_section(self, self.section, cx),
        );
        let title = SECTIONS.iter().find(|s| s.0 == self.section).map(|s| t(s.1)).unwrap_or("");
        let dd_overlay = self.dd_overlay.borrow_mut().take();
        div()
            .relative()
            .size_full()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::on_shortcut_key))
            .child(
                div().size_full().flex().justify_center().px_6().child(
                    div()
                        .w_full()
                        .max_w(px(1132.))
                        .h_full()
                        .flex()
                        .gap_8()
                        .child(nav)
                        .child(
                            div().flex_1().min_w_0().h_full().child(
                                page_scroll("settings-scroll", &self.scroll).child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .gap_4()
                                        .pt_6()
                                        .pb_24()
                                        .child(section_title(title, cx).text_2xl())
                                        .child(content),
                                ),
                            ),
                        ),
                ),
            )
            .children(dd_overlay)
    }
}

/// "Downloading… 42%" with a bar, shown in place of a tool's Get button.
fn fetch_progress(id: &'static str, f: crate::downloads::ToolFetch, cx: &App) -> AnyElement {
    let p = pal(cx);
    let (label, frac) = match f {
        crate::downloads::ToolFetch::Downloading(n) => (tf!("Downloading… {0}%", n), n as f32 / 100.0),
        crate::downloads::ToolFetch::Unpacking => (t("Unpacking…").to_string(), 1.0),
    };
    div()
        .id(id)
        .flex()
        .flex_col()
        .gap_1()
        .w(px(180.))
        .child(div().text_sm().text_color(p.text2).child(label))
        .child(div().h(px(4.)).w_full().rounded_full().bg(p.hover).child(div().h_full().w(relative(frac)).rounded_full().bg(p.accent)))
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::settings_search_text;

    #[test]
    fn settings_search_accepts_dotted_and_dotless_i() {
        assert_eq!(settings_search_text("İzleme"), "izleme");
        assert_eq!(settings_search_text("AYARI"), settings_search_text("ayarı"));
    }
}

/// Turns smooth scrolling on or off. A glide still in flight would keep moving
/// the page after the setting is off, so stop it right here.
fn set_smooth_scrolling(s: &mut Settings, on: bool) {
    s.smooth_scrolling = on;
    if !on {
        crate::ui::widgets::stop_glides();
    }
}

/// Changes the app language. The YouTube and caption languages follow it while
/// they still match the previous app language, so a separate choice is kept (#122).
fn set_app_language(s: &mut Settings, language: AppLanguage) {
    let old = s.app_language.code();
    if s.language.eq_ignore_ascii_case(old) {
        s.language = language.code().to_string();
    }
    if s.captions_lang.eq_ignore_ascii_case(old) {
        s.captions_lang = language.code().to_string();
    }
    s.app_language = language;
}

#[cfg(test)]
mod app_language_tests {
    use super::{AppLanguage, Settings, set_app_language};

    #[test]
    fn youtube_and_caption_languages_follow_unless_chosen_separately() {
        let mut s = Settings::default();
        set_app_language(&mut s, AppLanguage::Russian);
        assert_eq!((s.language.as_str(), s.captions_lang.as_str()), ("ru", "ru"));

        // captions set to something else on purpose stay as they are
        s.captions_lang = "ja".into();
        set_app_language(&mut s, AppLanguage::German);
        assert_eq!((s.language.as_str(), s.captions_lang.as_str()), ("de", "ja"));
        assert_eq!(s.app_language, AppLanguage::German);
    }
}
