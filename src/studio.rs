use crate::{
    app::App,
    config::{app_data_dir, atomic_write},
    core::types::TransportState,
    discord::Presence,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};
static WEAK: AtomicBool = AtomicBool::new(false);
pub fn weak() -> bool {
    WEAK.load(Ordering::Relaxed)
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Panel {
    Control,
    Eq,
    Queue,
    Stats,
    Id,
}
#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Options {
    #[serde(default = "default_neon")]
    pub neon: bool,
    pub density: u8,
    pub dynamic: bool,
    pub bands: [i8; 10],
    pub fade: u8,
    pub weak: bool,
    pub karaoke: bool,
    pub discord: bool,
    pub client: String,
}
fn default_neon() -> bool {
    true
}
#[derive(Default, Serialize, Deserialize)]
pub struct Song {
    pub artist: String,
    pub title: String,
    pub ms: u64,
    pub plays: u64,
}
#[derive(Default, Serialize, Deserialize)]
pub struct Stats {
    pub month: String,
    pub songs: BTreeMap<String, Song>,
}
#[derive(Default)]
pub struct Studio {
    pub opts: Options,
    pub panel: Option<Panel>,
    // The drawer can remain open while the catalogue owns keyboard focus.
    pub drawer: bool,
    pub drawer_focus: bool,
    pub drawer_rect: ratatui::layout::Rect,
    pub drawer_rows: ratatui::layout::Rect,
    pub drawer_scroll: usize,
    pub focus: usize,
    pub band: usize,
    pub selected: usize,
    pub scroll: usize,
    pub drag: Option<usize>,
    pub rect: ratatui::layout::Rect,
    pub mini: bool,
    pub id_input: String,
    pub stats: Stats,
    pub presence: Presence,
    pub notice: String,
    prev: Option<(u64, u64, u64)>,
    song_key: String,
    listened: u64,
    dirty: bool,
    save_at: Option<Instant>,
    clock: Option<Instant>,
}
fn month() -> String {
    #[cfg(windows)]
    {
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn GetLocalTime(t: *mut [u16; 8]);
        }
        let mut time = [0; 8];
        unsafe { GetLocalTime(&mut time) };
        format!("{}-{:02}", time[0], time[1])
    }
    #[cfg(not(windows))]
    {
        use std::time::{SystemTime, UNIX_EPOCH};
        let mut days = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs()
            / 86400;
        let mut y = 1970;
        loop {
            let leap = y % 4 == 0 && (y % 100 != 0 || y % 400 == 0);
            for (m, d) in [31, 28 + leap as u64, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31]
                .iter()
                .enumerate()
            {
                if days < *d {
                    return format!("{y}-{:02}", m + 1);
                }
                days -= *d;
            }
            y += 1;
        }
    }
}
fn read<T: serde::de::DeserializeOwned + Default>(name: &str) -> T {
    std::fs::read(app_data_dir().join(name))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}
impl Studio {
    pub fn load() -> Self {
        let mut opts: Options = read("studio.json");
        if !app_data_dir().join("studio.json").exists() {
            opts.neon = true;
            opts.dynamic = true;
            opts.fade = 4;
            opts.weak = true;
        }
        opts.density = opts.density.min(2);
        opts.fade = match opts.fade {
            3..=5 => opts.fade,
            _ => 0,
        };
        for v in &mut opts.bands {
            *v = (*v).clamp(-12, 12);
        }
        WEAK.store(opts.weak, Ordering::Relaxed);
        let mut s = Self {
            opts,
            ..Default::default()
        };
        s.new_month();
        s
    }
    fn new_month(&mut self) {
        self.clock = Some(Instant::now());
        let m = month();
        if self.stats.month != m {
            self.flush();
            self.stats = read(&format!("listening-{m}.json"));
            self.stats.month = m;
            self.listened = 0;
        }
    }
    pub fn save(&mut self) {
        WEAK.store(self.opts.weak, Ordering::Relaxed);
        if !cfg!(test)
            && atomic_write(
                &app_data_dir().join("studio.json"),
                &serde_json::to_vec(&self.opts).unwrap(),
            )
            .is_err()
        {
            self.notice = "Не удалось сохранить настройки".into()
        }
    }
    fn flush(&mut self) {
        if self.dirty && !cfg!(test) {
            let file = app_data_dir().join(format!("listening-{}.json", self.stats.month));
            if atomic_write(&file, &serde_json::to_vec(&self.stats).unwrap()).is_ok() {
                self.dirty = false
            } else {
                self.notice = "Не удалось сохранить статистику".into()
            }
        }
        self.save_at = Some(Instant::now())
    }
    pub fn finish(&mut self) {
        self.flush();
        self.presence.clear()
    }
    fn observe(
        &mut self,
        id: u64,
        generation: u64,
        pos: u64,
        artist: &str,
        title: &str,
        duration: Option<u64>,
    ) {
        let delta = match self.prev.replace((id, generation, pos)) {
            Some((old, g, p)) if old == id && g == generation && pos >= p && pos - p < 2000 => {
                pos - p
            }
            Some((old, _, p)) if old == id && (pos > 1000 || p < 1000) => 0,
            _ => {
                self.listened = 0;
                self.song_key = format!("{id}:{artist} — {title}");
                0
            }
        };
        if delta == 0 {
            return;
        }
        let rec = self
            .stats
            .songs
            .entry(self.song_key.clone())
            .or_insert_with(|| Song {
                artist: artist.into(),
                title: title.into(),
                ..Default::default()
            });
        let threshold = duration.unwrap_or(60000).clamp(2000, 60000) / 2;
        if self.listened < threshold && self.listened + delta >= threshold {
            rec.plays += 1
        }
        self.listened += delta;
        rec.ms += delta;
        self.dirty = true;
    }
}
impl App {
    pub fn studio_tick(&mut self) {
        if self.studio.clock.is_none() {
            return;
        }
        if self
            .studio
            .clock
            .is_some_and(|t| t.elapsed() > Duration::from_secs(30))
        {
            self.studio.new_month()
        }
        if self
            .studio
            .save_at
            .is_none_or(|t| t.elapsed() > Duration::from_secs(20))
        {
            self.studio.flush()
        }
        let playing = self.snapshot.state == TransportState::Playing;
        let meta = self.snapshot.track_id.and_then(|id| {
            self.tracks_by_id
                .get(&id)
                .or(self.stream_now_playing.as_ref().filter(|m| m.id == id))
        });
        if let Some(m) = meta.filter(|_| playing) {
            self.studio.observe(
                m.id,
                self.snapshot.generation,
                self.snapshot.position_ms,
                &m.artist,
                &m.title,
                self.snapshot.duration_ms,
            );
        } else if self.snapshot.state == TransportState::Stopped {
            self.studio.prev = None
        }
        self.studio.presence.tick(
            &self.studio.opts,
            meta.filter(|_| playing)
                .map(|m| (m.title.as_str(), m.artist.as_str())),
        );
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn counts_played_time_once_and_excludes_seeks() {
        let mut s = Studio::default();
        for p in (0..=35).map(|i| i * 1000).chain([89000, 90000, 90000]) {
            s.observe(42, 1, p, "Artist", "Title", None)
        }
        let r = s.stats.songs.values().next().unwrap();
        assert_eq!((r.ms, r.plays), (36000, 1));
    }
}
