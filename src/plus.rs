use crate::{
    app::App,
    core::{
        audio::decode::{DecodeStep, TrackDecoder},
        types::{Playable, TrackSource, TransportState},
    },
};
use crossbeam_channel::{Receiver, bounded};
use std::time::{Duration, Instant};
const BINS: usize = 512;
#[derive(Default)]
pub struct Plus {
    pub gaming: bool,
    pub original: Option<crate::ui::appearance::Snapshot>,
    checked: Option<Instant>,
    pub updates: crate::updates::Updates,
    pub sleep_count: u16,
    pub retries: u32,
    pub diagnostics: Vec<String>,
    diagnostics_job: Option<Receiver<Vec<String>>>,
    key: Option<(u64, u64)>,
    peaks: Vec<u8>,
    scan: Option<Receiver<Vec<u8>>>,
    cancel: Option<crossbeam_channel::Sender<()>>,
    local_done: bool,
}
fn bin(pos: u64, len: u64) -> usize {
    (pos as u128 * BINS as u128 / len.max(1) as u128).min((BINS - 1) as u128) as usize
}
fn amplitude(x: f32) -> u8 {
    (x.clamp(0., 1.).sqrt() * 254.).round() as u8 + 1
}
fn scan_local(
    item: Playable,
    rate: u32,
    length: u64,
    stop: Receiver<()>,
    tx: crossbeam_channel::Sender<Vec<u8>>,
) {
    if !matches!(item.source, TrackSource::Local(_)) {
        return;
    }
    let Ok(mut decoder) = TrackDecoder::open(&item, rate, 2, None) else {
        return;
    };
    let mut peaks = vec![0; BINS];
    let mut i = 0;
    loop {
        if stop.try_recv() != Err(crossbeam_channel::TryRecvError::Empty) {
            return;
        }
        match decoder.next_block(1) {
            DecodeStep::Block(b) => {
                let idx = bin(b.start_ms, length);
                let value = b.samples[..b.valid_frames * 2]
                    .iter()
                    .fold(0.0f32, |peak, x| peak.max(x.abs()));
                peaks[idx] = peaks[idx].max(amplitude(value));
                i += 1;
                if i % 100 == 0 {
                    std::thread::sleep(Duration::from_millis(6))
                }
            }
            DecodeStep::Error(_) => return,
            DecodeStep::Eof => {
                let _ = tx.send(peaks);
                return;
            }
        }
    }
}
#[cfg(windows)]
fn full_screen() -> bool {
    use windows_sys::Win32::{
        Graphics::Gdi::*,
        UI::{
            Shell::{QUNS_RUNNING_D3D_FULL_SCREEN, SHQueryUserNotificationState},
            WindowsAndMessaging::*,
        },
    };
    unsafe {
        let hwnd = GetForegroundWindow();
        let mut pid = 0;
        if hwnd.is_null() || hwnd == GetShellWindow() {
            return false;
        }
        GetWindowThreadProcessId(hwnd, &mut pid);
        if pid == std::process::id() {
            return false;
        }
        let mut buf = [0; 160];
        let len = GetClassNameW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
        if matches!(
            String::from_utf16_lossy(&buf[..len as usize]).as_str(),
            "Progman"
                | "WorkerW"
                | "Shell_TrayWnd"
                | "CASCADIA_HOSTING_WINDOW_CLASS"
                | "ConsoleWindowClass"
        ) {
            return false;
        }
        let mut state = 0;
        if SHQueryUserNotificationState(&mut state) >= 0 && state == QUNS_RUNNING_D3D_FULL_SCREEN {
            return true;
        }
        let mut rect = Default::default();
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if GetWindowRect(hwnd, &mut rect) == 0
            || GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), &mut info) == 0
        {
            return false;
        }
        let m = info.rcMonitor;
        rect.left == m.left && rect.top == m.top && rect.right == m.right && rect.bottom == m.bottom
    }
}
#[cfg(not(windows))]
fn full_screen() -> bool {
    false
}
impl Plus {
    pub fn progress(&self, width: usize) -> String {
        let mut out = String::new();
        if self.peaks.is_empty() {
            return "─".repeat(width);
        }
        let bar = ['▁', '▂', '▃', '▄', '▅', '▆', '▇', '█'];
        for i in 0..width {
            let l = i * BINS / width;
            let r = ((i + 1) * BINS).div_ceil(width);
            let x = self.peaks[l..r].iter().copied().max().unwrap_or(0);
            out.push(if x == 0 { '─' } else { bar[x as usize / 32] })
        }
        out
    }
    pub fn diagnose(&mut self) {
        if self.diagnostics_job.is_some() {
            return;
        }
        self.diagnostics = vec!["Проверяю сеть…".into()];
        let (tx, rx) = bounded(1);
        self.diagnostics_job = Some(rx);
        std::thread::spawn(move || {
            let mut lines = vec![];
            let lan = crate::remote::interfaces();
            lines.push(format!(
                "Адрес пульта   {}",
                lan.first()
                    .map(|ip| ip.to_string())
                    .unwrap_or("нет локальной сети".into())
            ));
            let agent = ureq::Agent::config_builder()
                .max_redirects(0)
                .http_status_as_error(false)
                .timeout_global(Some(Duration::from_secs(6)))
                .build()
                .new_agent();
            for (label, url) in [
                ("Каталог", "https://api.music.yandex.net/"),
                ("Обложки", "https://avatars.yandex.net/"),
            ] {
                let now = Instant::now();
                let response = match agent.head(url).call() {
                    Ok(res) => format!(
                        "ответ HTTP {} · {} мс",
                        res.status().as_u16(),
                        now.elapsed().as_millis()
                    ),
                    Err(ureq::Error::Timeout(_)) => "нет ответа за 6 с".into(),
                    Err(_) => "сбой DNS, TLS или соединения".into(),
                };
                lines.push(format!("{label:<15}{response}"))
            }
            let _ = tx.send(lines);
        });
    }
}
impl App {
    pub fn peak_sections(&self, width: usize, played: usize, cursor: bool) -> (String, String) {
        let start = played.min(width);
        let end = (start + usize::from(cursor)).min(width);
        if self.fusion.settings.flat_progress || self.snapshot.duration_ms.is_none() {
            return ("━".repeat(start), "─".repeat(width - end));
        }
        let wave = self.fusion.plus.progress(width);
        (
            wave.chars().take(start).collect(),
            wave.chars().skip(end).collect(),
        )
    }
    pub fn plus_tick(&mut self) {
        let o = &self.fusion.settings;
        let s = &mut self.fusion.plus;
        if s.checked
            .is_none_or(|t| t.elapsed() >= Duration::from_secs(1))
        {
            s.gaming = o.game_mode == 1 || (o.game_mode == 0 && full_screen());
            s.checked = Some(Instant::now());
        }
        if let Some(rx) = &s.diagnostics_job
            && let Ok(lines) = rx.try_recv()
        {
            s.diagnostics = lines;
            s.diagnostics_job = None
        }
        let status = s.updates.tick(o.check_updates);
        let key = self
            .snapshot
            .track_id
            .zip(self.snapshot.duration_ms.filter(|d| *d > 0));
        if s.key != key {
            s.key = key;
            s.scan = None;
            s.cancel = None;
            s.local_done = false;
            s.peaks = if key.is_some() {
                vec![0; BINS]
            } else {
                Vec::new()
            };
        }
        if s.gaming || o.flat_progress {
            if s.scan.take().is_some() {
                s.cancel = None
            }
        } else if let Some((id, duration)) = key {
            if self.snapshot.state == TransportState::Playing {
                let i = bin(self.snapshot.position_ms, duration);
                let peak = self
                    .analyzer
                    .frame()
                    .wave
                    .iter()
                    .fold(0f32, |v, (l, r)| v.max(l.abs()).max(r.abs()));
                s.peaks[i] = s.peaks[i].max(amplitude(peak))
            }
            if let Some(rx) = &s.scan {
                match rx.try_recv() {
                    Ok(peaks) => {
                        s.peaks = peaks;
                        s.local_done = true;
                        s.scan = None;
                        s.cancel = None
                    }
                    Err(crossbeam_channel::TryRecvError::Disconnected) => {
                        s.local_done = true;
                        s.scan = None;
                        s.cancel = None
                    }
                    _ => {}
                }
            } else if !s.local_done
                && duration <= 3_600_000
                && self.snapshot.state == TransportState::Playing
                && let Some(t) = self.tracks_by_id.get(&id)
                && matches!(t.source, TrackSource::Local(_))
            {
                let p = Playable::from(t);
                let rate = t.sample_rate.unwrap_or(48000).clamp(8000, 192000);
                let (tx, rx) = bounded(1);
                let (cancel, stop) = bounded(1);
                s.scan = Some(rx);
                s.cancel = Some(cancel);
                std::thread::spawn(move || scan_local(p, rate, duration, stop, tx));
            }
        }
        if let Some(text) = status {
            self.set_status(text)
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn waveform_boundaries() {
        let mut p = Plus::default();
        assert_eq!(p.progress(3), "───");
        p.peaks = vec![0; BINS];
        p.peaks[bin(50, 100)] = amplitude(1.);
        assert_eq!(p.progress(4), "──█─");
        assert_eq!(bin(120, 100), BINS - 1);
        assert_eq!(p.progress(1100).chars().count(), 1100);
        assert_eq!(p.progress(0), "")
    }
    #[test]
    fn timer_counts_only_completed_songs() {
        let (mut a, _, _) = App::for_test(crate::config::AppConfig::default());
        a.fusion.sleep = Some(crate::fusion::Sleep::Tracks(3));
        assert!(!a.ends_here());
        a.count_finished_track();
        assert!(!a.ends_here());
        a.count_finished_track();
        assert!(a.ends_here());
        a.count_finished_track();
        assert!(a.ends_here())
    }
}
