use crate::api::history::{Account, Entry};
use crate::i18n::{t as translate, tf};
use crate::store;
use crate::ui::app::{Route, confirm, navigate, prompt_text};
use crate::ui::cards::*;
use crate::ui::history::{AccountHistory, Snapshot, refresh_current};
use crate::ui::widgets::*;
use crate::ui::*;
use gpui_kit::component::input::{Input, InputState};
use std::collections::HashSet;

#[derive(Clone, Copy, PartialEq)]
enum HistTab {
    Account,
    Device,
    Searches,
}

pub struct HistoryPage {
    filter: Entity<InputState>,
    scroll: ListState,
    search_scroll: UniformListScrollHandle,
    list_key: (u8, usize),
    limit: usize,
    tab: HistTab,
    account: Option<Account>,
    snapshot: Option<Snapshot>,
    yt: Option<Load<Vec<Entry>>>,
    yt_cont: Option<String>,
    yt_loading_more: bool,
    yt_loaded_more: bool,
    yt_head: HashSet<String>,
    yt_revision: u64,
    device_cache: Vec<store::HistoryEntry>,
    device_key: Option<(u64, String, usize)>,
    device_requested: Option<(u64, String, usize)>,
    search_cache: Vec<String>,
    search_gen: Option<u64>,
    search_requested: Option<u64>,
}

impl HistoryPage {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let filter = cx.new(|cx| InputState::new(window, cx).placeholder(translate("Search history")));
        cx.observe(&filter, |_, _, cx| cx.notify()).detach();
        let account = Account::current();
        let tab = if account.is_some() { HistTab::Account } else { HistTab::Device };
        let mut s = Self {
            filter,
            scroll: ListState::new(0, ListAlignment::Top, px(200.)),
            search_scroll: UniformListScrollHandle::new(),
            list_key: (tab as u8, 0),
            limit: 100,
            tab,
            account,
            snapshot: None,
            yt: None,
            yt_cont: None,
            yt_loading_more: false,
            yt_loaded_more: false,
            yt_head: HashSet::new(),
            yt_revision: 0,
            device_cache: Vec::new(),
            device_key: None,
            device_requested: None,
            search_cache: Vec::new(),
            search_gen: None,
            search_requested: None,
        };
        if !crate::incognito::active() {
            refresh_current(cx, true);
            s.ensure_device_history("", cx);
            s.ensure_search_history(cx);
        }
        s.update_snapshot(cx);
        cx.observe_global::<AccountHistory>(|this, cx| this.update_snapshot(cx)).detach();
        s
    }

    fn ensure_device_history(&mut self, q: &str, cx: &mut Context<Self>) {
        let key = (store::generation(), q.to_string(), self.limit);
        if self.device_key.as_ref() == Some(&key) || self.device_requested.as_ref() == Some(&key) {
            return;
        }
        self.device_requested = Some(key.clone());
        let q_owned = key.1.clone();
        let limit = key.2;
        cx.spawn(async move |this, cx| {
            let entries = cx
                .background_executor()
                .spawn(async move { store::history_list(&q_owned, limit) })
                .await;
            let _ = this.update(cx, |t, cx| {
                if t.device_requested.as_ref() == Some(&key) {
                    t.device_requested = None;
                }
                if t.device_key.as_ref().is_none_or(|k| k.0 <= key.0) {
                    t.device_cache = entries;
                    t.device_key = Some(key);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn ensure_search_history(&mut self, cx: &mut Context<Self>) {
        let generation = store::generation();
        if self.search_gen == Some(generation) || self.search_requested == Some(generation) {
            return;
        }
        self.search_requested = Some(generation);
        cx.spawn(async move |this, cx| {
            let items = cx
                .background_executor()
                .spawn(async move { store::search_history("", 500) })
                .await;
            let _ = this.update(cx, |t, cx| {
                if t.search_requested == Some(generation) {
                    t.search_requested = None;
                }
                if t.search_gen.is_none_or(|g| g <= generation) {
                    t.search_cache = items;
                    t.search_gen = Some(generation);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn update_snapshot(&mut self, cx: &mut Context<Self>) {
        let account = Account::current();
        let key = account.as_ref().map(Account::key);
        if self.account.as_ref().map(Account::key) != key {
            self.account = account;
            self.snapshot = None;
            self.yt_cont = None;
            self.yt_loading_more = false;
            self.yt_loaded_more = false;
            self.yt_head.clear();
            self.yt_revision += 1;
            self.yt = None;
            if key.is_none() && self.tab == HistTab::Account {
                self.tab = HistTab::Device;
            }
        }
        if let Some(snapshot) = cx.try_global::<AccountHistory>()
            .filter(|state| state.account_key == key)
            .and_then(|state| state.snapshot.clone())
        {
            if self.snapshot.as_ref().is_some_and(|old| std::sync::Arc::ptr_eq(old, &snapshot)) {
                return;
            }
            match snapshot.as_ref() {
                Ok(page) => {
                    let mut entries = page.entries.clone();
                    let head = entries.iter().map(|entry| entry.video.id.clone()).collect::<HashSet<_>>();
                    // A refresh of the newest page should not discard older
                    // pages or interrupt an in-flight continuation.
                    if self.yt_loaded_more || self.yt_loading_more {
                        if let Some(Load::Ready(existing)) = &mut self.yt {
                            entries.extend(existing.drain(..).filter(|entry| {
                                !self.yt_head.contains(&entry.video.id) && !head.contains(&entry.video.id)
                            }));
                        }
                    } else {
                        self.yt_revision += 1;
                        self.yt_cont = page.continuation.clone();
                    }
                    self.yt_head = head;
                    self.yt = Some(Load::Ready(entries));
                }
                Err(error) if !matches!(self.yt, Some(Load::Ready(_))) => self.yt = Some(Load::Error(error.clone())),
                Err(_) => {}
            }
            self.snapshot = Some(snapshot);
        } else if self.yt.is_none() && key.is_some() {
            self.yt = Some(Load::Loading);
        }
        cx.notify();
    }

    fn load_more_yt(&mut self, cx: &mut Context<Self>) {
        let Some(account) = self.account.clone() else {
            self.yt_loading_more = false;
            return;
        };
        let Some(tok) = self.yt_cont.take() else {
            self.yt_loading_more = false;
            return;
        };
        let revision = self.yt_revision;
        cx.spawn(async move |this, cx| {
            let res = blocking(move || account.page(Some(&tok))).await;
            let _ = this.update(cx, |t, cx| {
                if t.yt_revision != revision {
                    return;
                }
                t.yt_loading_more = false;
                if let Ok(page) = res {
                    t.yt_cont = page.continuation;
                    t.yt_loaded_more = true;
                    if let Some(Load::Ready(list)) = &mut t.yt {
                        let seen: HashSet<String> = list.iter().map(|entry| entry.video.id.clone()).collect();
                        list.extend(page.entries.into_iter().filter(|entry| !seen.contains(&entry.video.id)));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn sync_list_count(&mut self, tab_id: u8, count: usize) {
        let key = (tab_id, count);
        if self.list_key.0 != tab_id {
            self.scroll.reset(count);
        } else if self.list_key.1 != count {
            let old = self.list_key.1;
            let shared = old.min(count);
            self.scroll.splice(shared..old, count - shared);
        }
        self.list_key = key;
    }

    fn account_list(&mut self, q: &str, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let has_more = self.yt_cont.is_some();
        let shown: Vec<Entry> = match &self.yt {
            None => return empty_state("history", "Sign in to see your YouTube watch history", "", cx).into_any_element(),
            Some(Load::Loading) => return loading_row(cx).into_any_element(),
            Some(Load::Error(e)) => {
                let e = e.clone();
                return empty_state("cloud-off", "Could not load your YouTube history", &e, cx).into_any_element();
            }
            Some(Load::Ready(videos)) => {
                let ql = q.to_lowercase();
                videos
                    .iter()
                    .filter(|entry| {
                        let v = &entry.video;
                        ql.is_empty() || v.title.to_lowercase().contains(&ql) || v.channel_name.to_lowercase().contains(&ql)
                    })
                    .cloned()
                    .collect()
            }
        };
        if shown.is_empty() {
            return empty_state("history", if q.is_empty() { "Your YouTube watch history is empty" } else { "No matches" }, "", cx).into_any_element();
        }
        let count = shown.len() + usize::from(has_more);
        self.sync_list_count(0, count);
        let entries = Arc::new(shown);
        let entity = cx.entity().downgrade();
        let body = list(self.scroll.clone(), move |ix, _, cx| {
            if ix >= entries.len() {
                return div().pb_24().child(loading_row(cx)).into_any_element();
            }
            let entry = &entries[ix];
            let v = &entry.video;
            let id = v.id.clone();
            let entity = entity.clone();
            let is_last = !has_more && ix + 1 == entries.len();
            div()
                .pb_4()
                .when(is_last, |d| d.pb_24())
                .flex()
                .items_start()
                .gap_2()
                .child(div().flex_1().min_w_0().child(video_row(v, px(246.), cx)))
                .when(entry.removal_token.is_some(), |d| {
                    d.child(icon_button(SharedString::from(format!("yhx-{}", v.id)), "x", cx).on_click(move |_, _, cx| {
                        cx.stop_propagation();
                        let _ = entity.update(cx, |this, cx| this.remove_account_entry(id.clone(), cx));
                    }))
                })
                .into_any_element()
        })
        .absolute()
        .inset_0();
        scroll_viewport("hist-scroll", &self.scroll, body, window, cx).into_any_element()
    }

    /// Removes an entry in the same account that supplied its feedback token.
    fn remove_account_entry(&mut self, id: String, cx: &mut Context<Self>) {
        let Some(account) = self.account.clone() else { return };
        let Some(Load::Ready(list)) = &mut self.yt else { return };
        let Some(pos) = list.iter().position(|entry| entry.video.id == id) else { return };
        let Some(token) = list[pos].removal_token.clone() else { return };
        let removed = list.remove(pos);
        let key = account.key();
        let revision = self.yt_revision;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let id2 = id.clone();
            let res = blocking(move || account.remove(&id2, &token)).await;
            if res.is_ok() {
                cx.update(|cx| {
                    cx.default_global::<Watched>().0.remove(&id);
                    crate::ui::app::refresh_all_pages(cx);
                });
            }
            let _ = this.update(cx, |t, cx| match res {
                Ok(()) => {
                    if t.account.as_ref().map(Account::key) == Some(key)
                        && let Some(Load::Ready(list)) = &mut t.yt {
                            list.retain(|entry| entry.video.id != id);
                        }
                    toast(cx, translate("Removed from watch history"));
                    cx.notify();
                }
                Err(e) => {
                    if t.yt_revision == revision
                        && let Some(Load::Ready(list)) = &mut t.yt {
                            list.insert(pos.min(list.len()), removed);
                        }
                    toast(cx, tf!("Couldn't remove it from YouTube: {0}", crate::ui::friendly_error(&e.to_string())));
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn search_list(&mut self, q: &str, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        self.ensure_search_history(cx);
        if self.search_gen.is_none() {
            return loading_row(cx).into_any_element();
        }
        let ql = q.to_lowercase();
        let items: Vec<String> = self.search_cache.iter().filter(|s| ql.is_empty() || s.to_lowercase().contains(&ql)).cloned().collect();
        if items.is_empty() {
            return empty_state("search", if q.is_empty() { "No searches yet" } else { "No matches" }, translate("Searches made in this app show here"), cx).into_any_element();
        }
        let items = Arc::new(items);
        let count = items.len();
        let entity = cx.entity().downgrade();
        let base_handle = self.search_scroll.0.borrow().base_handle.clone();
        let body = uniform_list("hist-searches", count, move |range, _, cx| {
            let p = pal(cx);
            range
                .map(|i| {
                    let item = items[i].clone();
                    let (a, b) = (item.clone(), item.clone());
                    let entity = entity.clone();
                    div()
                        .pb_1()
                        .child(
                            div()
                                .id(SharedString::from(format!("sh-{i}")))
                                .flex()
                                .items_center()
                                .gap_3()
                                .px_3()
                                .py_2()
                                .rounded_lg()
                                .cursor_pointer()
                                .hover(|d| d.bg(p.hover))
                                .on_click(move |_, window, cx| navigate(Route::Search(a.clone()), window, cx))
                                .child(icon("history").size_4().text_color(p.text2))
                                .child(div().flex_1().min_w_0().truncate().text_color(p.text).child(item))
                                .child(icon_button(SharedString::from(format!("shx-{i}")), "x", cx).on_click(move |_, _, cx| {
                                    cx.stop_propagation();
                                    store::search_history_remove(&b);
                                    let _ = entity.update(cx, |_, cx| cx.notify());
                                })),
                        )
                })
                .collect()
        })
        .track_scroll(&self.search_scroll)
        .size_full()
        .pb_24();
        scroll_viewport("hist-search-scroll", &base_handle, body, window, cx).into_any_element()
    }
}

fn loading_row(cx: &App) -> Div {
    let p = pal(cx);
    div().py_6().flex().justify_center().text_color(p.text2).child(translate("Loading…"))
}

impl Render for HistoryPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if crate::incognito::active() {
            return incognito_state("Watch and search history are paused while Incognito is on.", cx).into_any_element();
        }
        localize_placeholder(&self.filter, "Search history", window, cx);
        let p = pal(cx);
        let s = store::settings_snapshot();
        let q = self.filter.read(cx).value().to_string();
        if near_bottom(&self.scroll, 800.0) {
            match self.tab {
                HistTab::Device => self.limit += 100,
                HistTab::Account if !self.yt_loading_more && self.yt_cont.is_some() => {
                    self.yt_loading_more = true;
                    cx.defer_in_entity(|t, cx| t.load_more_yt(cx));
                }
                _ => {}
            }
        }
        let width = content_width(cx).min(px(1100.));
        let signed_in = self.account.is_some();
        let mut tabs = div().flex().gap_2();
        let tab_defs: Vec<(HistTab, &str)> = if signed_in {
            vec![(HistTab::Account, "YouTube history"), (HistTab::Device, "On this device"), (HistTab::Searches, "Searches")]
        } else {
            vec![(HistTab::Device, "Watched"), (HistTab::Searches, "Searches")]
        };
        for (t, label) in tab_defs {
            tabs = tabs.child(chip(SharedString::from(format!("ht-{label}")), translate(label), self.tab == t, cx).on_click(cx.listener(move |this, _, _, cx| {
                this.tab = t;
                if t == HistTab::Account {
                    refresh_current(cx, true);
                }
                cx.notify();
            })));
        }
        let list_el: AnyElement = if self.tab == HistTab::Account {
            self.account_list(&q, window, cx)
        } else if self.tab == HistTab::Searches {
            self.search_list(&q, window, cx)
        } else {
            self.ensure_device_history(&q, cx);
            if self.device_key.is_none() {
                loading_row(cx).into_any_element()
            } else if self.device_cache.is_empty() {
                empty_state("history", if q.is_empty() { "Your watch history is empty" } else { "No matches" }, "", cx).into_any_element()
            } else {
                enum DeviceRow {
                    Day(String),
                    Entry(store::HistoryEntry),
                }
                let mut rows = Vec::with_capacity(self.device_cache.len() + 8);
                let mut cur_day = String::new();
                for h in &self.device_cache {
                    let day = chrono::DateTime::from_timestamp(h.watched_at, 0)
                        .map(|d| d.with_timezone(&chrono::Local).format("%A, %B %-d, %Y").to_string())
                        .unwrap_or_default();
                    if day != cur_day {
                        rows.push(DeviceRow::Day(day.clone()));
                        cur_day = day;
                    }
                    rows.push(DeviceRow::Entry(h.clone()));
                }
                self.sync_list_count(1, rows.len());
                let rows = Arc::new(rows);
                let body = list(self.scroll.clone(), move |ix, _, cx| {
                    let p = pal(cx);
                    let is_last = ix + 1 == rows.len();
                    match &rows[ix] {
                        DeviceRow::Day(day) => div()
                            .pt_4()
                            .pb_4()
                            .text_lg()
                            .font_weight(FontWeight::BOLD)
                            .text_color(p.text)
                            .child(day.clone())
                            .into_any_element(),
                        DeviceRow::Entry(h) => {
                            let id = h.video.id.clone();
                            div()
                                .pb_4()
                                .when(is_last, |d| d.pb_24())
                                .flex()
                                .items_start()
                                .gap_2()
                                .child(div().flex_1().min_w_0().child(video_row(&h.video, px(246.), cx)))
                                .child(icon_button(SharedString::from(format!("hx-{}", h.video.id)), "x", cx).on_click(move |_, _, cx| {
                                    cx.stop_propagation();
                                    store::history_remove(&id);
                                    cx.default_global::<Watched>().0.remove(&id);
                                    crate::ui::app::refresh_all_pages(cx);
                                }))
                                .into_any_element()
                        }
                    }
                })
                .absolute()
                .inset_0();
                scroll_viewport("hist-scroll", &self.scroll, body, window, cx).into_any_element()
            }
        };
        let side = div()
            .flex()
            .flex_col()
            .gap_4()
            .w(px(320.))
            .flex_none()
            .child(div().flex().items_center().gap_2().border_b_1().border_color(p.border).pb_1().child(icon("search").size_4().text_color(p.text2)).child(Input::new(&self.filter).appearance(false).cleanable(true)))
            .child(
                pill("h-clear", Some("trash-2"), "Clear all watch history", cx).on_click(|_, window, cx| {
                    confirm("Clear watch history?", "All watch history on this device and resume positions will be deleted.", "Clear", window, cx, |_, cx| {
                        store::history_clear();
                        cx.default_global::<Watched>().0.clear();
                        crate::ui::app::refresh_all_pages(cx);
                    });
                }),
            )
            .child(
                pill("h-pause", Some(if s.history_enabled { "pause" } else { "play" }), if s.history_enabled { "Pause watch history" } else { "Turn on watch history" }, cx).on_click(cx.listener(|_, _, _, cx| {
                    store::update_settings(|s| s.history_enabled ^= true);
                    cx.notify();
                })),
            )
            .child(
                pill("h-search", Some("search-x"), "Clear search history", cx).on_click(cx.listener(|_, _, _, cx| {
                    store::search_history_clear();
                    toast(cx, translate("Search history cleared"));
                    cx.notify();
                })),
            );
        div()
            .size_full()
            .flex()
            .justify_center()
            .px_6()
            .pt_6()
            .child(
                div()
                    .w(width)
                    .h_full()
                    .flex()
                    .flex_col()
                    .gap_4()
                    .child(section_title(translate("History"), cx).text_3xl())
                    .child(tabs)
                    .child(
                        div()
                            .flex()
                            .flex_1()
                            .min_h_0()
                            .gap_8()
                            .child(div().relative().flex_1().min_w_0().h_full().child(list_el))
                            .child(side),
                    ),
            )
            .into_any_element()
    }
}

pub struct LibraryPage {
    scroll: ScrollHandle,
    /// the signed-in account's YouTube playlists
    yt: Option<Load<Vec<crate::api::types::PlaylistItem>>>,
    playlists: Vec<store::LocalPlaylist>,
    saved_playlists: Vec<crate::api::types::PlaylistItem>,
    history: Vec<crate::api::types::VideoItem>,
    data_gen: Option<u64>,
    data_requested: Option<u64>,
}

impl LibraryPage {
    pub fn new(_window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut s = Self {
            scroll: ScrollHandle::new(),
            yt: None,
            playlists: Vec::new(),
            saved_playlists: Vec::new(),
            history: Vec::new(),
            data_gen: None,
            data_requested: None,
        };
        if !crate::incognito::active() {
            s.ensure_local_data(cx);
        }
        if crate::api::auth::signed_in() {
            s.yt = Some(Load::Loading);
            cx.spawn(async move |this, cx| {
                let res = blocking(crate::api::auth::my_playlists).await;
                let _ = this.update(cx, |t, cx| {
                    t.yt = Some(match res {
                        Ok(l) => Load::Ready(l),
                        Err(e) => Load::Error(e.to_string()),
                    });
                    cx.notify();
                });
            })
            .detach();
        }
        s
    }

    fn ensure_local_data(&mut self, cx: &mut Context<Self>) {
        let generation = store::generation();
        if self.data_gen == Some(generation) || self.data_requested == Some(generation) {
            return;
        }
        self.data_requested = Some(generation);
        cx.spawn(async move |this, cx| {
            let (playlists, saved_playlists, history) = cx
                .background_executor()
                .spawn(async move {
                    let playlists = store::playlists();
                    let saved_playlists = store::saved_playlists();
                    let history: Vec<_> = store::history_list("", 12).into_iter().map(|h| h.video).collect();
                    (playlists, saved_playlists, history)
                })
                .await;
            let _ = this.update(cx, |t, cx| {
                if t.data_requested == Some(generation) {
                    t.data_requested = None;
                }
                if t.data_gen.is_none_or(|g| g <= generation) {
                    t.playlists = playlists;
                    t.saved_playlists = saved_playlists;
                    t.history = history;
                    t.data_gen = Some(generation);
                    cx.notify();
                }
            });
        })
        .detach();
    }
}

impl Render for LibraryPage {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if crate::incognito::active() {
            return incognito_state("Playlists and history are hidden while Incognito is on.", cx).into_any_element();
        }
        self.ensure_local_data(cx);
        let p = pal(cx);
        let width = content_width(cx);
        let (_, w) = grid_columns(width, 260.0, cx);
        let mut cards: Vec<AnyElement> = self
            .playlists
            .iter()
            .map(|pl| {
                let id = pl.id;
                div()
                    .id(SharedString::from(format!("lp-{id}")))
                    .flex()
                    .flex_col()
                    .gap_2()
                    .w(w)
                    .cursor_pointer()
                    .on_click(move |_, window, cx| navigate(Route::LocalPlaylist(id), window, cx))
                    .child(playlist_thumb(pl.thumbnail.clone(), Some(tf!("{0} videos", pl.count)), w, w * (9. / 16.), cx))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .when(pl.protected, |d| d.child(icon(if pl.name == "Watch later" { "clock" } else { "heart" }).size_4().text_color(p.text2)))
                            .child(div().text_base().font_weight(FontWeight::SEMIBOLD).text_color(p.text).child(if pl.protected { translate(&pl.name).to_string() } else { pl.name.clone() })),
                    )
                    .child(div().text_xs().text_color(p.text2).child(translate("Local, private")))
                    .into_any_element()
            })
            .collect();
        cards.push(
            div()
                .id("lp-new")
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap_2()
                .w(w)
                .h(w * (9. / 16.))
                .rounded_xl()
                .border_2()
                .border_dashed()
                .border_color(p.border)
                .cursor_pointer()
                .hover(move |s| s.bg(p.surface))
                .child(icon("plus").size_8().text_color(p.text2))
                .child(div().text_sm().text_color(p.text2).child(translate("New playlist")))
                .on_click(|_, window, cx| {
                    prompt_text("New playlist", "Playlist name", window, cx, |name, _, cx| {
                        store::playlist_create(&name);
                        cx.refresh_windows();
                    });
                })
                .into_any_element(),
        );
        let saved = &self.saved_playlists;
        let history = &self.history;
        let (_, hw) = grid_columns(width, 220.0, cx);
        let col_gap = grid_gap(cx);
        page_scroll("lib-scroll", &self.scroll).child(
            div()
                .flex()
                .flex_col()
                .gap_10()
                .px_6()
                .pt_6()
                .pb_24()
                .when(!history.is_empty(), |d| {
                    d.child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_4()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .child(section_title(translate("History"), cx))
                                    .child(pill("lib-hist", None, "View all", cx).on_click(|_, window, cx| navigate(Route::History, window, cx))),
                            )
                            .child(div().flex().gap(col_gap).overflow_hidden().children(history.iter().take(6).map(|v| video_card(v, hw, true, cx)))),
                    )
                })
                .when_some(self.yt.as_ref().map(|l| match l {
                    Load::Loading => spinner(cx).into_any_element(),
                    Load::Error(e) => div().text_sm().text_color(p.text2).child(tf!("Could not load your YouTube playlists: {0}", e)).into_any_element(),
                    Load::Ready(l) if l.is_empty() => div().text_sm().text_color(p.text2).child(translate("No playlists on your account yet")).into_any_element(),
                    Load::Ready(l) => grid(l.iter().map(|pl| playlist_card(pl, w, cx)).collect(), width, cx).into_any_element(),
                }), |d, body| {
                    d.child(div().flex().flex_col().gap_4().child(section_title(translate("Your YouTube playlists"), cx)).child(body))
                })
                .child(div().flex().flex_col().gap_4().child(section_title(translate("On this computer"), cx)).child(grid(cards, width, cx)))
                .when(!saved.is_empty(), |d| {
                    d.child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_4()
                            .child(section_title(translate("Saved playlists"), cx))
                            .child(grid(saved.iter().map(|pl| playlist_card(pl, w, cx)).collect(), width, cx)),
                    )
                }),
        )
        .into_any_element()
    }
}
