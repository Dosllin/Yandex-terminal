use super::App;
use super::ytm_account::AccountState;
use crate::core::queue::{QueueSource, RadioContinuation, ytm_track_id};
use crate::core::types::SourceTab;
use crate::core::ytm::model::*;
use crate::core::ytm::thumbnails::ThumbnailLoader;
use crate::core::ytm::worker::{CatalogRequest, CatalogResponse, PageKey};
use crate::ui::text_input::TextField;

#[derive(Clone, Debug)]
pub struct BrowserPage {
    pub target: BrowseTarget,
    pub page: YtmPage,
    pub section: BrowseTarget,
    pub mood: Option<BrowseTarget>,
    pub shelf: usize,
    pub cards: Vec<usize>,
    pub grid_scroll: usize,
    pub grid_columns: usize,
    pub wave_focused: bool,
    pub mood_scroll: usize,
    pub status: YtmShelfStatus,
}

impl BrowserPage {
    fn new(target: BrowseTarget, section: BrowseTarget, mood: Option<BrowseTarget>) -> Self {
        Self {
            wave_focused: target == BrowseTarget::Home,
            target,
            section,
            mood,
            page: YtmPage::default(),
            shelf: 0,
            cards: Vec::new(),
            grid_scroll: 0,
            grid_columns: 1,
            mood_scroll: 0,
            status: YtmShelfStatus::Idle,
        }
    }

    pub fn card(&self) -> usize {
        self.cards.get(self.shelf).copied().unwrap_or_default()
    }

    pub fn grid_index(&self) -> usize {
        self.page
            .shelves
            .iter()
            .take(self.shelf)
            .map(|shelf| shelf.items.len())
            .sum::<usize>()
            + self.card()
    }

    pub fn grid_card(&self, mut index: usize) -> Option<(usize, usize)> {
        for (shelf, row) in self.page.shelves.iter().enumerate() {
            if index < row.items.len() {
                return Some((shelf, index));
            }
            index -= row.items.len();
        }
        None
    }

    pub fn grid_len(&self) -> usize {
        self.page
            .shelves
            .iter()
            .map(|shelf| shelf.items.len())
            .sum()
    }

    fn result(&mut self, result: Result<YtmPage, YtmShelfStatus>) {
        match result {
            Ok(page) => {
                self.cards.resize(page.shelves.len(), 0);
                self.page = page;
                self.status = YtmShelfStatus::Ready;
            }
            Err(status) => self.status = status,
        }
    }
}

pub struct YtmState {
    pub account: AccountState,
    pub current: BrowserPage,
    history: Vec<BrowserPage>,
    pub search: TextField,
    pub thumbnails: ThumbnailLoader,
    pub expanded: bool,
    pub session_generation: u64,
    pub playback_error: Option<String>,
    pub pagination_status: YtmShelfStatus,
    page_key: u64,
    pending_page: Option<PageKey>,
    pending_shelf: Option<(PageKey, usize)>,
    pending_mix: Option<PageKey>,
    starting_wave: bool,
    mix_tokens: std::collections::HashSet<String>,
    mix_waiting_at_eof: bool,
    home_requested: bool,
    heard: Option<(crate::core::queue::QueueEntryId, f32)>,
}

impl Default for YtmState {
    fn default() -> Self {
        Self {
            account: AccountState::default(),
            current: BrowserPage::new(BrowseTarget::Home, BrowseTarget::Home, None),
            history: Vec::new(),
            search: TextField::default(),
            thumbnails: ThumbnailLoader::default(),
            expanded: false,
            session_generation: 1,
            playback_error: None,
            pagination_status: YtmShelfStatus::Idle,
            page_key: 0,
            pending_page: None,
            pending_shelf: None,
            pending_mix: None,
            starting_wave: false,
            mix_tokens: Default::default(),
            mix_waiting_at_eof: false,
            home_requested: false,
            heard: None,
        }
    }
}

impl YtmState {
    pub fn selected(&self) -> Option<&YtmItem> {
        self.current
            .page
            .shelves
            .get(self.current.shelf)?
            .items
            .get(self.current.card())
    }

    pub fn moods(&self) -> &[MoodChip] {
        if self.current.page.moods.is_empty()
            && (self.current.mood.is_some() || self.current.target == BrowseTarget::Explore)
        {
            if let Some(page) = self
                .history
                .iter()
                .rev()
                .find(|page| !page.page.moods.is_empty())
            {
                return &page.page.moods;
            }
        }
        &self.current.page.moods
    }

    pub fn can_go_back(&self) -> bool {
        !self.history.is_empty()
    }

    pub fn reset_mix(&mut self) {
        self.pending_mix = None;
        self.starting_wave = false;
        self.mix_tokens.clear();
        self.mix_waiting_at_eof = false;
    }
}

impl App {
    pub(super) fn observe_wave(&mut self, dt: f32) {
        use crate::core::ytm::session::Session;
        let Some(entry) = self.queue.current() else {
            return;
        };
        if !entry.personal_wave
            || self.snapshot.track_id != Some(entry.track_id)
            || self.snapshot.state != crate::core::types::TransportState::Playing
        {
            return;
        }
        let Session::SignedIn(account) = &self.ytm.account.session else {
            return;
        };
        let QueueSource::Ytm(track) = &entry.source else {
            return;
        };
        let clock = self.ytm.heard.get_or_insert((entry.id, 0.0));
        if clock.0 != entry.id {
            *clock = (entry.id, 0.0);
        }
        if clock.1 >= 5.0 {
            return;
        }
        clock.1 += dt;
        if clock.1 < 5.0
            || account.uid.is_empty()
            || !account.uid.bytes().all(|c| c.is_ascii_digit())
        {
            return;
        }
        let key = track.id.clone();
        let uid = account.uid.clone();
        std::thread::spawn(move || {
            let path = crate::config::app_data_dir().join(format!("wave-{uid}.json"));
            let Ok(_lock) = crate::config::lock_atomic_write(&path) else {
                return;
            };
            let mut ids: Vec<String> = std::fs::read(&path)
                .ok()
                .and_then(|bytes| serde_json::from_slice(&bytes).ok())
                .unwrap_or_default();
            ids.retain(|id| id != &key);
            ids.insert(0, key);
            ids.truncate(1000);
            if let Ok(bytes) = serde_json::to_vec(&ids) {
                let _ = crate::config::atomic_write(&path, &bytes);
            }
        });
    }

    pub fn showing_ytm(&self) -> bool {
        self.active_tab == SourceTab::Yandex && !self.ytm.expanded
    }

    pub(super) fn start_ytm_browser(&mut self) {
        if !self.ytm.home_requested {
            self.ytm.home_requested = true;
            self.request_ytm_page();
        }
    }

    fn ytm_key(&mut self, target: BrowseTarget, page_key: u64) -> PageKey {
        PageKey {
            request_id: self.alloc_req(),
            session_generation: self.ytm.session_generation,
            target,
            page_key,
        }
    }

    fn request_ytm_page(&mut self) {
        let target = self.ytm.current.target.clone();
        let key = self.ytm_key(target, self.ytm.page_key);
        self.ytm.current.status = YtmShelfStatus::Loading;
        self.ytm.pending_page = Some(key.clone());
        if self
            .catalog_tx
            .try_send(CatalogRequest {
                session: self.ytm.account.session.clone(),
                key,
                continuation: None,
            })
            .is_err()
        {
            self.ytm.pending_page = None;
            self.ytm.current.status =
                YtmShelfStatus::Failed("Каталог занят. Повтори запрос".into());
        }
    }

    fn navigate_ytm(
        &mut self,
        target: BrowseTarget,
        section: BrowseTarget,
        mood: Option<BrowseTarget>,
    ) {
        self.hitboxes.invalidate();
        self.search_focused = false;
        self.ytm.playback_error = None;
        self.ytm.page_key += 1;
        self.ytm.pending_page = None;
        self.ytm.pending_shelf = None;
        self.ytm.pagination_status = YtmShelfStatus::Idle;
        let mood_scroll = self.ytm.current.mood_scroll;
        let old_page = std::mem::replace(
            &mut self.ytm.current,
            BrowserPage::new(target, section, mood),
        );
        self.ytm.current.mood_scroll = mood_scroll;
        if self.ytm.history.len() >= 32 {
            self.ytm.history.remove(0);
        }
        self.ytm.history.push(old_page);
        if self.ytm.current.target.needs_account()
            && matches!(
                self.ytm.account.session,
                crate::core::ytm::session::Session::Guest
            )
        {
            return;
        }
        self.request_ytm_page();
    }

    pub(super) fn reset_ytm_for_account(&mut self, was_signed_in: bool) {
        crate::core::stream::yandex::clear_streams();
        self.fusion.smart_active = false;
        self.fusion.smart_attempt = None;
        self.hub = Default::default();
        self.remote.stop();
        self.fusion.restore_view = None;
        self.ytm.session_generation = self.ytm.session_generation.wrapping_add(1);
        self.ytm.page_key += 1;
        self.ytm.history.clear();
        self.ytm.heard = None;
        self.ytm.search.clear();
        self.ytm.current = BrowserPage::new(BrowseTarget::Home, BrowseTarget::Home, None);
        self.ytm.thumbnails = ThumbnailLoader::default();
        self.ytm.pending_page = None;
        self.ytm.pending_shelf = None;
        self.ytm.reset_mix();
        self.ytm.pagination_status = YtmShelfStatus::Idle;
        self.ytm.playback_error = None;
        self.ytm.home_requested = false;
        self.queue.continuation = None;
        if was_signed_in {
            self.discard_ytm_playback();
            self.status_msg = None;
        } else if self
            .queue
            .current()
            .is_some_and(|entry| matches!(entry.source, QueueSource::Ytm(_)))
        {
            self.reset_queue_requests();
        }
        self.hitboxes.invalidate();
        if self.active_tab == SourceTab::Yandex {
            self.start_ytm_browser();
        }
    }

    pub(super) fn refresh_ytm_after_edit(&mut self, action: &Mutation) {
        let target = &self.ytm.current.target;
        let reload = match action {
            Mutation::Create(_) => *target == BrowseTarget::Library,
            Mutation::Add { playlist, .. } | Mutation::Remove { playlist, .. } => {
                target == playlist
            }
            Mutation::PlaylistLike { .. } => *target == BrowseTarget::Library,
            Mutation::PlayingRating { .. } | Mutation::Dislike { .. } | Mutation::Rate { .. } => {
                matches!(target, BrowseTarget::Likes | BrowseTarget::LibrarySearch(_))
                    || matches!(target, BrowseTarget::Browse { params: Some(p), .. } if p.starts_with("liked:"))
            }
        };
        // Refresh previously visited private collections when next opened.
        for page in &mut self.ytm.history {
            if matches!(
                page.target,
                BrowseTarget::Library
                    | BrowseTarget::Likes
                    | BrowseTarget::LibrarySearch(_)
                    | BrowseTarget::Browse {
                        params: Some(_),
                        ..
                    }
                    | BrowseTarget::Playlist(_)
                    | BrowseTarget::DataPlaylist(_)
            ) {
                page.status = YtmShelfStatus::Loading;
                page.page = YtmPage::default();
                page.cards.clear();
            }
        }
        if reload {
            self.ytm.pending_shelf = None;
            self.ytm.current.shelf = 0;
            self.ytm.current.cards.clear();
            self.request_ytm_page();
        }
    }

    pub(super) fn toggle_artist_sort(&mut self) {
        let current = &self.ytm.current;
        if matches!(&current.target, BrowseTarget::Browse { params: Some(p), .. } if p.starts_with("popular:"))
        {
            self.ytm_back();
            return;
        }
        let target = current.page.shelves.iter().flat_map(|s| &s.items).find_map(|item| {
            if let YtmItem::Collection { target, .. } = item
                && matches!(target, BrowseTarget::Browse { params: Some(p), .. } if p.starts_with("popular:")) {
                Some(target.clone())
            } else {
                None
            }
        });
        if let Some(target) = target {
            let section = current.section.clone();
            self.switch_tab(SourceTab::Yandex);
            self.navigate_ytm(target, section, None);
        } else {
            self.set_status("S · сортировка доступна на странице артиста");
        }
    }

    pub fn open_artist(&mut self, playing: bool) {
        let selected = if playing || self.ytm.current.wave_focused {
            None
        } else {
            match self.action_item() {
                Some(YtmItem::Track { video_id, .. }) => Some(video_id),
                _ => None,
            }
        };
        let key = selected.or_else(|| match &self.queue.current()?.source {
            QueueSource::Ytm(item) => Some(item.id.clone()),
            _ => None,
        });
        let Some(id) = key else {
            self.set_status("Выбери трек Яндекс Музыки");
            return;
        };
        self.switch_tab(SourceTab::Yandex);
        self.navigate_ytm(
            BrowseTarget::ArtistForTrack(id),
            self.ytm.current.section.clone(),
            None,
        );
    }

    pub(crate) fn restore_catalog(
        &mut self,
        target: BrowseTarget,
        section: BrowseTarget,
        idx: usize,
        scroll: usize,
    ) {
        if target.needs_account() && !self.ytm.account.session.signed_in() {
            return;
        }
        self.fusion.restore_view = Some((target.clone(), idx, scroll));
        if target != BrowseTarget::Home {
            self.navigate_ytm(target, section, None)
        } else if self.ytm.pending_page.is_none() {
            self.restore_selection()
        }
    }
    fn restore_selection(&mut self) {
        if let Some((t, i, top)) = self.fusion.restore_view.take()
            && self.ytm.current.target == t
            && let Some((s, c)) = self
                .ytm
                .current
                .grid_card(i.min(self.ytm.current.grid_len().saturating_sub(1)))
        {
            self.ytm_focus_card(s, c);
            self.ytm.current.grid_scroll = top;
        }
    }
    pub fn ytm_section(&mut self, section: BrowseTarget) {
        self.switch_tab(SourceTab::Yandex);
        self.ytm.search.clear();
        if self.ytm.current.target == section {
            if matches!(self.ytm.current.status, YtmShelfStatus::Loading) {
                return;
            }
            if matches!(section, BrowseTarget::Likes | BrowseTarget::Library)
                && self.ytm.account.session.signed_in()
            {
                self.ytm.page_key += 1;
                self.ytm.pending_shelf = None;
                self.ytm.pagination_status = YtmShelfStatus::Idle;
                self.ytm.current = BrowserPage::new(section.clone(), section, None);
                self.request_ytm_page();
                return;
            }
            if matches!(self.ytm.current.status, YtmShelfStatus::Ready) {
                return;
            }
        }
        self.navigate_ytm(section.clone(), section, None);
    }

    pub fn ytm_mood(&mut self, index: usize) {
        if let Some(chip) = self.ytm.moods().get(index) {
            let target = chip.target.clone();
            if self.ytm.current.mood.as_ref() == Some(&target) {
                self.ytm_back();
            } else {
                self.navigate_ytm(
                    target.clone(),
                    self.ytm.current.section.clone(),
                    Some(target),
                );
            }
        }
    }

    pub fn ytm_back(&mut self) {
        if let Some(page) = self.ytm.history.pop() {
            self.search_focused = false;
            self.hitboxes.invalidate();
            self.ytm.page_key += 1;
            self.ytm.pending_page = None;
            self.ytm.pending_shelf = None;
            self.ytm.playback_error = None;
            self.ytm.pagination_status = YtmShelfStatus::Idle;
            match &page.target {
                BrowseTarget::Search(query) | BrowseTarget::LibrarySearch(query) => {
                    self.ytm.search.set(query)
                }
                _ => self.ytm.search.clear(),
            }
            self.ytm.current = page;
            if self.ytm.current.status == YtmShelfStatus::Loading {
                self.request_ytm_page();
            }
        }
    }

    pub(super) fn submit_ytm_search(&mut self) {
        match BrowseTarget::from_input(self.ytm.search.as_str()) {
            Ok(BrowseTarget::Search(query)) if self.in_music_library() => self.navigate_ytm(
                BrowseTarget::LibrarySearch(query),
                BrowseTarget::Library,
                None,
            ),
            Ok(target) => self.navigate_ytm(target, self.ytm.current.section.clone(), None),
            Err(message) => self.ytm.playback_error = Some(message.into()),
        }
    }

    pub fn in_music_library(&self) -> bool {
        matches!(
            self.ytm.current.section,
            BrowseTarget::Library | BrowseTarget::Likes
        )
    }

    pub fn ytm_move_grid(&mut self, horizontal: isize, vertical: isize) {
        let page = &self.ytm.current;
        let count = page.grid_len();
        if count == 0 {
            return;
        }
        let index = page.grid_index();
        if page.wave_focused {
            if horizontal > 0 || vertical > 0 {
                let (shelf, card) = page.grid_card(index.min(count - 1)).unwrap();
                self.ytm_focus_card(shelf, card);
            }
        } else if vertical < 0 && index < page.grid_columns && page.target == BrowseTarget::Home {
            self.hitboxes.invalidate();
            self.ytm.current.wave_focused = true;
        } else {
            let delta = horizontal + vertical * page.grid_columns as isize;
            let next = index.saturating_add_signed(delta);
            let request_more = next >= count && delta > 0;
            let (shelf, card) = page.grid_card(next.min(count - 1)).unwrap();
            self.ytm_focus_card(shelf, card);
            if request_more {
                self.ytm_load_more(shelf);
            }
        }
    }

    pub fn ytm_move_card(&mut self, shelf: usize, delta: isize) {
        if let Some(items) = self.ytm.current.page.shelves.get(shelf) {
            let card = self.ytm.current.cards[shelf].saturating_add_signed(delta);
            let more = delta > 0 && card >= items.items.len();
            self.ytm_focus_card(shelf, card.min(items.items.len().saturating_sub(1)));
            if more {
                self.ytm_load_more(shelf);
            }
        }
    }

    pub fn ytm_focus_card(&mut self, shelf: usize, card: usize) {
        self.search_focused = false;
        self.hitboxes.invalidate();
        if let Some(selected) = self.ytm.current.cards.get_mut(shelf) {
            *selected = card;
            self.ytm.current.shelf = shelf;
            self.ytm.current.wave_focused = false;
        }
    }

    pub fn ytm_activate(&mut self) {
        if self.ytm.current.wave_focused {
            self.ytm_play_wave();
            return;
        }
        match self.ytm.selected().cloned() {
            Some(YtmItem::Collection {
                target: BrowseTarget::Wave,
                ..
            }) => self.ytm_play_wave(),
            Some(YtmItem::Collection {
                target: BrowseTarget::WaveReset,
                ..
            }) => {
                self.config.wave_options.clear();
                self.persist_config();
                self.set_status("Волна без фильтров · F7 слушать");
            }
            Some(YtmItem::Collection {
                target: BrowseTarget::WaveOption { group, seed },
                title,
                ..
            }) => {
                if self.config.wave_options.get(&group) == Some(&seed) {
                    self.config.wave_options.remove(&group);
                    self.set_status(format!("{group} · фильтр снят"));
                } else {
                    self.config.wave_options.insert(group.clone(), seed);
                    self.set_status(format!("{group} · {title} · F7 слушать"));
                }
                self.persist_config();
            }
            Some(YtmItem::Collection { target, .. }) => self.navigate_ytm(
                target,
                self.ytm.current.section.clone(),
                self.ytm.current.mood.clone(),
            ),
            Some(YtmItem::Track { .. }) => {
                self.ytm.playback_error = None;
                let current = &self.ytm.current;
                let shelf = &current.page.shelves[current.shelf];
                let start = shelf.items[..current.card()]
                    .iter()
                    .filter(|item| matches!(item, YtmItem::Track { .. }))
                    .count();
                let entries = queue_tracks(&shelf.items);
                let continuation = matches!(
                    current.target,
                    BrowseTarget::Watch { .. }
                        | BrowseTarget::Likes
                        | BrowseTarget::Search(_)
                        | BrowseTarget::LibrarySearch(_)
                        | BrowseTarget::ArtistForTrack(_)
                        | BrowseTarget::Browse { .. }
                )
                .then(|| {
                    shelf.continuation.clone().map(|token| RadioContinuation {
                        target: current.target.clone(),
                        token,
                    })
                })
                .flatten();
                let mix = matches!(current.target, BrowseTarget::Watch { .. });
                self.start_queue(entries, start, false, continuation, mix);
            }
            None => {}
        }
    }

    pub fn ytm_start_mix(&mut self) {
        let selected = if self.showing_ytm() && self.view_mode == crate::app::PlayerView::Split {
            match self.ytm.selected() {
                Some(YtmItem::Track { item, .. }) => Some(item.clone()),
                _ => None,
            }
        } else {
            None
        };
        let current = || match &self.queue.current()?.source {
            QueueSource::Ytm(item) => Some(item.clone()),
            _ => None,
        };
        let Some(item) = selected.or_else(current) else {
            self.set_status("Выбери трек для волны");
            return;
        };
        self.launch_wave(wave_target(item.id, None));
    }

    pub fn ytm_play_wave(&mut self) {
        self.ytm.current.wave_focused = self.ytm.current.target == BrowseTarget::Home;
        let options: Vec<_> = self.config.wave_options.values().cloned().collect();
        self.launch_wave(if options.is_empty() {
            BrowseTarget::Wave
        } else {
            BrowseTarget::CustomWave(options)
        });
    }

    pub(crate) fn from_history(
        &mut self,
        r: crate::fusion::Record,
        code: crossterm::event::KeyCode,
    ) {
        use crossterm::event::KeyCode as K;
        if matches!(code, K::F(9) | K::F(10)) {
            if matches!(r.source, QueueSource::Local) && !self.tracks_by_id.contains_key(&r.id) {
                self.set_status("Файл больше не найден");
                return;
            }
            return self.enqueue_record(r.id, r.source, code == K::F(9));
        }
        let QueueSource::Ytm(t) = r.source else {
            self.set_status("Действие доступно для треков Яндекса");
            return;
        };
        match code {
            K::Char('a') => {
                self.switch_tab(SourceTab::Yandex);
                self.navigate_ytm(BrowseTarget::ArtistForTrack(t.id), BrowseTarget::Home, None)
            }
            K::Char('m') => {
                self.switch_tab(SourceTab::Yandex);
                self.launch_wave(wave_target(t.id, None))
            }
            K::Char('l') => self.start_ytm_edit(Mutation::Rate {
                video_id: t.id,
                liked: true,
            }),
            _ => {}
        }
    }
    fn launch_wave(&mut self, target: BrowseTarget) {
        self.search_focused = false;
        self.ytm.playback_error = None;
        self.hitboxes.invalidate();
        if self.ytm.account.session.signed_in() {
            if self.ytm.starting_wave {
                return;
            }
            self.ytm.reset_mix();
            self.fusion.smart_active = false;
            self.queue.continuation = None;
            let key = self.ytm_key(target, self.queue.revision);
            if self
                .catalog_tx
                .try_send(CatalogRequest {
                    session: self.ytm.account.session.clone(),
                    key: key.clone(),
                    continuation: None,
                })
                .is_ok()
            {
                self.ytm.starting_wave = true;
                self.ytm.pending_mix = Some(key);
                self.set_status("Загружаю персональную «Мою волну»…");
            } else {
                self.set_status("Каталог занят. Повтори запуск «Моей волны»");
            }
            return;
        }
        self.set_status("Для «Моей волны» войди через F6");
    }

    fn ytm_load_more(&mut self, shelf: usize) {
        if self.ytm.pending_shelf.is_some() {
            return;
        }
        let Some(token) = self.ytm.current.page.shelves[shelf].continuation.clone() else {
            return;
        };
        let key = self.ytm_key(self.ytm.current.target.clone(), self.ytm.page_key);
        if self
            .catalog_tx
            .try_send(CatalogRequest {
                session: self.ytm.account.session.clone(),
                key: key.clone(),
                continuation: Some(token),
            })
            .is_ok()
        {
            self.ytm.pending_shelf = Some((key, shelf));
            self.ytm.pagination_status = YtmShelfStatus::Loading;
        }
    }

    fn start_smart_tail(&mut self) {
        let mode = self.fusion.settings.smart;
        if mode == 0
            || self.config.repeat != crate::core::types::RepeatMode::Off
            || self.ytm.starting_wave
            || !self.ytm.account.session.signed_in()
            || !matches!(
                self.snapshot.state,
                crate::core::types::TransportState::Playing
            )
            || self.queue.remaining() > 1
            || self.queue.len() == 0
        {
            return;
        }
        let Some(last) = self.queue.entry(self.queue.len() - 1) else {
            return;
        };
        if self.fusion.smart_attempt == Some(last.id)
            || matches!(last.source, QueueSource::Radio(_))
        {
            return;
        }
        let last_id = last.id;
        let target = match mode {
            3 => BrowseTarget::Wave,
            2 => {
                let seeds: Vec<_> = (0..self.queue.len())
                    .rev()
                    .filter_map(|i| match &self.queue.entry(i)?.source {
                        QueueSource::Ytm(t) => Some(format!("track:{}", t.id)),
                        _ => None,
                    })
                    .take(3)
                    .collect();
                if seeds.is_empty() {
                    return;
                }
                BrowseTarget::CustomWave(seeds)
            }
            _ => match &last.source {
                QueueSource::Ytm(t) => wave_target(t.id.clone(), None),
                _ => return,
            },
        };
        let key = self.ytm_key(target, self.queue.revision);
        if self
            .catalog_tx
            .try_send(CatalogRequest {
                key: key.clone(),
                session: self.ytm.account.session.clone(),
                continuation: None,
            })
            .is_ok()
        {
            self.fusion.smart_active = true;
            self.fusion.smart_attempt = Some(last_id);
            self.ytm.pending_mix = Some(key);
        }
    }
    pub(super) fn prefetch_mix(&mut self) {
        if matches!(self.fusion.sleep, Some(crate::fusion::Sleep::Queue)) {
            return;
        }
        if self.queue.remaining() > 2 || self.ytm.pending_mix.is_some() {
            return;
        }
        let Some(continuation) = self.queue.continuation.take() else {
            self.start_smart_tail();
            return;
        };
        if !self.ytm.mix_tokens.insert(continuation.token.0.clone()) {
            self.set_status("Яндекс Музыка повторила страницу «Моей волны»");
            return;
        }
        let key = self.ytm_key(continuation.target, self.queue.revision);
        let request = CatalogRequest {
            session: self.ytm.account.session.clone(),
            key: key.clone(),
            continuation: Some(continuation.token),
        };
        match self.catalog_tx.try_send(request) {
            Ok(()) => self.ytm.pending_mix = Some(key),
            Err(crossbeam_channel::TrySendError::Full(request)) => {
                if let Some(token) = request.continuation {
                    self.ytm.mix_tokens.remove(&token.0);
                    self.queue.continuation = Some(RadioContinuation {
                        target: key.target,
                        token,
                    });
                }
            }
            Err(crossbeam_channel::TrySendError::Disconnected(_)) => {
                self.set_status("Не удалось загрузить продолжение «Моей волны»")
            }
        }
    }

    pub(super) fn wait_for_mix(&mut self) {
        if self.ytm.pending_mix.is_some() || self.queue.continuation.is_some() {
            self.ytm.mix_waiting_at_eof = true;
        }
    }

    pub(super) fn handle_catalog(&mut self, response: CatalogResponse) {
        if response.key.session_generation != self.ytm.session_generation {
            return;
        }
        if self.ytm.pending_page.as_ref() == Some(&response.key) {
            self.ytm.pending_page = None;
            self.ytm.current.result(response.result);
            self.restore_selection();
            self.hitboxes.invalidate();
        } else if self
            .ytm
            .pending_shelf
            .as_ref()
            .is_some_and(|(key, _)| key == &response.key)
        {
            let (_, shelf) = self.ytm.pending_shelf.take().unwrap();
            let shelf = &mut self.ytm.current.page.shelves[shelf];
            match response.result {
                Ok(page) => {
                    let old_token = shelf.continuation.take();
                    shelf.continuation = page
                        .shelves
                        .iter()
                        .find_map(|shelf| shelf.continuation.clone())
                        .filter(|token| Some(token) != old_token.as_ref());
                    shelf
                        .items
                        .extend(page.shelves.into_iter().flat_map(|shelf| shelf.items));
                    self.ytm.pagination_status = YtmShelfStatus::Ready;
                }
                Err(status) => {
                    shelf.continuation = None;
                    self.ytm.pagination_status = status;
                }
            }
            self.hitboxes.invalidate();
        } else if self.ytm.pending_mix.as_ref() == Some(&response.key) {
            self.ytm.pending_mix = None;
            let waiting = std::mem::take(&mut self.ytm.mix_waiting_at_eof);
            let starting = std::mem::take(&mut self.ytm.starting_wave);
            if !starting && matches!(self.fusion.sleep, Some(crate::fusion::Sleep::Queue)) {
                return;
            }
            let smart = !starting && self.fusion.smart_active;
            if smart && self.fusion.settings.smart == 0 {
                self.fusion.smart_active = false;
                return;
            }
            match response.result {
                Ok(page) => {
                    let tracks: Vec<_> = page
                        .shelves
                        .iter()
                        .flat_map(|shelf| queue_tracks(&shelf.items))
                        .collect();
                    let mut seen = std::collections::HashSet::new();
                    let tracks: Vec<_> = tracks
                        .into_iter()
                        .filter(|(id, source)| {
                            if smart && (self.fusion.history.iter().take(50).any(|h|h.id==*id)
                                || matches!(source, QueueSource::Ytm(t) if self.ytm.account.rating_mark(&t.id,false)=="−")) {return false}
                            (starting || !self.queue.contains_track(*id)) && seen.insert(*id)
                        })
                        .collect();
                    let personal = matches!(
                        response.key.target,
                        BrowseTarget::Wave | BrowseTarget::CustomWave(_)
                    );
                    let count = tracks.len();
                    let continuation = page
                        .shelves
                        .into_iter()
                        .find_map(|shelf| shelf.continuation)
                        .filter(|token| !self.ytm.mix_tokens.contains(&token.0))
                        .map(|token| RadioContinuation {
                            target: response.key.target,
                            token,
                        });
                    if starting {
                        if tracks.is_empty() {
                            self.set_status("Персональная «Моя волна» не вернула треки");
                        } else {
                            self.start_queue(tracks, 0, true, continuation, true);
                            if personal {
                                self.queue.mark_wave_tail(count);
                            }
                        }
                        return;
                    }
                    self.queue.append(tracks);
                    if smart {
                        self.queue.mark_auto(count);
                        self.queue.is_mix = true;
                    }
                    if personal {
                        self.queue.mark_wave_tail(count);
                    }
                    self.queue.continuation = continuation;
                    if self.queue.remaining() == 0 && self.queue.continuation.is_none() {
                        self.set_status("Новых треков в продолжении «Моей волны» нет");
                    }
                    if waiting {
                        self.handle_track_ended();
                    } else {
                        self.prime_next_track();
                    }
                }
                Err(status) => self.set_status(
                    status
                        .message()
                        .unwrap_or("Продолжение «Моей волны» недоступно"),
                ),
            }
        }
    }
}

fn wave_target(video_id: String, radio: Option<BrowseTarget>) -> BrowseTarget {
    radio.unwrap_or_else(|| BrowseTarget::Watch {
        playlist_id: None,
        video_id,
        params: None,
    })
}

fn queue_tracks(items: &[YtmItem]) -> Vec<(u64, QueueSource)> {
    items
        .iter()
        .filter_map(|item| match item {
            YtmItem::Track { video_id, item, .. } => {
                Some((ytm_track_id(video_id), QueueSource::Ytm(item.clone())))
            }
            YtmItem::Collection { .. } => None,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::AppConfig;
    use crossbeam_channel::bounded;

    fn page(title: &str) -> YtmPage {
        YtmPage {
            title: title.into(),
            ..YtmPage::default()
        }
    }

    #[test]
    fn refreshing_private_sections_does_not_duplicate_history_or_reuse_empty_page() {
        let (mut app, _, _) = App::for_test(AppConfig::default());
        let (tx, rx) = bounded(8);
        app.catalog_tx = tx;
        app.ytm.account.session = crate::core::ytm::session::Session::fixture_account("Test");
        app.switch_tab(SourceTab::Yandex);
        let home = rx.try_recv().unwrap();
        app.handle_catalog(CatalogResponse {
            key: home.key,
            result: Ok(page("home")),
        });
        for section in [BrowseTarget::Likes, BrowseTarget::Library] {
            app.ytm_section(section.clone());
            let request = rx.try_recv().unwrap();
            let n = app.ytm.history.len();
            app.handle_catalog(CatalogResponse {
                key: request.key.clone(),
                result: Ok(page("empty")),
            });
            app.ytm_section(section.clone());
            let refresh = rx.try_recv().unwrap();
            assert_ne!(refresh.key, request.key);
            app.ytm_section(section.clone());
            assert!(rx.try_recv().is_err());
            let mut updated = page("new");
            updated.shelves.push(YtmShelf {
                title: "music".into(),
                items: vec![track(
                    "45",
                    "Трек".into(),
                    "Артист".into(),
                    None,
                    None,
                    None,
                )],
                continuation: None,
            });
            app.handle_catalog(CatalogResponse {
                key: refresh.key,
                result: Ok(updated),
            });
            assert_eq!(app.ytm.current.grid_len(), 1);
            assert_eq!(app.ytm.history.len(), n);
        }
    }

    #[test]
    fn enter_shows_top_result_and_album_in_the_search_grid() {
        use crossterm::event::{Event, KeyCode, KeyEvent, KeyModifiers};
        use ratatui::{Terminal, backend::TestBackend};

        let (mut app, _, _) = App::for_test(AppConfig::default());
        let (requests, catalog) = bounded(8);
        app.catalog_tx = requests;
        app.switch_tab(SourceTab::Yandex);
        catalog.try_recv().unwrap();
        app.search_focused = true;
        app.ytm.search.set("night dr");
        crate::ui::input::handle_event(
            &mut app,
            Event::Key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE)),
        );
        let request = catalog.try_recv().unwrap();
        assert_eq!(request.key.target, BrowseTarget::Search("night dr".into()));
        assert!(!app.search_focused);

        app.handle_catalog(CatalogResponse {
            key: request.key,
            result: Ok(YtmPage {
                shelves: vec![
                    YtmShelf {
                        title: "Лучший результат".into(),
                        items: vec![track(
                            "SampleID001",
                            "Night Drive".into(),
                            "Artist".into(),
                            None,
                            None,
                            None,
                        )],
                        continuation: None,
                    },
                    YtmShelf {
                        title: "Albums".into(),
                        items: vec![YtmItem::Collection {
                            title: "Night Album".into(),
                            subtitle: "Artist".into(),
                            thumbnail: None,
                            target: BrowseTarget::Browse {
                                id: "MPREnight".into(),
                                params: None,
                            },
                            editable: false,
                        }],
                        continuation: None,
                    },
                ],
                ..YtmPage::default()
            }),
        });
        assert_eq!(app.ytm.selected().unwrap().title(), "Night Drive");
        assert_eq!(app.ytm.current.grid_len(), 2);

        let mut terminal = Terminal::new(TestBackend::new(120, 36)).unwrap();
        terminal
            .draw(|frame| crate::ui::draw(frame, &mut app))
            .unwrap();
        let screen: String = terminal
            .backend()
            .buffer()
            .content()
            .iter()
            .map(|cell| cell.symbol())
            .collect();
        assert!(screen.contains("Night Drive"));
        assert!(screen.contains("Night Album"));
    }

    #[test]
    fn obsolete_catalog_response_cannot_replace_the_active_search_or_history() {
        let (mut app, audio, _) = App::for_test(AppConfig::default());
        let (requests, catalog) = bounded(8);
        app.catalog_tx = requests;
        app.switch_tab(SourceTab::Yandex);
        let home = catalog.try_recv().unwrap();
        app.handle_catalog(CatalogResponse {
            key: home.key,
            result: Ok(page("Home")),
        });
        app.ytm.search.set("Old");
        app.submit_search();
        let old = catalog.try_recv().unwrap().key;
        app.ytm.search.set("New");
        app.submit_search();
        let new = catalog.try_recv().unwrap().key;
        let mut wrong_generation = new.clone();
        wrong_generation.session_generation += 1;
        app.handle_catalog(CatalogResponse {
            key: wrong_generation,
            result: Ok(page("Wrong session")),
        });
        let mut wrong_page = new.clone();
        wrong_page.page_key += 1;
        app.handle_catalog(CatalogResponse {
            key: wrong_page,
            result: Ok(page("Wrong page")),
        });
        let mut wrong_target = new.clone();
        wrong_target.target = BrowseTarget::Explore;
        app.handle_catalog(CatalogResponse {
            key: wrong_target,
            result: Ok(page("Wrong target")),
        });
        assert_eq!(app.ytm.current.status, YtmShelfStatus::Loading);
        app.handle_catalog(CatalogResponse {
            key: new,
            result: Ok(page("New")),
        });
        app.handle_catalog(CatalogResponse {
            key: old,
            result: Ok(page("Late")),
        });
        assert_eq!(app.ytm.current.page.title, "New");
        assert_eq!(app.active_tab, SourceTab::Yandex);
        assert!(audio.try_recv().is_err());

        app.ytm_back();
        let restored = catalog.try_recv().unwrap().key;
        assert_eq!(restored.target, BrowseTarget::Search("Old".into()));
        app.ytm_back();
        app.handle_catalog(CatalogResponse {
            key: restored,
            result: Ok(page("Even later")),
        });
        assert_eq!(app.ytm.current.page.title, "Home");
    }

    #[test]
    fn guest_nav_search_and_collection_actions_are_independent_of_helper() {
        let (mut app, audio, _) = App::for_test(AppConfig::default());
        let (requests, catalog) = bounded(8);
        app.catalog_tx = requests;
        app.switch_tab(SourceTab::Yandex);
        let initial = catalog.try_recv().unwrap();
        let target = BrowseTarget::Browse {
            id: "MPREanon".into(),
            params: None,
        };
        app.handle_catalog(CatalogResponse {
            key: initial.key,
            result: Ok(YtmPage {
                shelves: vec![YtmShelf {
                    title: "Albums".into(),
                    continuation: None,
                    items: vec![YtmItem::Collection {
                        title: "Album".into(),
                        subtitle: String::new(),
                        thumbnail: None,
                        target: target.clone(),
                        editable: false,
                    }],
                }],
                ..YtmPage::default()
            }),
        });
        app.ytm_focus_card(0, 0);
        app.ytm_activate();
        let collection = catalog.try_recv().unwrap();
        assert_eq!(collection.key.target, target);
        app.handle_catalog(CatalogResponse {
            key: collection.key,
            result: Ok(YtmPage {
                shelves: vec![YtmShelf {
                    title: "Tracks".into(),
                    continuation: Some(Continuation("anon".into())),
                    items: vec![track(
                        "SampleID001",
                        "Title".into(),
                        "Artist".into(),
                        None,
                        None,
                        None,
                    )],
                }],
                ..YtmPage::default()
            }),
        });
        app.ytm_move_card(0, 1);
        let more = catalog.try_recv().unwrap();
        assert_eq!(more.continuation, Some(Continuation("anon".into())));
        app.ytm_move_card(0, 1);
        assert!(catalog.try_recv().is_err());
        app.ytm_back();
        app.handle_catalog(CatalogResponse {
            key: more.key,
            result: Ok(page("Late continuation")),
        });
        assert_eq!(app.ytm.selected().unwrap().title(), "Album");

        app.ytm_section(BrowseTarget::Likes);
        assert!(app.ytm.current.target.needs_account());
        assert!(catalog.try_recv().is_err());
        app.ytm.search.set("https://outside.invalid/audio");
        app.submit_search();
        assert!(app.ytm.playback_error.is_some());
        assert!(catalog.try_recv().is_err());
        app.ytm
            .search
            .set("https://music.yandex.ru/album/10/track/123");
        app.submit_search();
        assert_eq!(
            catalog.try_recv().unwrap().key.target,
            BrowseTarget::Video("123".into())
        );
        assert!(audio.try_recv().is_err());
    }

    #[test]
    fn artist_shortcut_opens_selected_song_and_sort_returns_to_original_page() {
        let (mut app, _, _) = App::for_test(AppConfig::default());
        let (sender, catalog) = bounded(12);
        app.catalog_tx = sender;
        app.switch_tab(SourceTab::Yandex);
        let with_item = |item: YtmItem| CatalogResponse {
            key: catalog.try_recv().unwrap().key,
            result: Ok(YtmPage {
                shelves: vec![YtmShelf {
                    title: String::new(),
                    items: vec![item],
                    continuation: None,
                }],
                ..YtmPage::default()
            }),
        };
        app.handle_catalog(with_item(track(
            "42",
            "Song".into(),
            "Artist".into(),
            None,
            None,
            None,
        )));
        app.ytm_focus_card(0, 0);
        app.open_artist(false);
        let artist = BrowseTarget::ArtistForTrack("42".into());
        assert_eq!(app.ytm.current.target, artist);
        let top = BrowseTarget::Browse {
            id: "77".into(),
            params: Some("popular:Artist".into()),
        };
        app.handle_catalog(with_item(YtmItem::Collection {
            title: "Топ".into(),
            subtitle: String::new(),
            thumbnail: None,
            target: top.clone(),
            editable: false,
        }));
        app.cycle_sort(false);
        assert_eq!(app.ytm.current.target, top);
        app.cycle_sort(false);
        assert_eq!(app.ytm.current.target, artist);
    }

    #[test]
    fn library_search_stays_private_and_home_search_is_global() {
        let (mut app, _, _) = App::for_test(AppConfig::default());
        let (sender, catalog) = bounded(12);
        app.catalog_tx = sender;
        app.ytm.account.session = crate::core::ytm::session::Session::fixture_account("Test");
        app.switch_tab(SourceTab::Yandex);
        catalog.try_recv().unwrap();
        app.ytm_section(BrowseTarget::Library);
        assert_eq!(
            catalog.try_recv().unwrap().key.target,
            BrowseTarget::Library
        );
        app.ytm.search.set("Кино");
        app.submit_search();
        assert_eq!(
            catalog.try_recv().unwrap().key.target,
            BrowseTarget::LibrarySearch("Кино".into())
        );
        app.ytm_section(BrowseTarget::Home);
        catalog.try_recv().unwrap();
        app.ytm.search.set("Кино");
        app.submit_search();
        assert_eq!(
            catalog.try_recv().unwrap().key.target,
            BrowseTarget::Search("Кино".into())
        );
    }

    #[test]
    fn wave_choice_toggles_and_is_used_on_start() {
        let (mut app, _, _) = App::for_test(AppConfig::default());
        let (sender, catalog) = bounded(12);
        app.catalog_tx = sender;
        app.ytm.account.session = crate::core::ytm::session::Session::fixture_account("Test");
        app.switch_tab(SourceTab::Yandex);
        catalog.try_recv().unwrap();
        app.ytm_section(BrowseTarget::WaveSettings);
        let seed = "settingDiversity:discover".to_owned();
        let option = YtmItem::Collection {
            title: "Открытия".into(),
            subtitle: "Характер".into(),
            thumbnail: None,
            editable: false,
            target: BrowseTarget::WaveOption {
                group: "Характер".into(),
                seed: seed.clone(),
            },
        };
        app.handle_catalog(CatalogResponse {
            key: catalog.try_recv().unwrap().key,
            result: Ok(YtmPage {
                shelves: vec![YtmShelf {
                    title: String::new(),
                    items: vec![option],
                    continuation: None,
                }],
                ..YtmPage::default()
            }),
        });
        app.ytm_activate();
        assert_eq!(app.config.wave_options.get("Характер"), Some(&seed));
        app.ytm_activate();
        assert!(app.config.wave_options.is_empty());
        app.ytm_activate();
        app.ytm_play_wave();
        assert_eq!(
            catalog.try_recv().unwrap().key.target,
            BrowseTarget::CustomWave(vec![seed])
        );
    }

    #[test]
    fn queued_song_is_not_a_wave_recommendation() {
        let (mut app, _, _) = App::for_test(AppConfig::default());
        let song = track("5", "Song".into(), "Artist".into(), None, None, None);
        let items = queue_tracks(&[song]);
        app.queue.replace(items.clone(), 0, false);
        app.queue.mark_wave_tail(1);
        app.queue.enqueue(items[0].0, items[0].1.clone(), true);
        assert!(app.queue.current().unwrap().personal_wave);
        assert!(!app.queue.entry(1).unwrap().personal_wave);
        app.queue.append(items);
        app.queue.mark_wave_tail(1);
        assert!(app.queue.entry(2).unwrap().personal_wave);
    }

    #[test]
    fn guest_wave_requires_login() {
        let (mut app, _, _) = App::for_test(AppConfig::default());
        app.ytm_play_wave();
        assert!(app.queue.current().is_none());
        assert!(app.status_msg.is_some());
    }

    #[test]
    fn mix_continuation_deduplicates_only_added_tracks_and_is_scoped_to_its_queue() {
        let (mut app, _, _) = App::for_test(AppConfig::default());
        let (requests, catalog) = bounded(8);
        app.catalog_tx = requests;
        let (resolver, _resolve) = bounded(8);
        app.resolve_tx = resolver;
        let seed = track(
            "SampleID001",
            "Title".into(),
            "Artist".into(),
            None,
            None,
            None,
        );
        let extra = track(
            "SampleID002",
            "Extra".into(),
            "Artist".into(),
            None,
            None,
            None,
        );
        let target = BrowseTarget::Watch {
            video_id: "SampleID001".into(),
            playlist_id: None,
            params: None,
        };
        let continuation = || {
            Some(RadioContinuation {
                target: target.clone(),
                token: Continuation("next".into()),
            })
        };
        app.start_queue(
            queue_tracks(&[seed.clone(), seed.clone()]),
            0,
            true,
            continuation(),
            true,
        );
        let first = catalog.try_recv().unwrap();
        app.prefetch_mix();
        assert!(catalog.try_recv().is_err());
        app.handle_catalog(CatalogResponse {
            key: first.key,
            result: Ok(YtmPage {
                shelves: vec![YtmShelf {
                    title: "More".into(),
                    items: vec![seed.clone(), extra.clone(), extra],
                    continuation: None,
                }],
                ..YtmPage::default()
            }),
        });
        assert_eq!(
            app.queue.track_ids(),
            [
                ytm_track_id("SampleID001"),
                ytm_track_id("SampleID001"),
                ytm_track_id("SampleID002")
            ]
        );
        assert_ne!(
            app.queue.entry(0).unwrap().id,
            app.queue.entry(1).unwrap().id
        );

        app.start_queue(
            queue_tracks(std::slice::from_ref(&seed)),
            0,
            true,
            continuation(),
            true,
        );
        let stale = catalog.try_recv().unwrap();
        app.start_queue(queue_tracks(&[seed]), 0, true, None, false);
        app.handle_catalog(CatalogResponse {
            key: stale.key,
            result: Err(YtmShelfStatus::Failed("Stale warning".into())),
        });
        assert_eq!(app.queue.track_ids(), [ytm_track_id("SampleID001")]);
        assert_ne!(
            app.status_msg.as_ref().map(|(text, _)| text.as_str()),
            Some("Stale warning")
        );
    }
}
