//! A single, explicitly paired browser. No filesystem routes or account secrets.
mod catalog;
use crate::core::ytm::model::BrowseTarget;
use crate::{
    app::App,
    core::{lyrics::LyricsState, types::TransportState},
};
use base64::{
    Engine as _,
    engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD},
};
use crossbeam_channel::{Receiver, Sender, bounded};
use serde::Deserialize;
use serde_json::json;
use sha1::{Digest, Sha1};
use std::{
    io::{self, Read, Write},
    net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream},
    sync::{
        Arc, Mutex,
        atomic::{AtomicU8, Ordering},
    },
    time::{Duration, Instant},
};
const READY: u8 = 0;
pub const ASK: u8 = 1;
pub const LIVE: u8 = 2;
const END: u8 = 3;
const WEB: &str = include_str!("phone.html");
const TTL: u64 = 120;
#[derive(Deserialize, Debug)]
#[serde(tag = "op", rename_all = "lowercase", deny_unknown_fields)]
enum Command {
    Toggle,
    Prev,
    Next,
    Volume {
        value: u8,
    },
    Seek {
        ms: u64,
    },
    Like,
    Dislike,
    Wave,
    Visual,
    Play {
        index: usize,
        rev: u64,
    },
    Remove {
        index: usize,
        rev: u64,
    },
    Page {
        start: usize,
    },
    Search {
        query: String,
    },
    Add {
        idx: usize,
        version: u32,
        next: bool,
    },
    Library {
        kind: String,
    },
    Browse {
        idx: usize,
        version: u32,
    },
    Results {
        start: usize,
        version: u32,
    },
    Listen {
        idx: usize,
        version: u32,
    },
    Disconnect,
}
#[derive(Default)]
pub struct Remote {
    service: Option<Server>,
    pub addresses: Vec<Ipv4Addr>,
    pub selected: usize,
    pub message: String,
    pub minimize: bool,
    pub hidden: bool,
}
struct Server {
    addr: SocketAddr,
    secret: String,
    started: Instant,
    state: Arc<AtomicU8>,
    peer: Arc<Mutex<String>>,
    snapshot: Arc<Mutex<String>>,
    rx: Receiver<Command>,
    last: Option<Instant>,
    page: Option<usize>,
    catalog: catalog::Catalog,
    art: Arc<Mutex<(u64, String)>>,
    art_key: Option<(u64, Option<u64>)>,
    art_sent: bool,
    art_job: Option<Receiver<((u64, Option<u64>), String)>>,
}
impl Drop for Server {
    fn drop(&mut self) {
        self.state.store(END, Ordering::Release)
    }
}

// A virtual switch often comes first in the Windows adapter list. Prefer a
// directly reachable router, then the physical interface and Windows metric.
#[cfg(any(windows, test))]
fn ranked_interfaces(mut candidates: Vec<(Ipv4Addr, bool, bool, u32)>) -> Vec<Ipv4Addr> {
    candidates.sort_by_key(|&(_, router, hardware, metric)| (!router, !hardware, metric));
    let mut out = Vec::new();
    for (ip, _, _, _) in candidates {
        if ip.is_private() && !out.contains(&ip) {
            out.push(ip);
        }
    }
    out
}

#[cfg(windows)]
pub(crate) fn interfaces() -> Vec<Ipv4Addr> {
    use windows_sys::Win32::NetworkManagement::IpHelper::*;
    use windows_sys::Win32::Networking::WinSock::{AF_INET, SOCKADDR_IN};
    let mut sz = 16384u32;
    let mut out = Vec::new();
    for _ in 0..3 {
        let mut mem = vec![0u64; (sz as usize).div_ceil(8)];
        let head = mem.as_mut_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>();
        // Keep the backing buffer alive until both linked lists have been traversed.
        unsafe {
            let rc = GetAdaptersAddresses(
                AF_INET as u32,
                GAA_FLAG_INCLUDE_GATEWAYS,
                std::ptr::null(),
                head,
                &mut sz,
            );
            if rc == 111 && sz < 4_000_000 {
                continue;
            }
            if rc != 0 {
                break;
            }
            let mut p = head;
            while !p.is_null() {
                let a = &*p;
                if a.OperStatus == 1 && matches!(a.IfType, 6 | 71) {
                    let mut row = MIB_IF_ROW2::default();
                    row.InterfaceIndex = a.Anonymous1.Anonymous.IfIndex;
                    let hardware = GetIfEntry2(&mut row) == 0
                        && row.InterfaceAndOperStatusFlags._bitfield & 1 != 0;
                    let mut gateways = Vec::new();
                    let mut g = a.FirstGatewayAddress;
                    while !g.is_null() {
                        let ptr = (*g).Address.lpSockaddr;
                        if !ptr.is_null() && (*ptr).sa_family == AF_INET {
                            gateways.push(Ipv4Addr::from(
                                (*ptr.cast::<SOCKADDR_IN>())
                                    .sin_addr
                                    .S_un
                                    .S_addr
                                    .to_ne_bytes(),
                            ));
                        }
                        g = (*g).Next;
                    }
                    let mut u = a.FirstUnicastAddress;
                    while !u.is_null() {
                        let ptr = (*u).Address.lpSockaddr;
                        if !ptr.is_null() && (*ptr).sa_family == AF_INET {
                            let ip = Ipv4Addr::from(
                                (*ptr.cast::<SOCKADDR_IN>())
                                    .sin_addr
                                    .S_un
                                    .S_addr
                                    .to_ne_bytes(),
                            );
                            if ip.is_private() {
                                let prefix = (*u).OnLinkPrefixLength;
                                let router = (1..=31).contains(&prefix)
                                    && gateways.iter().any(|gw| {
                                        !gw.is_unspecified()
                                            && *gw != ip
                                            && (u32::from(*gw) ^ u32::from(ip)) >> (32 - prefix)
                                                == 0
                                    });
                                out.push((ip, router, hardware, a.Ipv4Metric))
                            }
                        }
                        u = (*u).Next;
                    }
                }
                p = a.Next;
            }
        }
        break;
    }
    ranked_interfaces(out)
}
#[cfg(not(windows))]
pub(crate) fn interfaces() -> Vec<Ipv4Addr> {
    Vec::new()
}
impl Remote {
    pub fn start(&mut self, change: bool) {
        if self.service.is_some() && !change {
            return;
        }
        let previous = self.addresses.get(self.selected).copied();
        self.stop();
        self.addresses = interfaces();
        self.selected = 0;
        if self.addresses.is_empty() {
            self.message = "Нет локального IPv4. Проверь Wi-Fi или Ethernet.".into();
            return;
        }
        if change && let Some(i) = self.addresses.iter().position(|v| Some(*v) == previous) {
            self.selected = (i + 1) % self.addresses.len()
        }
        match Server::bind(self.addresses[self.selected]) {
            Ok(s) => {
                self.service = Some(s);
                self.message.clear()
            }
            Err(e) => self.message = format!("Ошибка сети · {e}"),
        }
    }
    pub fn stop(&mut self) {
        self.service = None;
        self.message = "Пульт отключён".into()
    }
    pub fn status(&self) -> u8 {
        self.service
            .as_ref()
            .map_or(END, |s| s.state.load(Ordering::Acquire))
    }
    pub fn approve(&self) {
        if let Some(s) = &self.service {
            let _ = s
                .state
                .compare_exchange(ASK, LIVE, Ordering::AcqRel, Ordering::Acquire);
        }
    }
    pub fn info(&self) -> (String, String, u64) {
        self.service
            .as_ref()
            .map(|s| {
                (
                    format!("http://{}/#{}", s.addr, s.secret),
                    s.peer.lock().unwrap().clone(),
                    TTL.saturating_sub(s.started.elapsed().as_secs()),
                )
            })
            .unwrap_or_default()
    }
    pub fn connected(&self) -> bool {
        self.status() == LIVE
    }
    pub fn listening(&self) -> bool {
        self.service.is_some()
    }
}
impl Server {
    fn bind(ip: Ipv4Addr) -> io::Result<Self> {
        let listener = TcpListener::bind((ip, 0))?;
        listener.set_nonblocking(true)?;
        let (tx, rx) = bounded(32);
        let server = Self {
            addr: listener.local_addr()?,
            secret: URL_SAFE_NO_PAD.encode(rand::random::<[u8; 16]>()),
            started: Instant::now(),
            state: Arc::new(AtomicU8::new(READY)),
            peer: Default::default(),
            snapshot: Default::default(),
            rx,
            last: None,
            page: None,
            catalog: Default::default(),
            art: Default::default(),
            art_key: None,
            art_sent: false,
            art_job: None,
        };
        let state = server.state.clone();
        let peer = server.peer.clone();
        let data = server.snapshot.clone();
        let art = server.art.clone();
        let secret = server.secret.clone();
        let start = server.started;
        std::thread::Builder::new()
            .name("ECHO LAN".into())
            .spawn(move || {
                let mut busy = Vec::<std::thread::JoinHandle<()>>::new();
                while state.load(Ordering::Acquire) < END {
                    if start.elapsed().as_secs() >= TTL && state.load(Ordering::Acquire) != LIVE {
                        break;
                    }
                    busy.retain(|t| !t.is_finished());
                    if busy.len() < 4
                        && let Ok((mut stream, from)) = listener.accept()
                    {
                        let allowed = match from.ip() {
                            std::net::IpAddr::V4(v) => {
                                v.is_private() || (cfg!(test) && v.is_loopback())
                            }
                            _ => false,
                        };
                        if !allowed {
                            continue;
                        }
                        let st = state.clone();
                        let key = secret.clone();
                        let who = peer.clone();
                        let shared = data.clone();
                        let picture = art.clone();
                        let send = tx.clone();
                        busy.push(std::thread::spawn(move || {
                            let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));
                            if !matches!(handshake(&mut stream, &key), Ok(true)) {
                                return;
                            }
                            if st
                                .compare_exchange(READY, ASK, Ordering::AcqRel, Ordering::Acquire)
                                .is_err()
                            {
                                return;
                            }
                            *who.lock().unwrap() = from.ip().to_string();
                            let _ = session(stream, &st, shared, picture, send);
                            st.store(END, Ordering::Release)
                        }));
                    }
                    std::thread::sleep(Duration::from_millis(45))
                }
                state.store(END, Ordering::Release)
            })?;
        Ok(server)
    }
}
fn invalid() -> io::Error {
    io::ErrorKind::InvalidData.into()
}
fn handshake(s: &mut TcpStream, secret: &str) -> io::Result<bool> {
    // On Windows an accepted socket can inherit nonblocking mode from the
    // listener. Partial HTTP/WebSocket frames must wait for the next packet.
    s.set_nonblocking(false)?;
    let host = s.local_addr()?.to_string();
    s.set_read_timeout(Some(Duration::from_secs(2)))?;
    let start = Instant::now();
    let mut raw = [0; 8192];
    let mut len = 0;
    while !raw[..len].ends_with(b"\r\n\r\n") {
        if start.elapsed() > Duration::from_secs(3) || len == raw.len() {
            return Err(invalid());
        }
        let n = s.read(&mut raw[len..])?;
        if n == 0 {
            return Err(invalid());
        }
        len += n;
    }
    let mut headers = [httparse::EMPTY_HEADER; 48];
    let mut r = httparse::Request::new(&mut headers);
    if !r.parse(&raw[..len]).map_err(|_| invalid())?.is_complete() || r.method != Some("GET") {
        return Err(invalid());
    }
    let get = |name: &str| {
        let mut all = r
            .headers
            .iter()
            .filter(|h| h.name.eq_ignore_ascii_case(name));
        let v = all
            .next()
            .and_then(|h| std::str::from_utf8(h.value).ok())
            .unwrap_or("");
        if all.next().is_some() { "" } else { v }
    };
    if get("Host") != host {
        return Err(invalid());
    }
    if r.path == Some("/") {
        write!(
            s,
            "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nX-Frame-Options: DENY\r\nContent-Security-Policy: default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; img-src data:; connect-src ws://{host}; frame-ancestors 'none'; base-uri 'none'\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            WEB.len(),
            WEB
        )?;
        return Ok(false);
    }
    let key = get("Sec-WebSocket-Key");
    if r.path != Some("/control")
        || get("Origin") != format!("http://{host}")
        || !get("Upgrade").eq_ignore_ascii_case("websocket")
        || get("Sec-WebSocket-Version") != "13"
        || get("Sec-WebSocket-Protocol") != secret
        || STANDARD.decode(key).map_err(|_| invalid())?.len() != 16
    {
        return Err(invalid());
    }
    let accept = STANDARD.encode(Sha1::digest(
        format!("{key}258EAFA5-E914-47DA-95CA-C5AB0DC85B11").as_bytes(),
    ));
    write!(
        s,
        "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {accept}\r\nSec-WebSocket-Protocol: {secret}\r\n\r\n"
    )?;
    Ok(true)
}
fn send(s: &mut TcpStream, opcode: u8, msg: &[u8]) -> io::Result<()> {
    let mut buf = vec![128 | opcode];
    if msg.len() < 126 {
        buf.push(msg.len() as u8)
    } else if msg.len() <= 65535 {
        buf.push(126);
        buf.extend((msg.len() as u16).to_be_bytes())
    } else {
        buf.push(127);
        buf.extend((msg.len() as u64).to_be_bytes())
    }
    buf.extend(msg);
    s.write_all(&buf)
}
fn session(
    mut s: TcpStream,
    st: &AtomicU8,
    data: Arc<Mutex<String>>,
    art: Arc<Mutex<(u64, String)>>,
    tx: Sender<Command>,
) -> io::Result<()> {
    s.set_nodelay(true)?;
    s.set_read_timeout(Some(Duration::from_millis(90)))?;
    let mut last = String::new();
    let mut sent_art = 0;
    let mut active = Instant::now();
    let mut ping = Instant::now();
    while st.load(Ordering::Acquire) < END && active.elapsed() < Duration::from_secs(52) {
        let live = st.load(Ordering::Acquire) == LIVE;
        if live {
            let picture = {
                let a = art.lock().unwrap();
                (sent_art != a.0).then(|| a.clone())
            };
            if let Some((rev, msg)) = picture {
                send(&mut s, 1, msg.as_bytes())?;
                sent_art = rev
            }
            let next = data.lock().unwrap().clone();
            if next != last && !next.is_empty() {
                send(&mut s, 1, next.as_bytes())?;
                last = next
            }
        }
        if ping.elapsed() > Duration::from_secs(18) {
            send(&mut s, 9, &[])?;
            ping = Instant::now()
        }
        let mut head = [0; 2];
        match s.read(&mut head[..1]) {
            Ok(0) => break,
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                ) =>
            {
                continue;
            }
            Err(e) => return Err(e),
            _ => {}
        }
        s.set_read_timeout(Some(Duration::from_secs(2)))?;
        s.read_exact(&mut head[1..])?;
        let len = (head[1] & 127) as usize;
        if head[1] & 128 == 0 || len > 125 {
            return Err(invalid());
        }
        let mut mask = [0; 4];
        s.read_exact(&mut mask)?;
        let mut body = vec![0; len];
        s.read_exact(&mut body)?;
        s.set_read_timeout(Some(Duration::from_millis(90)))?;
        for (i, b) in body.iter_mut().enumerate() {
            *b ^= mask[i % 4]
        }
        active = Instant::now();
        match head[0] {
            0x88 => break,
            0x89 => send(&mut s, 10, &body)?,
            0x8a => {}
            0x81 if !live => continue,
            0x81 if live && st.load(Ordering::Acquire) == LIVE => {
                let cmd = serde_json::from_slice(&body).map_err(|_| invalid())?;
                if tx.try_send(cmd).is_err() {
                    break;
                }
            }
            _ => return Err(invalid()),
        }
    }
    Ok(())
}

impl App {
    pub fn remote_tick(&mut self) {
        if !self.remote.listening() {
            return;
        }
        if self.remote.status() == END {
            self.remote.stop();
            self.remote.message = "Связь закрыта · Enter новый QR".into();
            self.set_status("Пульт отключён");
            return;
        }
        if !self.remote.connected() {
            return;
        }
        for _ in 0..8 {
            let Some(s) = self.remote.service.as_mut() else {
                return;
            };
            let Ok(cmd) = s.rx.try_recv() else { break };
            s.last = None;
            match cmd {
                Command::Toggle => self.toggle_pause(),
                Command::Prev => self.previous_song(),
                Command::Next => self.next_track(),
                Command::Volume { value } if value <= 100 => {
                    self.adjust_volume(value as f32 / 100. - self.config.volume)
                }
                Command::Seek { ms }
                    if self.snapshot.seekable
                        && self.snapshot.duration_ms.is_some_and(|d| ms <= d) =>
                {
                    self.seek_relative_ms(ms as i64 - self.snapshot.position_ms as i64)
                }
                Command::Like => self.toggle_playing_rating(true),
                Command::Dislike => self.toggle_playing_rating(false),
                Command::Wave if self.ytm.account.session.signed_in() => self.ytm_play_wave(),
                #[cfg(windows)]
                Command::Visual => self.media.show = true,
                Command::Play { index, rev }
                    if rev == self.queue.revision && index < self.queue.len() =>
                {
                    self.advance_to(index)
                }
                Command::Remove { index, rev }
                    if rev == self.queue.revision && index < self.queue.len() =>
                {
                    self.edit_queue(index, None)
                }
                Command::Page { start } => {
                    s.page = Some(start.min(self.queue.len().saturating_sub(1)))
                }
                Command::Search { query }
                    if !query.trim().is_empty() && !query.chars().any(char::is_control) =>
                {
                    s.catalog.open(
                        "Поиск".into(),
                        BrowseTarget::Search(query.trim().to_owned()),
                        self.ytm.account.session.clone(),
                    )
                }
                Command::Library { kind } => match kind.as_str() {
                    "likes" => s.catalog.open(
                        "Мне нравится".into(),
                        BrowseTarget::Likes,
                        self.ytm.account.session.clone(),
                    ),
                    "playlists" => s.catalog.open(
                        "Плейлисты".into(),
                        BrowseTarget::Library,
                        self.ytm.account.session.clone(),
                    ),
                    "chart" => s.catalog.open(
                        "Чарт".into(),
                        BrowseTarget::World,
                        self.ytm.account.session.clone(),
                    ),
                    "local" => s.catalog.local(
                        "Файлы на ПК",
                        self.all_tracks.iter().map(|t| {
                            (
                                t.title.clone(),
                                t.artist.clone(),
                                (t.id, crate::core::queue::QueueSource::Local),
                            )
                        }),
                    ),
                    "history" => s.catalog.local(
                        "История",
                        self.fusion
                            .history
                            .iter()
                            .map(|t| (t.title.clone(), t.artist.clone(), (t.id, t.source.clone()))),
                    ),
                    _ => {}
                },
                Command::Browse { idx, version } => {
                    if let Some((title, target)) = s.catalog.browse(idx, version) {
                        s.catalog
                            .open(title, target, self.ytm.account.session.clone())
                    }
                }
                Command::Results { start, version } => {
                    s.catalog
                        .step(start, version, self.ytm.account.session.clone())
                }
                Command::Listen { idx, version } => {
                    if let Some((rows, pos)) = s.catalog.play(idx, version) {
                        s.page = None;
                        self.start_queue(rows, pos, true, None, false);
                    }
                }
                Command::Add { idx, version, next } => {
                    if let Some((id, src)) = s.catalog.track(idx, version) {
                        s.catalog.notice = if next {
                            "Сыграет следующей"
                        } else {
                            "В конце очереди"
                        }
                        .into();
                        self.enqueue_record(id, src, next)
                    }
                }
                Command::Disconnect => {
                    self.remote.stop();
                    return;
                }
                _ => {}
            }
        }
        let Some(s) = self.remote.service.as_mut() else {
            return;
        };
        if s.catalog.poll() {
            s.last = None
        }
        let key = (self.cover.revision, self.snapshot.track_id);
        if s.art_key != Some(key) {
            s.art_key = Some(key);
            s.art_sent = false;
            let mut a = s.art.lock().unwrap();
            *a = (a.0.wrapping_add(1), json!({"art":""}).to_string());
        }
        if let Some(job) = &s.art_job {
            match job.try_recv() {
                Ok((k, data)) => {
                    if k == key {
                        let mut a = s.art.lock().unwrap();
                        *a = (a.0.wrapping_add(1), json!({"art":data}).to_string());
                    }
                    s.art_job = None;
                }
                Err(crossbeam_channel::TryRecvError::Disconnected) => s.art_job = None,
                _ => {}
            }
        }
        if s.art_job.is_none()
            && s.art_key == Some(key)
            && key.1 == Some(self.cover.texture.track_id)
            && !s.art_sent
        {
            let tex = self.cover.texture.clone();
            let (tx, rx) = bounded(1);
            s.art_job = Some(rx);
            s.art_sent = true;
            std::thread::spawn(move || {
                let img = tex.raster(320, 320, crate::core::types::CoverMode::StaticGlow, 0.);
                let mut jpeg = io::Cursor::new(Vec::new());
                let rgb = image::DynamicImage::ImageRgba8(img).to_rgb8();
                let data = if rgb.write_to(&mut jpeg, image::ImageFormat::Jpeg).is_ok() {
                    format!(
                        "data:image/jpeg;base64,{}",
                        STANDARD.encode(jpeg.into_inner())
                    )
                } else {
                    String::new()
                };
                let _ = tx.send((key, data));
            });
        }
        let s = self.remote.service.as_ref().unwrap();
        if s.last
            .is_some_and(|t| t.elapsed() < Duration::from_millis(380))
        {
            return;
        }
        let at = self.queue.position().unwrap_or(0);
        let start = s
            .page
            .unwrap_or(at / 25 * 25)
            .min(self.queue.len().saturating_sub(1) / 25 * 25);
        let clean = |x: &str| x.chars().take(100).collect::<String>();
        let entries: Vec<_> = (start..(start + 25).min(self.queue.len()))
            .filter_map(|i| {
                self.record_at(i)
                    .map(|r| json!([i, clean(&r.title), clean(&r.artist)]))
            })
            .collect();
        let line = match &self.lyrics {
            LyricsState::Synced { lines, .. } => self
                .lyrics
                .active_synced_index(self.snapshot.position_ms)
                .and_then(|i| lines.get(i))
                .map(|l| clean(&l.text)),
            _ => None,
        };
        let (title, artist) = self
            .current_track()
            .map(|t| (clean(&t.title), clean(&t.artist)))
            .unwrap_or(("Выбери песню на ПК".into(), String::new()));
        let catalog = s.catalog.snapshot();
        let snap=json!({"catalog":catalog,"name":title,"artist":artist,"playing":self.snapshot.state==TransportState::Playing,"pos":self.snapshot.position_ms,"duration":self.snapshot.duration_ms,"canSeek":self.snapshot.seekable,"volume":(self.config.volume*100.).round() as u8,"queue":entries,"rev":self.queue.revision,"at":at,"start":start,"count":self.queue.len(),"rating":self.playing_rating_label(),"yandex":self.playing_yandex_id().is_some(),"lyric":line,"tint":self.fusion.tint}).to_string();
        *s.snapshot.lock().unwrap() = snap;
        self.remote.service.as_mut().unwrap().last = Some(Instant::now())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn home_router_precedes_virtual_interfaces_and_duplicate_addresses() {
        let lan = Ipv4Addr::new(192, 168, 31, 205);
        let wsl = Ipv4Addr::new(172, 25, 112, 1);
        let host_only = Ipv4Addr::new(192, 168, 56, 1);
        let vpn = Ipv4Addr::new(10, 8, 0, 2);
        assert_eq!(
            ranked_interfaces(vec![
                (wsl, false, false, 1),
                (host_only, false, false, 9),
                (lan, true, true, 25),
                (vpn, true, false, 1),
                (lan, false, false, 2),
                (Ipv4Addr::LOCALHOST, true, true, 1)
            ]),
            vec![lan, vpn, wsl, host_only]
        );
    }
    #[cfg(windows)]
    #[test]
    fn show_selected_lan_for_diagnostics() {
        let candidates = interfaces();
        eprintln!("ECHO first LAN address: {:?}", candidates.first());
        assert!(candidates.iter().all(Ipv4Addr::is_private));
    }
    #[test]
    fn phone_receives_jpeg_and_metadata_only() {
        let (mut a, _, _) = App::for_test(crate::config::AppConfig::default());
        let s = Server::bind(Ipv4Addr::LOCALHOST).unwrap();
        s.state.store(LIVE, Ordering::Release);
        let art = s.art.clone();
        let snap = s.snapshot.clone();
        a.remote.service = Some(s);
        a.snapshot.track_id = Some(a.cover.texture.track_id);
        for _ in 0..150 {
            a.remote_tick();
            if art.lock().unwrap().0 >= 2 {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        let picture: serde_json::Value = serde_json::from_str(&art.lock().unwrap().1).unwrap();
        let data = picture["art"]
            .as_str()
            .unwrap()
            .strip_prefix("data:image/jpeg;base64,")
            .unwrap();
        let image = image::load_from_memory(&STANDARD.decode(data).unwrap()).unwrap();
        assert_eq!((image.width(), image.height()), (320, 320));
        let snap = snap.lock().unwrap();
        assert!(!snap.contains("base64"));
        assert!(!snap.contains("token"));
        assert!(snap.contains("catalog"));
        a.remote.stop();
    }
    fn dial(s: &Server, origin: &str, key: &str) -> TcpStream {
        let mut c = TcpStream::connect(s.addr).unwrap();
        c.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
        write!(c,"GET /control HTTP/1.1\r\nHost: {}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nOrigin: http://{}\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Protocol: {}\r\n\r\n",s.addr,origin,key).unwrap();
        c
    }
    #[test]
    fn pair_requires_local_approval_and_rejects_foreign_origin() {
        let mut remote = Remote::default();
        let s = Server::bind(Ipv4Addr::LOCALHOST).unwrap();
        let addr = s.addr.to_string();
        let mut buf = [0; 512];
        for (origin, key) in [("bad.invalid", s.secret.as_str()), (addr.as_str(), "bad")] {
            let mut c = dial(&s, origin, key);
            assert_eq!(c.read(&mut buf).unwrap_or_default(), 0);
            assert_eq!(s.state.load(Ordering::Acquire), READY)
        }
        let mut c = dial(&s, &addr, &s.secret);
        let mut response = Vec::new();
        while !response.ends_with(b"\r\n\r\n") {
            let mut b = [0];
            c.read_exact(&mut b).unwrap();
            response.push(b[0])
        }
        assert!(String::from_utf8_lossy(&response).contains("s3pPLMBiTxaQ9kYGzzhZRbK+xOo="));
        let queue = s.rx.clone();
        remote.service = Some(s);
        for _ in 0..40 {
            if remote.status() == ASK {
                break;
            }
            std::thread::sleep(Duration::from_millis(10))
        }
        assert_eq!(remote.status(), ASK);
        {
            let s = remote.service.as_ref().unwrap();
            *s.snapshot.lock().unwrap() = "{}".into();
            *s.art.lock().unwrap() = (1, "cover".into());
        }
        c.set_read_timeout(Some(Duration::from_millis(220)))
            .unwrap();
        assert!(c.read(&mut buf).is_err_and(|e| matches!(
            e.kind(),
            io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
        )));
        c.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
        remote.approve();
        c.read_exact(&mut buf[..7]).unwrap();
        assert_eq!(&buf[..7], b"\x81\x05cover");
        c.read_exact(&mut buf[..4]).unwrap();
        assert_eq!(&buf[..4], b"\x81\x02{}");
        let body = br#"{"op":"volume","value":35}"#;
        let mut f = vec![129, 128 + body.len() as u8, 1, 2, 3, 4];
        f.extend(
            body.iter()
                .enumerate()
                .map(|(i, b)| b ^ ((i % 4 + 1) as u8)),
        );
        c.write_all(&f[..1]).unwrap();
        std::thread::sleep(Duration::from_millis(145));
        c.write_all(&f[1..]).unwrap();
        assert!(matches!(
            queue.recv_timeout(Duration::from_secs(2)),
            Ok(Command::Volume { value: 35 })
        ));
        remote.stop();
        assert!(!remote.listening())
    }
}
