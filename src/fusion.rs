use crate::{
    app::App,
    config::{app_data_dir, atomic_write},
    core::{
        queue::QueueSource,
        types::*,
        ytm::{model::BrowseTarget, session::Session},
    },
};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    sync::{
        LazyLock, Mutex,
        atomic::{AtomicU8, Ordering},
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
static QUALITY: AtomicU8 = AtomicU8::new(0);
static RATES: LazyLock<Mutex<HashMap<String, u32>>> = LazyLock::new(Default::default);
pub fn remember_rate(id: &str, kbps: u32) {
    let mut m = RATES.lock().unwrap();
    if m.len() >= 256 {
        m.clear()
    }
    m.insert(id.to_owned(), kbps);
}
pub fn stream_quality(retry: bool) -> &'static str {
    match QUALITY.load(Ordering::Relaxed) {
        3 => "low",
        _ if retry => "high",
        1 => "lossless",
        2 => "high",
        _ => "auto",
    }
}
pub fn format(a: &App) -> String {
    let Some(t) = a.current_track() else {
        return String::new();
    };
    let fmt = a.snapshot.source_format.as_ref();
    let mut name = fmt
        .map(|s| s.codec.to_uppercase())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| t.container.to_uppercase());
    if let TrackSource::HttpVod { ext, .. } = &t.source {
        name = ext.to_uppercase()
    }
    if name == "MP3"
        && let Some(id) = a.playing_yandex_id()
        && let Some(k) = RATES.lock().unwrap().get(id).copied().filter(|v| *v > 0)
    {
        return format!("MP3 · {k} kbps");
    }
    if let Some(fmt) = fmt
        && fmt.sample_rate > 0
    {
        format!("{name} · {:.1} кГц", fmt.sample_rate as f32 / 1000.)
    } else {
        name
    }
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub appearance: crate::ui::appearance::Appearance,
    pub game_mode: u8,
    pub notifications: bool,
    pub check_updates: u8,
    pub flat_progress: bool,
    pub quality: u8,
    pub normalize: bool,
    pub no_eco: bool,
    pub unplug: bool,
    pub bindings: std::collections::BTreeMap<char, char>,
    pub theme: u8,
    pub rgb: [u8; 3],
    pub restore: u8,
    pub smart: u8,
    pub motion: u8,
    pub visuals: u8,
    pub skip_intro: bool,
    pub no_history: bool,
    pub exit: bool,
}
#[derive(Clone, Serialize, Deserialize)]
pub struct Record {
    pub id: u64,
    pub source: QueueSource,
    pub title: String,
    pub artist: String,
    pub at: u64,
    pub ms: u64,
    pub total: Option<u64>,
    pub wave: bool,
    #[serde(default)]
    pub suggested: bool,
}
impl Record {
    pub fn source_name(&self) -> &'static str {
        match &self.source {
            QueueSource::Local => "Файлы",
            QueueSource::Radio(_) => "Радио",
            _ if self.suggested => "Авто",
            _ if self.wave => "Волна",
            _ => "Яндекс",
        }
    }
    fn valid(&self) -> bool {
        match &self.source {
            QueueSource::Ytm(t) => {
                crate::core::ytm::model::valid_video_id(&t.id)
                    && self.id == crate::core::queue::ytm_track_id(&t.id)
            }
            QueueSource::Radio(t) => {
                matches!(&t.source,TrackSource::LiveStream{url,..} if url.starts_with("https://")||url.starts_with("http://"))
            }
            QueueSource::Local => true,
        }
    }
}
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    queue: Vec<Record>,
    index: usize,
    ms: u64,
    tab: u8,
    view: u8,
    target: Option<BrowseTarget>,
    section: Option<BrowseTarget>,
    selection: usize,
    scroll: usize,
    history: Vec<Record>,
    mix: bool,
}
#[derive(Clone, Copy)]
pub enum Sleep {
    At(Instant),
    Song,
    Tracks(u16),
    Queue,
}
#[derive(Default)]
pub struct State {
    pub plus: crate::plus::Plus,
    pub settings: Settings,
    pub panel: u8,
    pub cursor: usize,
    pub scroll: usize,
    pub minutes: u32,
    pub rows: ratatui::layout::Rect,
    pub history: Vec<Record>,
    pub query: String,
    pub finding: bool,
    pub confirm: bool,
    pub sleep: Option<Sleep>,
    gain: Option<f32>,
    pub intro: Option<Instant>,
    pub changed: Option<Instant>,
    pub tint: [u8; 3],
    pub previous: [u8; 3],
    pub art: u64,
    pub art_time: Option<Instant>,
    last_id: Option<u64>,
    pub phase: f32,
    pub restore_view: Option<(BrowseTarget, usize, usize)>,
    enabled: bool,
    first: bool,
    scope: String,
    pending: Option<Saved>,
    last_save: Option<Instant>,
    checkpoint: Option<(u64, Option<TrackId>, u64, usize, u8)>,
    pub resume_point: Option<(TrackId, u64)>,
    recorded: Option<(u64, u64)>,
    pub smart_attempt: Option<crate::core::queue::QueueEntryId>,
    pub smart_active: bool,
    underruns: u64,
    slow_until: Option<Instant>,
}
fn clock() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
fn get<T: serde::de::DeserializeOwned + Default>(name: &str) -> T {
    let file = app_data_dir().join(name);
    std::fs::metadata(&file)
        .ok()
        .filter(|m| m.len() < 32_000_000)
        .and_then(|_| serde_json::from_slice(&std::fs::read(file).ok()?).ok())
        .unwrap_or_default()
}
fn scope(a: &App) -> String {
    match &a.ytm.account.session {
        Session::SignedIn(s) if !s.uid.is_empty() && s.uid.bytes().all(|c| c.is_ascii_digit()) => {
            format!("fusion-{}.json", s.uid)
        }
        _ => "fusion-local.json".into(),
    }
}
impl State {
    pub fn init(&mut self, restore: bool) {
        self.enabled = true;
        self.first = restore;
        self.minutes = 45;
        self.settings = get("fusion-options.json");
        self.settings.appearance.validate();
        self.settings.game_mode %= 3;
        self.settings.check_updates %= 3;
        self.plus.sleep_count = 3;
        self.settings.theme %= 3;
        if self.settings.rgb == [0; 3] {
            self.settings.rgb = [255, 215, 58]
        }
        self.settings.quality %= 4;
        self.settings.motion %= 3;
        self.settings.visuals %= 3;
        self.settings.smart %= 4;
        self.settings.restore %= 3;
        QUALITY.store(self.settings.quality, Ordering::Relaxed);
        self.tint = [255, 215, 58];
        self.previous = self.tint;
        if !self.settings.skip_intro && self.settings.motion != 2 {
            self.intro = Some(Instant::now())
        }
    }
    pub fn save(&self) {
        if self.enabled
            && QUALITY.swap(self.settings.quality, Ordering::Relaxed) != self.settings.quality
        {
            crate::core::stream::yandex::clear_streams()
        }
        if self.enabled {
            let _ = atomic_write(
                &app_data_dir().join("fusion-options.json"),
                &serde_json::to_vec(&self.settings).unwrap(),
            );
        }
    }
    pub fn sleep_label(&self) -> String {
        match self.sleep {
            Some(Sleep::At(end)) => {
                let s = end.saturating_duration_since(Instant::now()).as_secs();
                format!("{:02}:{:02}", s / 60, s % 60)
            }
            Some(Sleep::Tracks(n)) => format!("осталось треков · {n}"),
            Some(Sleep::Song) => "до конца трека".into(),
            Some(Sleep::Queue) => "до конца очереди".into(),
            None => "выкл".into(),
        }
    }
    pub fn matches(&self) -> Vec<usize> {
        let q = self.query.to_lowercase();
        self.history
            .iter()
            .enumerate()
            .filter(|(_, r)| {
                q.is_empty()
                    || format!("{} {}", r.artist, r.title)
                        .to_lowercase()
                        .contains(&q)
            })
            .map(|(i, _)| i)
            .collect()
    }
    pub fn age(r: &Record) -> String {
        let mins = clock().saturating_sub(r.at) / 60;
        match mins {
            0 => "сейчас".into(),
            1..60 => format!("{mins} мин"),
            60..1440 => format!("{} ч", mins / 60),
            _ => format!("{} дн", mins / 1440),
        }
    }
}
impl App {
    pub(crate) fn record_at(&self, i: usize) -> Option<Record> {
        let e = self.queue.entry(i)?;
        let (title, artist, total) = match &e.source {
            QueueSource::Ytm(t) => (t.title.clone(), t.artist.clone(), t.duration_ms),
            QueueSource::Radio(t) => (t.title.clone(), t.artist.clone(), None),
            QueueSource::Local => {
                let t = self.tracks_by_id.get(&e.track_id)?;
                (t.title.clone(), t.artist.clone(), t.duration_ms)
            }
        };
        Some(Record {
            id: e.track_id,
            source: e.source.clone(),
            title,
            artist,
            at: clock(),
            ms: 0,
            total,
            wave: e.personal_wave,
            suggested: e.suggested,
        })
    }
    pub(crate) fn save_profile(&mut self, force: bool) {
        if !self.fusion.enabled
            || self.fusion.scope.is_empty()
            || self.fusion.pending.is_some()
            || self.fusion.scope != scope(self)
        {
            return;
        }
        if !force
            && self
                .fusion
                .last_save
                .is_some_and(|t| t.elapsed() < Duration::from_secs(5))
        {
            return;
        }
        self.fusion.last_save = Some(Instant::now());
        let checkpoint = (
            self.queue.revision,
            self.snapshot.track_id,
            self.snapshot.position_ms,
            self.fusion.history.len(),
            self.fusion.settings.restore,
        );
        if !force && self.fusion.checkpoint == Some(checkpoint) {
            return;
        }
        self.fusion.checkpoint = Some(checkpoint);
        let mut snap = Saved {
            history: self.fusion.history.clone(),
            ..Default::default()
        };
        if self.fusion.settings.restore != 2 {
            let cur = self.queue.position().unwrap_or(0);
            for i in 0..self.queue.len() {
                if let Some(r) = self.record_at(i)
                    && r.valid()
                {
                    if i < cur {
                        snap.index += 1
                    }
                    snap.queue.push(r);
                }
            }
            snap.mix = self.queue.is_mix;
            snap.ms = if let Some((id, pos)) = self.fusion.resume_point
                && self.queue.current().is_some_and(|e| e.track_id == id)
            {
                pos
            } else if self.queue.current().map(|e| e.track_id) == self.snapshot.track_id {
                self.snapshot.position_ms
            } else {
                0
            };
            snap.tab = match self.active_tab {
                SourceTab::Yandex => 2,
                SourceTab::Radio => 3,
                _ => 1,
            };
            snap.view = match self.view_mode {
                PlayerView::Split => 0,
                PlayerView::SideLyrics => 1,
                PlayerView::CoverLyrics => 2,
                PlayerView::CoverOnly => 3,
            };
            let p = &self.ytm.current;
            if matches!(
                p.target,
                BrowseTarget::Library
                    | BrowseTarget::Likes
                    | BrowseTarget::Explore
                    | BrowseTarget::World
                    | BrowseTarget::DataPlaylist(_)
                    | BrowseTarget::Playlist(_)
                    | BrowseTarget::Browse { .. }
                    | BrowseTarget::Home
            ) {
                snap.target = Some(p.target.clone());
                snap.section = Some(p.section.clone());
                snap.selection = p.grid_index();
                snap.scroll = p.grid_scroll;
            }
        }
        if let Ok(bytes) = serde_json::to_vec(&snap)
            && atomic_write(&app_data_dir().join(&self.fusion.scope), &bytes).is_err()
        {
            self.set_status("Не удалось сохранить очередь")
        }
    }
    pub fn history_play(&mut self, index: usize) {
        let Some(r) = self.fusion.history.get(index).cloned() else {
            return;
        };
        if matches!(r.source, QueueSource::Local) && !self.tracks_by_id.contains_key(&r.id) {
            self.set_status("Файл больше не найден");
            return;
        }
        self.start_history(r);
    }
    fn resume_profile(&mut self) {
        if self.ytm.account.pending() && self.fusion.scope.is_empty() {
            return;
        }
        let id = scope(self);
        if self.fusion.scope != id {
            let mut data: Saved = get(&id);
            data.history.retain(Record::valid);
            data.history.truncate(500);
            self.fusion.history = std::mem::take(&mut data.history);
            self.fusion.scope = id;
            self.fusion.checkpoint = None;
            self.fusion.resume_point = None;
            self.fusion.recorded = None;
            self.fusion.panel = 0;
            self.fusion.query.clear();
            self.fusion.pending =
                if std::mem::take(&mut self.fusion.first) && self.fusion.settings.restore != 2 {
                    Some(data)
                } else {
                    None
                };
        }
        if self.fusion.pending.is_none() {
            return;
        }
        if self.queue.current().is_some() {
            self.fusion.pending = None;
            return;
        }
        if self.scanning
            && self.fusion.pending.as_ref().is_some_and(|v| {
                v.queue
                    .iter()
                    .any(|r| matches!(r.source, QueueSource::Local))
            })
        {
            return;
        }
        let mut s = self.fusion.pending.take().unwrap();
        let mut index = 0;
        let mut entries = vec![];
        for (i, r) in s.queue.drain(..).enumerate() {
            if !r.valid()
                || matches!(r.source, QueueSource::Local) && !self.tracks_by_id.contains_key(&r.id)
            {
                if i == s.index {
                    s.ms = 0
                }
                continue;
            }
            if i < s.index {
                index += 1
            }
            entries.push(r)
        }
        if !entries.is_empty() {
            index = index.min(entries.len() - 1);
            self.fusion.resume_point = Some((entries[index].id, s.ms));
            self.resume_entries(
                entries,
                index,
                s.ms,
                self.fusion.settings.restore == 1,
                s.mix,
            );
        }
        if s.tab == 1 {
            self.switch_tab(SourceTab::Local)
        }
        if s.tab == 3 {
            self.switch_tab(SourceTab::Radio)
        }
        if s.tab == 2
            && let Some(t) = s.target
        {
            self.restore_catalog(
                t,
                s.section.unwrap_or(BrowseTarget::Home),
                s.selection,
                s.scroll,
            );
        }
        if self.queue.len() > 0 {
            self.view_mode = match s.view {
                1 => PlayerView::SideLyrics,
                2 => PlayerView::CoverLyrics,
                3 => PlayerView::CoverOnly,
                _ => PlayerView::Split,
            };
            self.ytm.expanded =
                self.active_tab == SourceTab::Yandex && self.view_mode != PlayerView::Split;
        }
    }
    pub fn count_finished_track(&mut self) {
        if let Some(Sleep::Tracks(n)) = &mut self.fusion.sleep
            && *n > 1
        {
            *n -= 1
        }
    }
    pub fn ends_here(&self) -> bool {
        matches!(self.fusion.sleep, Some(Sleep::Song | Sleep::Tracks(0..=1)))
            || matches!(self.fusion.sleep, Some(Sleep::Queue)) && self.queue.remaining() == 0
    }
    pub fn arm_sleep(&mut self, mode: Option<Sleep>) {
        self.fusion.sleep = mode;
        if self.fusion.gain.take().is_some() {
            let _ = self
                .audio
                .cmd_tx
                .send(AudioCommand::SetVolume(self.config.volume));
        }
        self.reprime_fusion();
    }
    pub fn finish_sleep(&mut self) {
        self.fusion.sleep = None;
        self.fusion.gain = None;
        let _ = self.audio.cmd_tx.send(AudioCommand::SetPaused(true));
        let _ = self
            .audio
            .cmd_tx
            .send(AudioCommand::SetVolume(self.config.volume));
        self.should_quit |= self.fusion.settings.exit;
        self.set_status("Таймер сна · пауза");
    }
    fn sleep_tick(&mut self) {
        let left = match self.fusion.sleep {
            Some(Sleep::At(t)) => t.saturating_duration_since(Instant::now()).as_secs_f32(),
            Some(_) if self.ends_here() && self.snapshot.state == TransportState::Playing => {
                let Some(ms) = self.snapshot.duration_ms.filter(|ms| *ms > 0) else {
                    return;
                };
                ms.saturating_sub(self.snapshot.position_ms) as f32 / 1000.
            }
            Some(_) => 90.,
            None => return,
        };
        if left <= 0. && matches!(self.fusion.sleep, Some(Sleep::At(_))) {
            self.finish_sleep();
            return;
        }
        let value = self.config.volume * (left / 60.).min(1.);
        if (left <= 60. || self.fusion.gain.is_some())
            && self
                .fusion
                .gain
                .is_none_or(|x| (x - value).abs() >= 0.001 || left >= 60.)
        {
            let _ = self.audio.cmd_tx.send(AudioCommand::SetVolume(value));
            self.fusion.gain = if left < 60. { Some(value) } else { None }
        }
    }
    pub fn fusion_tick(&mut self, dt: f32) {
        if !self.fusion.enabled {
            return;
        }
        self.resume_profile();
        self.sleep_tick();
        if let Some((id, _)) = self.fusion.resume_point
            && (self.queue.current().is_none_or(|e| e.track_id != id)
                || self.snapshot.track_id == Some(id)
                    && matches!(
                        self.snapshot.state,
                        TransportState::Playing | TransportState::Paused
                    ))
        {
            self.fusion.resume_point = None
        }
        self.fusion.phase = (self.fusion.phase + dt) % 1000.;
        if self.fusion.intro.is_some_and(|t| {
            t.elapsed().as_secs_f32() > 2.4
                || t.elapsed().as_secs_f32() > 0.85
                    && !self.ytm.account.pending()
                    && self.snapshot.output_format.is_some()
                    && self.fusion.pending.is_none()
        }) {
            self.fusion.intro = None;
        }
        if self.fusion.last_id != self.snapshot.track_id {
            self.fusion.last_id = self.snapshot.track_id;
            self.fusion.changed = Some(Instant::now());
        }
        if self.fusion.art != self.cover.revision {
            self.fusion.art = self.cover.revision;
            self.fusion.previous = self.fusion.tint;
            self.fusion.art_time = Some(Instant::now());
        }
        let (c, _) = self.cover.accent_rgb();
        let f = if self.fusion.settings.motion == 2 {
            1.
        } else {
            self.fusion
                .art_time
                .map_or(1., |t| (t.elapsed().as_secs_f32() / 0.85).min(1.))
        };
        for (i, v) in [c.r, c.g, c.b].into_iter().enumerate() {
            let to = 90. + f32::from(v) * 165. / 255.;
            self.fusion.tint[i] = (f32::from(self.fusion.previous[i]) * (1. - f) + to * f) as u8;
        }
        if self.snapshot.underruns > self.fusion.underruns + 2 {
            self.fusion.slow_until = Some(Instant::now() + Duration::from_secs(180));
            self.fusion.underruns = self.snapshot.underruns
        }
        let quality = if self.fusion.settings.quality == 0
            && self.fusion.slow_until.is_some_and(|t| t > Instant::now())
        {
            2
        } else {
            self.fusion.settings.quality
        };
        if QUALITY.swap(quality, Ordering::Relaxed) != quality {
            crate::core::stream::yandex::clear_streams()
        }
        if !self.fusion.settings.no_history
            && self.snapshot.state == TransportState::Playing
            && self.snapshot.position_ms >= 2000
            && let Some(e) = self.queue.current()
            && self.snapshot.track_id == Some(e.track_id)
        {
            let key = (e.track_id, self.snapshot.generation);
            if self.fusion.recorded != Some(key)
                && let Some(r) = self.record_at(self.queue.position().unwrap_or(0))
            {
                self.fusion.recorded = Some(key);
                if self
                    .fusion
                    .history
                    .first()
                    .is_none_or(|prev| prev.id != r.id)
                {
                    self.fusion.history.insert(0, r);
                    self.fusion.history.truncate(500)
                }
            }
            if let Some(r) = self.fusion.history.first_mut().filter(|r| r.id == key.0) {
                r.ms = self.snapshot.position_ms;
            }
        }
        self.save_profile(false);
    }
}

#[test]
fn timer_fades_then_pauses_and_restores_volume() {
    let (mut a, rx, _) = App::for_test(crate::config::AppConfig::default());
    a.config.volume = 0.8;
    a.fusion.sleep = Some(Sleep::At(Instant::now() + Duration::from_secs(30)));
    a.sleep_tick();
    assert!(matches!(rx.try_recv(),Ok(AudioCommand::SetVolume(v)) if (v-0.4).abs()<0.01));
    a.fusion.sleep = Some(Sleep::At(Instant::now()));
    a.sleep_tick();
    assert!(matches!(rx.try_recv(), Ok(AudioCommand::SetPaused(true))));
    assert!(matches!(rx.try_recv(),Ok(AudioCommand::SetVolume(v)) if v==0.8));
    assert!(a.fusion.sleep.is_none());
}
