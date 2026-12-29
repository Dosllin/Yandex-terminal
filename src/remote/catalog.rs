use super::*;
use crate::core::{
    queue::{QueueSource, ytm_track_id},
    ytm::{
        model::{BrowseTarget as Target, Continuation, YtmItem, YtmPage},
        session::Session,
    },
};
type Row = (u64, QueueSource);
const WINDOW: usize = 25;

struct Entry {
    title: String,
    artist: String,
    item: Item,
}
enum Item {
    Song(Row),
    Folder(Target),
}
impl Entry {
    fn new(title: &str, artist: &str, item: Item) -> Self {
        Self {
            title: title.chars().take(100).collect(),
            artist: artist.chars().take(90).collect(),
            item,
        }
    }
    fn song(&self) -> Option<Row> {
        if let Item::Song(row) = &self.item {
            Some(row.clone())
        } else {
            None
        }
    }
}
#[derive(Default)]
pub(super) struct Catalog {
    entries: Vec<Entry>,
    title: String,
    offset: usize,
    version: u32,
    task: Option<Receiver<Result<YtmPage, ()>>>,
    target: Option<Target>,
    more: Option<Continuation>,
    started: Option<Instant>,
    pub(super) notice: String,
}
impl Catalog {
    pub(super) fn browse(&mut self, idx: usize, v: u32) -> Option<(String, Target)> {
        if v != self.version {
            return None;
        }
        let row = self.entries.get(idx)?;
        if let Item::Folder(target) = &row.item {
            Some((row.title.clone(), target.clone()))
        } else {
            None
        }
    }
    pub(super) fn track(&self, idx: usize, v: u32) -> Option<Row> {
        if v != self.version {
            return None;
        }
        self.entries.get(idx)?.song()
    }
    pub(super) fn play(&self, idx: usize, v: u32) -> Option<(Vec<Row>, usize)> {
        self.track(idx, v)?;
        let start = self.entries[..idx]
            .iter()
            .filter(|e| matches!(e.item, Item::Song(_)))
            .count();
        Some((self.entries.iter().filter_map(Entry::song).collect(), start))
    }
    fn reset(&mut self, title: String) {
        self.title = title;
        self.entries.clear();
        self.more = None;
        self.target = None;
        self.offset = 0;
        self.version = self.version.wrapping_add(1);
        self.notice.clear();
    }
    pub(super) fn local(&mut self, title: &str, rows: impl Iterator<Item = (String, String, Row)>) {
        if self.task.is_some() {
            return;
        }
        self.reset(title.to_string());
        self.entries = rows
            .map(|(t, a, r)| Entry::new(&t, &a, Item::Song(r)))
            .collect();
        if self.entries.is_empty() {
            self.notice = "Здесь пока пусто".into()
        }
    }
    pub(super) fn open(&mut self, title: String, target: Target, session: Session) {
        if !self.allowed() {
            return;
        }
        self.reset(title);
        self.target = Some(target);
        self.request(session)
    }
    fn allowed(&self) -> bool {
        self.task.is_none()
    }
    fn request(&mut self, session: Session) {
        let Some(target) = self.target.clone() else {
            return;
        };
        let next = self.more.clone();
        self.notice = "Загружаю…".into();
        let wait = self
            .started
            .map(|t| Duration::from_millis(650).saturating_sub(t.elapsed()))
            .unwrap_or_default();
        self.started = Some(Instant::now() + wait);
        let (tx, rx) = bounded(1);
        self.task = Some(rx);
        std::thread::spawn(move || {
            std::thread::sleep(wait);
            let result = session
                .page(&ureq::Agent::new_with_defaults(), &target, next.as_ref())
                .map_err(|_| ());
            let _ = tx.send(result);
        });
    }
    pub(super) fn step(&mut self, start: usize, v: u32, session: Session) {
        if v != self.version || self.task.is_some() {
            return;
        }
        if start < self.entries.len() {
            self.offset = start;
            self.notice.clear()
        } else if self.more.is_some() && self.allowed() {
            self.request(session)
        }
    }
    fn append(&mut self, page: YtmPage) {
        let prev = self.entries.len();
        self.more = None;
        for shelf in page.shelves {
            if shelf.continuation.is_some() {
                self.more = shelf.continuation
            }
            for it in shelf.items {
                let row = match it {
                    YtmItem::Track { item, .. } => {
                        let id = ytm_track_id(&item.id);
                        Entry {
                            title: item.title.chars().take(100).collect(),
                            artist: item.artist.chars().take(90).collect(),
                            item: Item::Song((id, QueueSource::Ytm(item))),
                        }
                    }
                    YtmItem::Collection {
                        title,
                        subtitle,
                        target:
                            target @ (Target::Likes
                            | Target::Playlist(_)
                            | Target::DataPlaylist(_)
                            | Target::Browse { .. }),
                        ..
                    } => Entry::new(&title, &subtitle, Item::Folder(target)),
                    _ => continue,
                };
                self.entries.push(row);
            }
        }
        if self.entries.len() > prev {
            self.offset = prev;
            self.notice.clear();
        } else {
            self.more = None;
            self.notice = if prev == 0 {
                "Здесь пока пусто"
            } else {
                "Это весь список"
            }
            .into()
        }
        self.version = self.version.wrapping_add(1);
    }
    pub(super) fn poll(&mut self) -> bool {
        let Some(rx) = &self.task else { return false };
        match rx.try_recv() {
            Err(crossbeam_channel::TryRecvError::Empty) => return false,
            Ok(Ok(page)) => self.append(page),
            _ => self.notice = "Не удалось загрузить. Проверь вход и сеть на ПК".into(),
        }
        self.task = None;
        true
    }
    pub(super) fn snapshot(&self) -> serde_json::Value {
        let rows: Vec<_> = self
            .entries
            .iter()
            .enumerate()
            .skip(self.offset)
            .take(WINDOW)
            .map(|(i, e)| json!([i, e.title, e.artist, matches!(e.item, Item::Folder(_))]))
            .collect();
        json!({"title":self.title,"found":rows,"offset":self.offset,"total":self.entries.len(),
           "next":self.offset+WINDOW<self.entries.len()||self.more.is_some(),
           "loading":self.task.is_some(),"version":self.version,"notice":self.notice})
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn paging_and_stale_selection() {
        let mut c = Catalog::default();
        c.local(
            "Файлы",
            (0..61).map(|id| {
                (
                    format!("Трек {id}"),
                    "Artist".into(),
                    (id, QueueSource::Local),
                )
            }),
        );
        let v = c.version;
        assert_eq!(c.snapshot()["found"].as_array().unwrap().len(), 25);
        assert_eq!(c.play(25, v).unwrap().1, 25);
        assert!(c.play(100, v).is_none());
        c.entries
            .insert(0, Entry::new("Сборник", "", Item::Folder(Target::Likes)));
        assert!(c.browse(0, v).is_some());
        assert_eq!(c.play(1, v).unwrap().1, 0);
        c.local(
            "Другие",
            (100..102).map(|id| ("song".into(), "artist".into(), (id, QueueSource::Local))),
        );
        assert!(c.track(0, v).is_none());
        assert_eq!(c.track(0, c.version).unwrap().0, 100);
    }
}
