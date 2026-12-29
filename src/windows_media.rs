// All HWND and apartment operations stay on the main thread. The audio device is
// independent of Windows' transport controls, as are the six hotkey bindings.
use crate::{
    app::App,
    core::types::TransportState,
    media::{Command, Origin},
    scenes::Show,
};
use std::{
    ptr::{null, null_mut},
    sync::mpsc::{self, Receiver},
    time::{Duration, Instant},
};
use windows::{
    Foundation::TypedEventHandler,
    Media::{
        MediaPlaybackStatus as Status, MediaPlaybackType, SystemMediaTransportControls as Controls,
        SystemMediaTransportControlsButton as Button,
        SystemMediaTransportControlsButtonPressedEventArgs as Pressed,
    },
    Win32::System::WinRT::{
        ISystemMediaTransportControlsInterop, RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize,
    },
    core::{HSTRING, Result, factory},
};
use windows_sys::{
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM},
        Graphics::Gdi::*,
        System::{LibraryLoader::GetModuleHandleW, SystemServices::*},
        UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
    core::w,
};

#[path = "mini.rs"]
mod mini;
#[path = "tray.rs"]
mod tray;
const MEDIA_MSG: u32 = WM_APP + 47;
const KEY_BASE: i32 = 0x5D10;
const KEYS: [(u16, Command); 6] = [
    (VK_MEDIA_NEXT_TRACK, Command::Next),
    (VK_MEDIA_PREV_TRACK, Command::Previous),
    (VK_MEDIA_PLAY_PAUSE, Command::Toggle),
    (VK_NEXT, Command::Next),
    (VK_PRIOR, Command::Previous),
    (VK_HOME, Command::Toggle),
];

fn app_command(id: u32) -> Option<Command> {
    Some(match id {
        APPCOMMAND_MEDIA_NEXTTRACK => Command::Next,
        APPCOMMAND_MEDIA_PREVIOUSTRACK => Command::Previous,
        APPCOMMAND_MEDIA_PLAY_PAUSE => Command::Toggle,
        APPCOMMAND_MEDIA_PLAY => Command::Play,
        APPCOMMAND_MEDIA_PAUSE => Command::Pause,
        _ => return None,
    })
}

unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        if tray::callback(hwnd, msg, wp, lp) {
            return 0;
        }
        if msg == WM_CLOSE {
            ShowWindow(hwnd, SW_HIDE);
            return 0;
        }
        if msg == WM_APPCOMMAND {
            let code = ((lp as u32) >> 16) & 0xfff;
            if app_command(code).is_some() {
                PostMessageW(hwnd, MEDIA_MSG, code as usize, 0);
                return 1;
            }
        }
        DefWindowProcW(hwnd, msg, wp, lp)
    }
}

fn create_window() -> HWND {
    unsafe {
        let instance = GetModuleHandleW(null());
        let class = w!("MusicYandex.ReactivePlayer");
        let desc = WNDCLASSW {
            lpfnWndProc: Some(wnd_proc),
            hInstance: instance,
            hIcon: LoadIconW(instance, 1usize as *const u16),
            lpszClassName: class,
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            ..Default::default()
        };
        RegisterClassW(&desc);
        // GetForWindow needs a top-level HWND owned by this process. Windows
        // Terminal's console window belongs to a different process.
        CreateWindowExW(
            WS_EX_APPWINDOW,
            class,
            w!("ECHO"),
            WS_POPUP,
            0,
            0,
            1,
            1,
            null_mut(),
            null_mut(),
            instance,
            null(),
        )
    }
}

struct Transport {
    controls: Controls,
    subscription: i64,
    buttons: Receiver<Command>,
}
impl Transport {
    fn connect(hwnd: HWND) -> Result<Self> {
        let interop = factory::<Controls, ISystemMediaTransportControlsInterop>()?;
        let controls: Controls =
            unsafe { interop.GetForWindow(windows::Win32::Foundation::HWND(hwnd))? };
        controls.SetIsPlayEnabled(true)?;
        controls.SetIsPauseEnabled(true)?;
        controls.SetIsPreviousEnabled(true)?;
        controls.SetIsNextEnabled(true)?;
        let (tx, buttons) = mpsc::channel();
        let subscription = controls.ButtonPressed(&TypedEventHandler::<Controls, Pressed>::new(
            move |_, args| {
                if let Some(args) = args.as_ref() {
                    let command = match args.Button()? {
                        Button::Play => Command::Play,
                        Button::Pause => Command::Pause,
                        Button::Next => Command::Next,
                        Button::Previous => Command::Previous,
                        _ => return Ok(()),
                    };
                    let _ = tx.send(command);
                }
                Ok(())
            },
        ))?;
        Ok(Self {
            controls,
            subscription,
            buttons,
        })
    }
    fn publish(&self, state: TransportState, artist: &str, title: &str) -> Result<()> {
        self.controls.SetIsEnabled(true)?;
        let info = self.controls.DisplayUpdater()?;
        info.SetType(MediaPlaybackType::Music)?;
        let properties = info.MusicProperties()?;
        properties.SetArtist(&HSTRING::from(artist))?;
        properties.SetTitle(&HSTRING::from(title))?;
        info.Update()?;
        self.controls.SetPlaybackStatus(match state {
            TransportState::Playing => Status::Playing,
            TransportState::Paused => Status::Paused,
            TransportState::Buffering => Status::Changing,
            TransportState::Stopped => Status::Stopped,
        })
    }
}
impl Drop for Transport {
    fn drop(&mut self) {
        let _ = self.controls.RemoveButtonPressed(self.subscription);
        let _ = self.controls.SetPlaybackStatus(Status::Stopped);
        let _ = self.controls.SetIsEnabled(false);
    }
}

pub struct MediaSession {
    tray: tray::Tray,
    hwnd: HWND,
    initialized: bool,
    transport: Option<Transport>,
    error: Option<String>,
    previous: Option<(TransportState, String, String)>,
    bound: [bool; 6],
    pressed: [bool; 3],
    enabled: bool,
    show: Option<Show>,
    mini: mini::Mini,
    hint: Instant,
}

impl MediaSession {
    pub fn new() -> Self {
        let initialized = unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.is_ok();
        let hwnd = create_window();
        let mut tray = tray::Tray::default();
        tray.register(hwnd);
        Self {
            tray,
            hwnd,
            mini: mini::Mini::new(),
            initialized,
            transport: None,
            error: None,
            previous: None,
            bound: [false; 6],
            pressed: [false; 3],
            enabled: false,
            show: None,
            hint: Instant::now(),
        }
    }
    fn bind(&mut self, enabled: bool) {
        if self.enabled == enabled {
            return;
        }
        self.enabled = enabled;
        for (i, (vk, _)) in KEYS.iter().enumerate() {
            let id = KEY_BASE + i as i32;
            if enabled {
                let mods = MOD_NOREPEAT | if i < 3 { 0 } else { MOD_CONTROL | MOD_ALT };
                self.bound[i] = unsafe { RegisterHotKey(null_mut(), id, mods, *vk as u32) } != 0;
            } else if self.bound[i] {
                unsafe {
                    UnregisterHotKey(null_mut(), id);
                }
                self.bound[i] = false;
            }
        }
        self.pressed = [false; 3];
    }
    fn refresh(&mut self, app: &mut App) {
        let state = app.snapshot.state;
        let active = state != TransportState::Stopped;
        let enable = active && !app.media.disabled;
        let changed = self.enabled != enable;
        self.bind(enable);
        let (artist, title) = app
            .current_track()
            .map(|t| (t.artist.as_str(), t.title.as_str()))
            .unwrap_or(("", "ECHO"));
        if !changed
            && !app.media.status.is_empty()
            && self
                .previous
                .as_ref()
                .is_some_and(|(s, a, t)| *s == state && a == artist && t == title)
        {
            return;
        }
        self.previous = Some((state, artist.to_owned(), title.to_owned()));
        self.error = None;
        if !active {
            self.transport = None;
            app.media.status = "Включи песню для проверки медиакнопок".into();
            return;
        }
        if self.hwnd.is_null() {
            self.error = Some("нет HWND".into());
        } else {
            let result = (|| -> Result<()> {
                if self.transport.is_none() {
                    self.transport = Some(Transport::connect(self.hwnd)?);
                }
                self.transport
                    .as_ref()
                    .unwrap()
                    .publish(state, artist, title)
            })();
            if let Err(e) = result {
                self.error = Some(format!("{:08X}", e.code().0));
                self.transport = None;
            }
        }
        let state = self.error.as_deref().unwrap_or("OK");
        let keys = if self.enabled {
            format!(
                "медиа {}/3 · запасные {}/3",
                self.bound[..3].iter().filter(|v| **v).count(),
                self.bound[3..].iter().filter(|v| **v).count()
            )
        } else {
            "горячие клавиши выкл".to_owned()
        };
        app.media.status = format!("SMTC {state} · {keys}");
    }
    fn toggle(&mut self, app: &mut App) {
        if self.hwnd.is_null() {
            app.set_status("Не удалось создать окно визуализатора");
            return;
        }
        unsafe {
            if IsWindowVisible(self.hwnd) != 0 {
                ShowWindow(self.hwnd, SW_HIDE);
                return;
            }
            let mon = MonitorFromWindow(GetForegroundWindow(), MONITOR_DEFAULTTONEAREST);
            let mut info = MONITORINFO {
                cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            if GetMonitorInfoW(mon, &mut info) == 0 {
                return;
            }
            let r = info.rcMonitor;
            SetWindowPos(
                self.hwnd,
                HWND_TOP,
                r.left,
                r.top,
                r.right - r.left,
                r.bottom - r.top,
                SWP_SHOWWINDOW,
            );
            SetForegroundWindow(self.hwnd);
            self.show.get_or_insert_with(Show::new);
            self.hint = Instant::now();
        }
    }
    fn show_key(&mut self, app: &mut App, key: u16) {
        let Some(show) = self.show.as_mut() else {
            return;
        };
        match key {
            VK_ESCAPE | VK_X => unsafe {
                ShowWindow(self.hwnd, SW_HIDE);
            },
            VK_LEFT => show.step(-1),
            VK_RIGHT | VK_E => show.step(1),
            VK_0 => show.choose(9),
            VK_V => show.choose(19),
            VK_C => show.choose(24),
            VK_G => show.choose(25),
            VK_B => show.choose(26),
            VK_O => show.choose(27),
            VK_S => show.choose(28),
            VK_A => show.choose(29),
            VK_F => show.choose(30),
            VK_1..=VK_9 => show.choose((key - VK_1) as usize),
            VK_K => {
                app.studio.opts.karaoke ^= true;
                app.studio.save();
            }
            VK_PRIOR if show.lyrics_screen() => app.scroll_lyrics(-5),
            VK_NEXT if show.lyrics_screen() => app.scroll_lyrics(5),
            VK_R => show.auto = !show.auto,
            VK_UP | VK_OEM_PLUS | VK_ADD => app.adjust_volume(0.05),
            VK_DOWN | VK_OEM_MINUS | VK_SUBTRACT => app.adjust_volume(-0.05),
            VK_SPACE => app.toggle_pause(),
            VK_N => app.next_track(),
            VK_P => app.previous_song(),
            VK_L => app.toggle_playing_rating(true),
            VK_D => app.toggle_playing_rating(false),
            _ => return,
        }
        self.hint = Instant::now();
    }
    fn pump(&mut self, app: &mut App) {
        let mut msg = MSG::default();
        unsafe {
            while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
                if self.mini.handle(app, &msg) {
                    continue;
                }
                if msg.message == WM_HOTKEY
                    && msg.hwnd.is_null()
                    && let Some(&(vk, command)) =
                        KEYS.get(msg.wParam.wrapping_sub(KEY_BASE as usize))
                    && self.enabled
                    && (msg.lParam as u32 >> 16) == vk as u32
                {
                    app.media_command(command, Origin::Hotkey);
                    continue;
                }
                if !self.hwnd.is_null() && msg.hwnd == self.hwnd {
                    match msg.message {
                        MEDIA_MSG => {
                            if let Some(cmd) = app_command(msg.wParam as u32) {
                                app.media_command(cmd, Origin::Window);
                            }
                            continue;
                        }
                        WM_KEYDOWN => {
                            let key = msg.wParam as u16;
                            if msg.lParam & (1 << 30) == 0 || matches!(key, VK_UP | VK_DOWN) {
                                self.show_key(app, key);
                            }
                            continue;
                        }
                        WM_LBUTTONDOWN => {
                            self.show_key(app, VK_RIGHT);
                            continue;
                        }
                        WM_RBUTTONDOWN => {
                            self.show_key(app, VK_ESCAPE);
                            continue;
                        }
                        _ => {}
                    }
                }
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        self.tray.drain(app);
        self.tray.notify(app);
        if let Some(transport) = &self.transport {
            while let Ok(cmd) = transport.buttons.try_recv() {
                app.media_command(cmd, Origin::System);
            }
        }
        // Some keyboards reserve a media VK. Only check the three dedicated
        // transport buttons if their registration failed, never general typing.
        if self.enabled {
            for (i, &(vk, cmd)) in KEYS[..3].iter().enumerate() {
                if self.bound[i] {
                    continue;
                }
                let down = unsafe { GetAsyncKeyState(vk as i32) } < 0;
                if down && !self.pressed[i] {
                    app.media_command(cmd, Origin::Fallback);
                }
                self.pressed[i] = down;
            }
        }
    }
    pub fn tick(&mut self, app: &mut App, dt: f32) {
        self.refresh(app);
        if let Some(scene) = app.media.scene.take() {
            if self.hwnd.is_null() || unsafe { IsWindowVisible(self.hwnd) == 0 } {
                self.toggle(app)
            }
            if let Some(show) = self.show.as_mut() {
                show.choose(scene);
                show.auto = false;
                self.hint = Instant::now()
            }
        } else if std::mem::take(&mut app.media.show) {
            self.toggle(app);
        }
        if std::mem::take(&mut app.studio.mini) {
            self.mini.toggle(app)
        }
        self.pump(app);
        if std::mem::take(&mut app.remote.minimize) {
            self.tray.hide(app)
        }
        app.remote.hidden = self.tray.hidden();
        self.mini.tick(app);
        if !self.hwnd.is_null()
            && unsafe { IsWindowVisible(self.hwnd) != 0 && IsIconic(self.hwnd) == 0 }
            && let Some(show) = self.show.as_mut()
        {
            show.quality = if app.fusion.plus.gaming {
                0
            } else {
                app.fusion.settings.visuals
            };
            show.elapsed += dt;
            if show.elapsed < [1. / 15., 1. / 23., 0.][show.quality as usize] {
                return;
            }
            let elapsed = std::mem::take(&mut show.elapsed);
            show.artwork(app);
            show.render(app.analyzer.frame(), elapsed);
            let label=(self.hint.elapsed()<Duration::from_secs(4)).then(||format!(
                "  {}   ·   ← → сцена  ·  A Ambient  V Винил  F Текст  K строки  ·  R авто {}  ·  N / P   ·   ↑ ↓ {}%   ·   Esc назад  ",
                show.name(),if show.auto{"вкл"}else{"выкл"},(app.config.volume*100.0).round()));
            blit(self.hwnd, show, label.as_deref(), app);
        }
    }
}

fn blit(hwnd: HWND, show: &Show, label: Option<&str>, app: &App) {
    use crate::scenes::{HEIGHT, WIDTH};
    let (w, h) = (WIDTH as i32, HEIGHT as i32);
    let mut bmi = BITMAPINFO::default();
    bmi.bmiHeader = BITMAPINFOHEADER {
        biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
        biWidth: w,
        biHeight: -h,
        biPlanes: 1,
        biBitCount: 32,
        biCompression: BI_RGB,
        ..Default::default()
    };
    unsafe {
        let mut rect = RECT::default();
        if GetClientRect(hwnd, &mut rect) == 0 {
            return;
        }
        let dc = GetDC(hwnd);
        if dc.is_null() {
            return;
        }
        SetStretchBltMode(dc, HALFTONE);
        SetBrushOrgEx(dc, 0, 0, null_mut());
        StretchDIBits(
            dc,
            0,
            0,
            rect.right,
            rect.bottom,
            0,
            0,
            w,
            h,
            show.pixels.as_ptr().cast(),
            &bmi,
            DIB_RGB_COLORS,
            SRCCOPY,
        );
        if let Some(text) = label {
            let s: Vec<u16> = text.encode_utf16().collect();
            let size = (rect.bottom / 38).clamp(16, 36);
            let font = CreateFontW(-size, 0, 0, 0, 500, 0, 0, 0, 1, 0, 0, 5, 0, w!("Segoe UI"));
            let old = SelectObject(dc, font);
            SetBkColor(dc, 0x1e130e);
            SetTextColor(dc, 0xfbfafa);
            TextOutW(dc, size, size, s.as_ptr(), s.len() as i32);
            SelectObject(dc, old);
            DeleteObject(font);
        }
        if show.lyrics_screen() {
            mini::lyrics_screen(dc, rect, app)
        } else {
            mini::karaoke(dc, rect, app, show.cinema());
        }
        ReleaseDC(hwnd, dc);
    }
}
impl Drop for MediaSession {
    fn drop(&mut self) {
        self.tray.close();
        self.bind(false);
        self.transport = None;
        unsafe {
            if !self.hwnd.is_null() {
                DestroyWindow(self.hwnd);
            }
            if self.initialized {
                RoUninitialize();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{config::AppConfig, core::types::AudioCommand};
    #[test]
    fn native_message_queue_and_show() {
        let (mut app, audio, _) = App::for_test(AppConfig::default());
        let mut desktop = MediaSession::new();
        assert!(!desktop.hwnd.is_null());
        app.snapshot.state = TransportState::Playing;
        desktop.refresh(&mut app);
        println!("{}", app.media.status);
        let id = unsafe { windows_sys::Win32::System::Threading::GetCurrentThreadId() };
        let result = unsafe {
            PostThreadMessageW(
                id,
                WM_HOTKEY,
                (KEY_BASE + 5) as usize,
                ((VK_HOME as isize) << 16) | 3,
            )
        };
        assert_ne!(result, 0);
        desktop.pump(&mut app);
        assert!(matches!(
            audio.try_recv(),
            Ok(AudioCommand::SetPaused(true))
        ));
        app.studio.mini = true;
        desktop.tick(&mut app, 0.03);
        assert!(unsafe { IsWindowVisible(desktop.mini.hwnd) } != 0);
        let msg = MSG {
            hwnd: desktop.mini.hwnd,
            message: WM_LBUTTONDOWN,
            lParam: (73 << 16) | 182,
            ..Default::default()
        };
        desktop.mini.handle(&mut app, &msg);
        assert!(matches!(
            audio.try_recv(),
            Ok(AudioCommand::SetPaused(true))
        ));
        desktop.mini.toggle(&mut app);
        app.studio.opts.karaoke = true;
        app.lyrics = crate::core::lyrics::LyricsState::Synced {
            lines: crate::core::lyrics::parse_lrc("[00:00.00]First\n[00:02.00]Next"),
            source: "Test".into(),
        };
        desktop.toggle(&mut app);
        assert_ne!(unsafe { IsWindowVisible(desktop.hwnd) }, 0);
        desktop.tick(&mut app, 0.033);
        desktop.show_key(&mut app, VK_RIGHT);
        assert_eq!(desktop.show.as_ref().unwrap().name(), "Гипертоннель");
        desktop.show_key(&mut app, VK_ESCAPE);
        assert_eq!(unsafe { IsWindowVisible(desktop.hwnd) }, 0);
        app.snapshot.state = TransportState::Stopped;
        desktop.refresh(&mut app);
        assert_eq!(desktop.bound, [false; 6]);
    }
}
