use super::model::{BrowseTarget, Continuation, YtmPage, YtmShelfStatus};
use super::session::Session;
use crate::core::types::RequestId;
use crossbeam_channel::{Receiver, Sender, bounded};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PageKey {
    pub request_id: RequestId,
    pub session_generation: u64,
    pub target: BrowseTarget,
    pub page_key: u64,
}

pub struct CatalogRequest {
    pub key: PageKey,
    pub continuation: Option<Continuation>,
    pub session: Session,
}

pub struct CatalogResponse {
    pub key: PageKey,
    pub result: Result<YtmPage, YtmShelfStatus>,
}

pub fn spawn() -> (Sender<CatalogRequest>, Receiver<CatalogResponse>) {
    let (tx, requests) = bounded::<CatalogRequest>(16);
    let (responses, rx) = bounded(16);
    std::thread::Builder::new()
        .name("ytm-catalog".into())
        .spawn(move || {
            let agent = ureq::Agent::new_with_defaults();
            while let Ok(request) = requests.recv() {
                let result = cached_page(&request, &agent);
                if responses
                    .send(CatalogResponse {
                        key: request.key,
                        result,
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .expect("Не удалось запустить поток каталога");
    (tx, rx)
}

use std::{
    fs,
    hash::{DefaultHasher, Hash, Hasher},
    time::Instant,
};
static REVISION: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
pub fn invalidate() {
    REVISION.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
}
fn cached_page(r: &CatalogRequest, agent: &ureq::Agent) -> Result<YtmPage, YtmShelfStatus> {
    use std::collections::HashMap;
    use std::sync::{LazyLock, Mutex};
    static HOT: LazyLock<Mutex<HashMap<u64, (Instant, u64)>>> = LazyLock::new(Default::default);
    let fetch = || {
        r.session
            .page(agent, &r.key.target, r.continuation.as_ref())
    };
    if !crate::studio::weak()
        || r.continuation.is_some()
        || matches!(
            r.key.target,
            BrowseTarget::Wave
                | BrowseTarget::Watch { .. }
                | BrowseTarget::CustomWave(_)
                | BrowseTarget::WaveReset
                | BrowseTarget::WaveOption { .. }
                | BrowseTarget::WaveSettings
        )
    {
        return fetch();
    }
    let mut h = DefaultHasher::new();
    match &r.session {
        Session::Guest => "guest".hash(&mut h),
        Session::SignedIn(a) => a.uid.hash(&mut h),
    }
    serde_json::to_string(&r.key.target)
        .unwrap_or_default()
        .hash(&mut h);
    let key = h.finish();
    let dir = crate::config::app_data_dir().join("studio-catalog");
    let path = dir.join(format!("{key:x}.json"));
    let revision = REVISION.load(std::sync::atomic::Ordering::Relaxed);
    let cached = fs::metadata(&path)
        .ok()
        .filter(|m| m.len() < 8_000_000)
        .and_then(|m| m.modified().ok()?.elapsed().ok())
        .filter(|age| age.as_secs() < 604800)
        .and_then(|_| serde_json::from_slice::<YtmPage>(&fs::read(&path).ok()?).ok());
    // F3/F4 must always check the current account, even after an empty response.
    let personal = matches!(r.key.target, BrowseTarget::Library | BrowseTarget::Likes);
    if !personal
        && let Some(page) = &cached
        && HOT
            .lock()
            .unwrap()
            .get(&key)
            .is_some_and(|(t, v)| *v == revision && t.elapsed().as_secs() < 120)
    {
        return Ok(page.clone());
    }
    match fetch() {
        Ok(page) => {
            if let Ok(data) = serde_json::to_vec(&page)
                && data.len() < 8_000_000
                && crate::config::atomic_write(&path, &data).is_ok()
            {
                let mut hot = HOT.lock().unwrap();
                hot.retain(|_, (t, _)| t.elapsed().as_secs() < 120);
                hot.insert(key, (Instant::now(), revision));
                if let Ok(files) = fs::read_dir(dir) {
                    let mut paths: Vec<_> = files
                        .flatten()
                        .filter(|e| e.path().extension().is_some_and(|s| s == "json"))
                        .collect();
                    paths.sort_by_key(|e| {
                        std::cmp::Reverse(e.metadata().and_then(|m| m.modified()).ok())
                    });
                    for f in paths.into_iter().skip(80) {
                        let _ = fs::remove_file(f.path());
                    }
                }
            }
            Ok(page)
        }
        Err(e) => {
            // An empty snapshot must never hide an actual API error.
            if let Some(mut page) =
                cached.filter(|p| !personal || p.shelves.iter().any(|s| !s.items.is_empty()))
            {
                page.title = format!("Кэш · {}", page.title);
                Ok(page)
            } else {
                Err(e)
            }
        }
    }
}
