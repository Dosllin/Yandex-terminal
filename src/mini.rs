use super::*;
use crate::core::{art::linear_to_rgb, lyrics::LyricsState};
const WIDTH: i32 = 420;
const HEIGHT: i32 = 128;
fn color(app: &App) -> u32 {
    let ratatui::style::Color::Rgb(r, g, b) = crate::ui::studio::accent(app) else {
        return 0x37dbff;
    };
    r as u32 | (g as u32) << 8 | (b as u32) << 16
}
fn fill(dc: HDC, r: RECT, c: u32) {
    unsafe {
        let brush = CreateSolidBrush(c);
        FillRect(dc, &r, brush);
        DeleteObject(brush);
    }
}
fn rect(x: i32, y: i32, w: i32, h: i32) -> RECT {
    RECT {
        left: x,
        top: y,
        right: x + w,
        bottom: y + h,
    }
}
fn label(dc: HDC, r: RECT, s: &str, size: i32, c: u32, center: bool) {
    let txt: Vec<u16> = s.encode_utf16().collect();
    if txt.is_empty() {
        return;
    }
    unsafe {
        let font = CreateFontW(
            -size,
            0,
            0,
            0,
            if size >= 18 { 600 } else { 400 },
            0,
            0,
            0,
            1,
            0,
            0,
            5,
            0,
            w!("Segoe UI"),
        );
        let old = SelectObject(dc, font);
        SetBkMode(dc, TRANSPARENT as i32);
        SetTextColor(dc, c);
        let mut area = r;
        DrawTextW(
            dc,
            txt.as_ptr(),
            txt.len() as i32,
            &mut area,
            DT_NOPREFIX
                | DT_SINGLELINE
                | DT_END_ELLIPSIS
                | DT_VCENTER
                | if center { DT_CENTER } else { DT_LEFT },
        );
        SelectObject(dc, old);
        DeleteObject(font);
    }
}
pub struct Mini {
    pub hwnd: HWND,
    updated: Instant,
    art: Vec<u32>,
    rev: Option<u64>,
    placed: bool,
}
impl Mini {
    pub fn new() -> Self {
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
                w!("MusicYandex.ReactivePlayer"),
                w!("ECHO · Mini"),
                WS_POPUP,
                0,
                0,
                WIDTH,
                HEIGHT,
                null_mut(),
                null_mut(),
                GetModuleHandleW(null()),
                null(),
            )
        };
        Self {
            hwnd,
            updated: Instant::now(),
            art: Vec::new(),
            rev: None,
            placed: false,
        }
    }
    pub fn toggle(&mut self, a: &mut App) {
        if self.hwnd.is_null() {
            a.set_status("Не удалось открыть мини-плеер");
            return;
        }
        unsafe {
            if IsWindowVisible(self.hwnd) != 0 {
                ShowWindow(self.hwnd, SW_HIDE);
                return;
            }
            let mut info = MONITORINFO {
                cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            GetMonitorInfoW(
                MonitorFromWindow(GetForegroundWindow(), MONITOR_DEFAULTTONEAREST),
                &mut info,
            );
            let r = info.rcWork;
            SetWindowPos(
                self.hwnd,
                HWND_TOPMOST,
                (r.right - WIDTH - 24).max(r.left),
                (r.bottom - HEIGHT - 24).max(r.top),
                WIDTH,
                HEIGHT,
                SWP_SHOWWINDOW | SWP_NOACTIVATE | if self.placed { SWP_NOMOVE } else { 0 },
            );
            self.placed = true;
        }
        self.paint(a);
    }
    pub fn handle(&mut self, a: &mut App, m: &MSG) -> bool {
        if self.hwnd.is_null() || m.hwnd != self.hwnd {
            return false;
        }
        unsafe {
            match m.message {
                MEDIA_MSG => {
                    if let Some(cmd) = app_command(m.wParam as u32) {
                        a.media_command(cmd, Origin::Window)
                    }
                }
                WM_LBUTTONDOWN => {
                    let x = m.lParam as i16 as i32;
                    let y = (m.lParam >> 16) as i16 as i32;
                    if x >= 384 && y < 36 {
                        ShowWindow(self.hwnd, SW_HIDE);
                    } else if (110..=406).contains(&x) && y >= 102 {
                        if let Some(ms) = a.snapshot.duration_ms {
                            a.seek_to_ms(ms * (x - 110) as u64 / 296)
                        }
                    } else if (66..102).contains(&y) && x >= 110 {
                        match (x - 110) / 55 {
                            0 => a.previous_song(),
                            1 => a.toggle_pause(),
                            2 => a.next_track(),
                            3 if a.playing_yandex_id().is_some() => a.toggle_playing_rating(true),
                            4 if a.playing_yandex_id().is_some() => a.toggle_playing_rating(false),
                            _ => {}
                        }
                    } else {
                        SendMessageW(
                            self.hwnd,
                            WM_NCLBUTTONDOWN,
                            HTCAPTION as usize,
                            m.pt.x as u16 as isize | ((m.pt.y as u16 as isize) << 16),
                        );
                    }
                }
                WM_MOUSEWHEEL => a.adjust_volume(if (m.wParam >> 16) as i16 > 0 {
                    0.05
                } else {
                    -0.05
                }),
                WM_KEYDOWN => match m.wParam as u16 {
                    VK_M if GetKeyState(VK_SHIFT as i32) < 0 => {
                        ShowWindow(self.hwnd, SW_HIDE);
                    }
                    VK_ESCAPE => {
                        ShowWindow(self.hwnd, SW_HIDE);
                    }
                    VK_UP | VK_OEM_PLUS | VK_ADD => a.adjust_volume(0.05),
                    VK_DOWN | VK_OEM_MINUS | VK_SUBTRACT => a.adjust_volume(-0.05),
                    VK_SPACE => a.toggle_pause(),
                    VK_N => a.next_track(),
                    VK_P => a.previous_song(),
                    VK_L => a.toggle_playing_rating(true),
                    VK_D => a.toggle_playing_rating(false),
                    _ => return false,
                },
                _ => return false,
            }
        }
        self.paint(a);
        true
    }
    pub fn tick(&mut self, a: &App) {
        if !self.hwnd.is_null()
            && unsafe { IsWindowVisible(self.hwnd) } != 0
            && self.updated.elapsed() >= Duration::from_millis(150)
        {
            self.paint(a)
        }
    }
    fn paint(&mut self, a: &App) {
        self.updated = Instant::now();
        let ac = color(a);
        unsafe {
            let screen = GetDC(self.hwnd);
            if screen.is_null() {
                return;
            }
            let dc = CreateCompatibleDC(screen);
            let bitmap = CreateCompatibleBitmap(screen, WIDTH, HEIGHT);
            let old = SelectObject(dc, bitmap);
            fill(dc, rect(0, 0, WIDTH, HEIGHT), 0x191410);
            fill(dc, rect(0, 0, 3, HEIGHT), ac);
            if self.rev != Some(a.cover.revision) {
                self.art = a
                    .cover
                    .texture
                    .pixels
                    .iter()
                    .map(|&v| {
                        let c = linear_to_rgb(v);
                        (c.r as u32) << 16 | (c.g as u32) << 8 | c.b as u32
                    })
                    .collect();
                self.rev = Some(a.cover.revision);
            }
            let side = a.cover.texture.size as i32;
            let mut bmi = BITMAPINFO::default();
            bmi.bmiHeader = BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: side,
                biHeight: -side,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..Default::default()
            };
            SetStretchBltMode(dc, HALFTONE);
            StretchDIBits(
                dc,
                14,
                14,
                84,
                84,
                0,
                0,
                side,
                side,
                self.art.as_ptr().cast(),
                &bmi,
                DIB_RGB_COLORS,
                SRCCOPY,
            );
            let (name, artist) = a
                .current_track()
                .map(|t| (t.title.as_str(), t.artist.as_str()))
                .unwrap_or(("ECHO", "Выбери трек в терминале"));
            label(dc, rect(112, 8, 267, 30), name, 19, 0xffffff, false);
            label(dc, rect(112, 36, 284, 24), artist, 16, 0xc0b4a9, false);
            label(dc, rect(383, 2, 34, 32), "×", 21, 0xc0b4a9, true);
            label(
                dc,
                rect(12, 99, 88, 22),
                &format!("VOL  {:.0}%", a.config.volume * 100.),
                12,
                ac,
                true,
            );
            let status = a.playing_rating_label();
            let pause = if a.snapshot.state == TransportState::Playing {
                "Ⅱ"
            } else {
                "▶"
            };
            for (i, s) in ["|◀", pause, "▶|", "♥", "−"].into_iter().enumerate() {
                let x = 112 + i as i32 * 55;
                let active = i == 1
                    || i == 3 && status.starts_with('♥')
                    || i == 4 && status.starts_with('−');
                fill(dc, rect(x, 66, 47, 32), if active { ac } else { 0x302721 });
                label(
                    dc,
                    rect(x, 66, 47, 32),
                    s,
                    19,
                    if active {
                        0x171210
                    } else if i > 2 && status.is_empty() {
                        0x685e59
                    } else {
                        0xffffff
                    },
                    true,
                );
            }
            let fill_width = 296.
                * (a.snapshot.position_ms as f32
                    / a.snapshot.duration_ms.unwrap_or(1).max(1) as f32)
                    .min(1.);
            fill(dc, rect(110, 109, 296, 4), 0x473d35);
            if a.snapshot.duration_ms.is_some() {
                fill(dc, rect(110, 109, fill_width as i32, 4), ac);
            }
            BitBlt(screen, 0, 0, WIDTH, HEIGHT, dc, 0, 0, SRCCOPY);
            SelectObject(dc, old);
            DeleteObject(bitmap);
            DeleteDC(dc);
            ReleaseDC(self.hwnd, screen);
        }
    }
}
impl Drop for Mini {
    fn drop(&mut self) {
        if !self.hwnd.is_null() {
            unsafe {
                DestroyWindow(self.hwnd);
            }
        }
    }
}
pub fn karaoke(dc: HDC, r: RECT, a: &App, cinema: bool) {
    if !a.studio.opts.karaoke && !cinema {
        return;
    }
    let (line, next) = match &a.lyrics {
        LyricsState::Synced { lines, .. } => {
            let i = a.lyrics.active_synced_index(a.snapshot.position_ms);
            let at = |n: usize| lines.get(n).map(|s| s.text.as_str()).unwrap_or("");
            (i.map(at).unwrap_or("♪"), at(i.map_or(0, |v| v + 1)))
        }
        LyricsState::Loading { .. } => ("Загрузка текста…", ""),
        LyricsState::Instrumental => ("Инструментальная композиция", ""),
        _ => ("Нет синхронизированного текста", "K  ·  Скрыть"),
    };
    let h = (r.bottom / 19).clamp(22, 76);
    let y = r.bottom - h * 4;
    let w = r.right * 9 / 10;
    let x = (r.right - w) / 2;
    let size = (w as f32 / (line.chars().count().max(1) as f32 * 0.60))
        .min(h as f32)
        .max(18.) as i32;
    for (text, top, sz, fg) in [
        (line, y, size, 0xffffff),
        (next, y + h * 4 / 3, h * 2 / 3, color(a)),
    ] {
        for (dx, dy) in [(-2, 0), (2, 0), (0, 2), (0, -2), (3, 3)] {
            label(
                dc,
                rect(x + dx, top + dy, w, h * 5 / 4),
                text,
                sz,
                0x080604,
                true,
            )
        }
        label(dc, rect(x, top, w, h * 5 / 4), text, sz, fg, true);
    }
}

// Dedicated karaoke view. Keep the centre line fixed when the playback position changes.
pub fn lyrics_screen(dc: HDC, r: RECT, a: &App) {
    let h = r.bottom.max(1);
    let w = r.right.max(1);
    let margin = (w / 12).max(4);
    let width = (w - 2 * margin).max(1);
    let base = (h / 16).clamp(16, 70);
    let draw = |s: &str, slot: i32, active: bool| {
        let top = h / 2 + slot * h / 9 - base * 2 / 3;
        let fit = (width as f32 / (s.chars().count().max(1) as f32 * 0.57)) as i32;
        let size = fit.min(if active { base } else { base * 2 / 3 }).max(12);
        let fg = if active {
            color(a)
        } else if slot.abs() == 1 {
            0xf4eee8
        } else {
            0x9f978e
        };
        label(
            dc,
            rect(margin + 1, top + 2, width, base * 4 / 3),
            s,
            size,
            0x101010,
            true,
        );
        label(
            dc,
            rect(margin, top, width, base * 4 / 3),
            s,
            size,
            fg,
            true,
        )
    };
    if let Some(t) = a.current_track() {
        label(
            dc,
            rect(margin, h / 12, width, base),
            &format!("{}   /   {}", t.artist, t.title),
            (base / 2).max(14),
            0xffffff,
            true,
        )
    }
    match &a.lyrics {
        LyricsState::Synced { lines, .. } if !lines.is_empty() => {
            let cursor = a
                .lyrics
                .active_synced_index(a.snapshot.position_ms)
                .map_or(-1, |i| i as i32);
            if cursor < 0 {
                draw("♪", 0, true)
            }
            for slot in -3..=3 {
                let i = cursor + slot;
                if i >= 0
                    && let Some(s) = lines.get(i as usize)
                {
                    draw(
                        if s.text.trim().is_empty() {
                            "♪"
                        } else {
                            &s.text
                        },
                        slot,
                        slot == 0,
                    )
                }
            }
        }
        LyricsState::Plain { lines, .. } if !lines.is_empty() => {
            for (slot, text) in lines.iter().skip(a.lyrics_scroll).take(7).enumerate() {
                draw(text, slot as i32 - 3, false)
            }
            label(
                dc,
                rect(margin, h * 9 / 10, width, base),
                "Без таймкодов   ·   PgUp / PgDn   листать",
                (base / 2).max(14),
                0xffffff,
                true,
            );
        }
        LyricsState::Instrumental => draw("Инструментальная композиция", 0, true),
        LyricsState::Loading { .. } => draw("Загрузка текста…", 0, true),
        _ => draw("Текст не найден", 0, true),
    }
    if let Some(ms) = a.snapshot.duration_ms.filter(|ms| *ms > 0) {
        let played = (a.snapshot.position_ms.min(ms) as f64 / ms as f64 * width as f64) as i32;
        fill(dc, rect(margin, h - h / 24, width, 3), 0x474440);
        fill(dc, rect(margin, h - h / 24, played, 3), color(a));
    }
}
