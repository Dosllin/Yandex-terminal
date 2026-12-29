use crate::core::queue::ResolveKey;
use crate::core::stream::radio::search_radio_stations;
use crate::core::types::{RadioStation, TrackSource, YtTrackItem};
use crate::core::ytm::{model::valid_video_id, session::Session};
use crossbeam_channel::{Receiver, Sender, bounded};
use std::collections::HashMap;

use std::sync::{LazyLock, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

#[derive(Clone)]
pub enum StreamRequest {
    RadioSearch { query: String },
}

#[derive(Debug, Clone)]
pub enum StreamResult {
    RadioSearchFailed(String),
    RadioSearchDone(Vec<RadioStation>),
}

pub fn spawn_stream_worker() -> (Sender<StreamRequest>, Receiver<StreamResult>) {
    let (req_tx, req_rx) = bounded::<StreamRequest>(32);
    let (res_tx, res_rx) = bounded::<StreamResult>(32);

    std::thread::Builder::new()
        .name("stream-worker".into())
        .spawn(move || {
            while let Ok(req) = req_rx.recv() {
                let res = match req {
                    StreamRequest::RadioSearch { query } => match search_radio_stations(&query) {
                        Ok(list) => StreamResult::RadioSearchDone(list),
                        Err(e) => StreamResult::RadioSearchFailed(e),
                    },
                };
                let _ = res_tx.send(res);
            }
        })
        .ok();

    (req_tx, res_rx)
}

#[derive(Clone)]
pub struct ResolvedSource {
    pub item: YtTrackItem,
    pub source: TrackSource,
    pub duration_ms: Option<u64>,
}

const CACHE_CAPACITY: usize = 256;
const DEFAULT_URL_TTL: Duration = Duration::from_secs(15 * 60);
const URL_MARGIN_SECS: u64 = 60;

#[derive(Default)]
struct ResolvedCache {
    entries: HashMap<String, (ResolvedSource, SystemTime)>,
    generation: u64,
}

impl ResolvedSource {
    fn signed_deadline(&self) -> Option<SystemTime> {
        let TrackSource::HttpVod { url, .. } = &self.source else {
            return None;
        };
        let url = url::Url::parse(url).ok()?;
        let expiry: u64 = url
            .query_pairs()
            .find(|(key, _)| key == "expire")?
            .1
            .parse()
            .ok()?;
        UNIX_EPOCH.checked_add(Duration::from_secs(expiry.saturating_sub(URL_MARGIN_SECS)))
    }

    pub fn url_is_fresh(&self) -> bool {
        self.signed_deadline()
            .is_none_or(|deadline| deadline > SystemTime::now())
    }
}

impl ResolvedCache {
    fn get(&mut self, id: &str, now: SystemTime) -> Option<ResolvedSource> {
        let (resolved, expires_at) = self.entries.get(id)?;
        if *expires_at > now {
            return Some(resolved.clone());
        }
        self.entries.remove(id);
        None
    }

    fn invalidate(&mut self, id: &str) {
        self.generation = self.generation.wrapping_add(1);
        self.entries.remove(id);
    }

    fn insert(&mut self, resolved: &ResolvedSource, now: SystemTime) {
        let deadline = resolved.signed_deadline().unwrap_or(now + DEFAULT_URL_TTL);
        if deadline <= now {
            return;
        }
        if self.entries.len() >= CACHE_CAPACITY
            && !self.entries.contains_key(&resolved.item.id)
            && let Some(id) = self
                .entries
                .iter()
                .min_by_key(|(_, (_, expiry))| expiry)
                .map(|(id, _)| id.clone())
        {
            self.entries.remove(&id);
        }
        self.entries
            .insert(resolved.item.id.clone(), (resolved.clone(), deadline));
    }
}

static RESOLVED_CACHE: LazyLock<Mutex<ResolvedCache>> = LazyLock::new(Mutex::default);

pub fn clear_streams() {
    let mut cache = RESOLVED_CACHE.lock().unwrap();
    cache.entries.clear();
    cache.generation = cache.generation.wrapping_add(1);
}
pub fn cached_resolved(id: &str) -> Option<ResolvedSource> {
    RESOLVED_CACHE.lock().unwrap().get(id, SystemTime::now())
}

pub fn invalidate_resolved(id: &str) {
    RESOLVED_CACHE.lock().unwrap().invalidate(id);
}

fn resolve_cached(
    cache: &Mutex<ResolvedCache>,
    id: &str,
    force_refresh: bool,
    resolve: impl FnOnce() -> Result<ResolvedSource, String>,
) -> Result<ResolvedSource, String> {
    let generation = {
        let mut cache = cache.lock().unwrap();
        if force_refresh {
            cache.invalidate(id);
        } else if let Some(resolved) = cache.get(id, SystemTime::now()) {
            return Ok(resolved);
        }
        cache.generation
    };
    let resolved = resolve()?;
    let mut cache = cache.lock().unwrap();
    let now = SystemTime::now();
    if cache.generation == generation && (force_refresh || cache.get(id, now).is_none()) {
        cache.insert(&resolved, now);
    }
    Ok(resolved)
}

pub struct ResolveRequest {
    pub key: ResolveKey,
    pub item: YtTrackItem,
    pub force_refresh: bool,
    pub session: Session,
}

pub struct ResolveResponse {
    pub key: ResolveKey,
    pub result: Result<ResolvedSource, String>,
}

pub fn spawn_resolver(name: &str, responses: Sender<ResolveResponse>) -> Sender<ResolveRequest> {
    let (tx, rx) = bounded::<ResolveRequest>(8);
    std::thread::Builder::new()
        .name(name.into())
        .spawn(move || {
            let agent = ureq::Agent::new_with_defaults();
            while let Ok(mut request) = rx.recv() {
                // Newer work supersedes pending work in this lane.
                while let Ok(newer) = rx.try_recv() {
                    request = newer;
                }
                let resolve = || {
                    yt_resolve(
                        &agent,
                        &request.item,
                        request.force_refresh,
                        &request.session,
                    )
                };
                let result = if !request.session.active() {
                    Err("Сессия Яндекс завершена".into())
                } else if request.session.signed_in() {
                    resolve()
                } else {
                    resolve_cached(
                        &RESOLVED_CACHE,
                        &request.item.id,
                        request.force_refresh,
                        resolve,
                    )
                };
                if responses
                    .send(ResolveResponse {
                        key: request.key,
                        result,
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .expect("Не удалось запустить resolver Яндекс");
    tx
}

fn yt_resolve(
    _: &ureq::Agent,
    item: &YtTrackItem,
    retry: bool,
    session: &Session,
) -> Result<ResolvedSource, String> {
    if !valid_video_id(&item.id) {
        return Err("Некорректный ID трека".into());
    }
    #[derive(serde::Deserialize)]
    struct Stream {
        url: String,
        backup: Option<String>,
        ext: String,
        kbps: u32,
    }
    let quality = crate::fusion::stream_quality(retry);
    let Stream {
        url,
        backup,
        ext,
        kbps,
    } = session
        .request(serde_json::json!({"op":"audio","id":item.id,"quality":quality,"retry":retry}))?;
    if !matches!(ext.as_str(), "flac" | "mp3") || !url.starts_with("https://") {
        return Err("Поток не поддерживается".into());
    }
    crate::fusion::remember_rate(&item.id, kbps);
    Ok(ResolvedSource {
        item: item.clone(),
        duration_ms: item.duration_ms,
        source: TrackSource::HttpVod {
            url,
            backup: backup.filter(|v| v.starts_with("https://")),
            recovery: retry,
            ext,
            headers: vec![],
            cover_url: item.thumbnail.clone(),
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::ytm::model::{YtmItem, track};

    fn source(url: &str) -> ResolvedSource {
        let YtmItem::Track { item, .. } = track(
            "SampleID001",
            "Title".into(),
            "Artist".into(),
            None,
            None,
            None,
        ) else {
            unreachable!()
        };
        ResolvedSource {
            item,
            source: TrackSource::HttpVod {
                backup: None,
                recovery: false,
                url: url.into(),
                ext: "webm".into(),
                headers: Vec::new(),
                cover_url: None,
            },
            duration_ms: None,
        }
    }

    #[test]
    fn cache_honors_signed_expiry_margin_and_default_ttl() {
        let now = UNIX_EPOCH + Duration::from_secs(1_000);
        let mut cache = ResolvedCache::default();
        let signed = source("https://example.com/audio?expire=1300");
        cache.insert(&signed, now);
        assert!(
            cache
                .get(&signed.item.id, now + Duration::from_secs(239))
                .is_some()
        );
        assert!(
            cache
                .get(&signed.item.id, now + Duration::from_secs(240))
                .is_none()
        );
        let unsigned = source("https://example.com/audio");
        cache.insert(&unsigned, now);
        assert!(
            cache
                .get(
                    &unsigned.item.id,
                    now + DEFAULT_URL_TTL - Duration::from_secs(1)
                )
                .is_some()
        );
        assert!(
            cache
                .get(&unsigned.item.id, now + DEFAULT_URL_TTL)
                .is_none()
        );
    }

    #[test]
    fn force_refresh_bypasses_and_evicts_the_previous_resolution_even_on_failure() {
        let cache = Mutex::new(ResolvedCache::default());
        let first = source("https://example.com/first");
        let id = first.item.id.clone();
        resolve_cached(&cache, &id, false, || Ok(first.clone())).unwrap();
        let cached = resolve_cached(&cache, &id, false, || panic!("cache miss")).unwrap();
        assert!(
            matches!(cached.source, TrackSource::HttpVod { url, .. } if url.ends_with("/first"))
        );
        assert!(resolve_cached(&cache, &id, true, || Err("403/410 retry failed".into())).is_err());
        assert!(cache.lock().unwrap().get(&id, SystemTime::now()).is_none());
        resolve_cached(&cache, &id, false, || Ok(first)).unwrap();
        let fresh = resolve_cached(&cache, &id, true, || {
            Ok(source("https://example.com/fresh"))
        })
        .unwrap();
        assert!(
            matches!(fresh.source, TrackSource::HttpVod { url, .. } if url.ends_with("/fresh"))
        );
        let cached = resolve_cached(&cache, &id, false, || panic!("cache miss")).unwrap();
        assert!(
            matches!(cached.source, TrackSource::HttpVod { url, .. } if url.ends_with("/fresh"))
        );
    }
}
