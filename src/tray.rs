use super::*;
use std::{cell::RefCell, collections::VecDeque, sync::OnceLock};
use windows_sys::Win32::System::Console::GetConsoleWindow;
use windows_sys::Win32::UI::Shell::{
    NIF_ICON, NIF_MESSAGE, NIF_SHOWTIP, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_SETVERSION, NIN_SELECT,
    NOTIFYICON_VERSION_4, NOTIFYICONDATAW, Shell_NotifyIconW,
};
pub const TRAY_MSG: u32 = WM_APP + 66;
const RESTORE_KEY: i32 = 0x5D20;
const KEY_SELECT: u32 = NIN_SELECT + 1;
static TASKBAR: OnceLock<u32> = OnceLock::new();
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Action {
    Open,
    Menu,
    Register,
}
thread_local! {
    static EVENTS: RefCell<VecDeque<(HWND, Action)>> = const { RefCell::new(VecDeque::new()) };
}
// Shell callbacks may be sent directly to the window or dispatched by a
// nested Win32 loop. Keep App mutations and modal menus out of WndProc.
pub(super) fn callback(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> bool {
    let action = if msg == TRAY_MSG {
        let packed = lp as u32;
        if packed >> 16 != 1 && !(packed >> 16 == 0 && wp == 1) {
            return true;
        }
        match packed & 0xffff {
            WM_LBUTTONUP | WM_LBUTTONDBLCLK | NIN_SELECT | KEY_SELECT => Action::Open,
            WM_CONTEXTMENU | WM_RBUTTONUP => Action::Menu,
            _ => return true,
        }
    } else if msg == WM_HOTKEY && wp == RESTORE_KEY as usize {
        Action::Open
    } else if msg != 0 && TASKBAR.get() == Some(&msg) {
        Action::Register
    } else {
        return false;
    };
    EVENTS.with_borrow_mut(|q| {
        if q.len() < 12 && !q.contains(&(hwnd, action)) {
            q.push_back((hwnd, action));
        }
    });
    true
}
#[derive(Default)]
pub struct Tray {
    installed: bool,
    playing: Option<u64>,
    pending: Option<Instant>,
    balloon: HICON,
    hidden: HWND,
    owner: HWND,
    terminal: HWND,
    shortcut: bool,
}
impl Tray {
    pub fn register(&mut self, hwnd: HWND) {
        self.owner = hwnd;
        if hwnd.is_null() || cfg!(test) {
            return;
        }
        unsafe {
            TASKBAR.get_or_init(|| RegisterWindowMessageW(w!("TaskbarCreated")));
            if self.terminal.is_null() {
                self.terminal = Self::active_terminal();
            }
            let mut data = NOTIFYICONDATAW::default();
            data.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
            data.hWnd = hwnd;
            data.uID = 1;
            data.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP | NIF_SHOWTIP;
            data.uCallbackMessage = TRAY_MSG;
            data.hIcon = LoadIconW(GetModuleHandleW(null()), 1usize as _);
            if data.hIcon.is_null() {
                data.hIcon = LoadIconW(null_mut(), IDI_APPLICATION)
            }
            for (dest, src) in data
                .szTip
                .iter_mut()
                .zip("ECHO · ЛКМ — открыть · ПКМ — меню".encode_utf16())
            {
                *dest = src
            }
            self.installed = Shell_NotifyIconW(NIM_ADD, &data) != 0;
            if self.installed {
                data.Anonymous.uVersion = NOTIFYICON_VERSION_4;
                Shell_NotifyIconW(NIM_SETVERSION, &data);
            } else {
                self.restore()
            }
        }
    }
    fn active_terminal() -> HWND {
        unsafe {
            let h = GetForegroundWindow();
            if h.is_null() {
                return null_mut();
            }
            if h == GetConsoleWindow() {
                return h;
            }
            let mut cls = [0u16; 128];
            let n = GetClassNameW(h, cls.as_mut_ptr(), 128).max(0) as usize;
            if String::from_utf16_lossy(&cls[..n]) == "CASCADIA_HOSTING_WINDOW_CLASS"
                && std::env::var_os("WT_SESSION").is_some()
            {
                h
            } else {
                null_mut()
            }
        }
    }
    fn release_shortcut(&mut self) {
        if std::mem::take(&mut self.shortcut) {
            unsafe {
                UnregisterHotKey(self.owner, RESTORE_KEY);
            }
        }
    }
    fn focus(&mut self) {
        let h = if self.hidden() {
            self.hidden
        } else {
            self.terminal
        };
        if h.is_null() {
            return;
        }
        unsafe {
            if IsWindow(h) != 0 {
                ShowWindow(
                    h,
                    if IsIconic(h) != 0 {
                        SW_RESTORE
                    } else {
                        SW_SHOW
                    },
                );
                SetForegroundWindow(h);
                if IsWindowVisible(h) == 0 {
                    return;
                }
            }
        }
        self.hidden = null_mut();
        self.release_shortcut();
    }
    pub fn restore(&mut self) {
        if self.hidden() {
            self.focus();
        }
    }
    pub fn hide(&mut self, a: &mut App) {
        if !self.installed {
            a.set_status("Значок трея недоступен");
            return;
        }
        if !self.hidden.is_null() {
            self.restore();
            return;
        }
        unsafe {
            let h = Self::active_terminal();
            if h.is_null() {
                a.set_status("Нажми 0 в активном окне терминала");
                return;
            }
            self.terminal = h;
            self.shortcut = RegisterHotKey(
                self.owner,
                RESTORE_KEY,
                MOD_CONTROL | MOD_ALT | MOD_NOREPEAT,
                VK_0 as u32,
            ) != 0;
            ShowWindow(h, SW_HIDE);
            if IsWindowVisible(h) == 0 {
                self.hidden = h
            } else {
                self.release_shortcut();
            }
        }
    }
    pub fn hidden(&self) -> bool {
        !self.hidden.is_null()
    }
    pub fn drain(&mut self, a: &mut App) {
        while let Some(action) = EVENTS.with_borrow_mut(|q| {
            let i = q.iter().position(|(hwnd, _)| *hwnd == self.owner)?;
            q.remove(i).map(|(_, action)| action)
        }) {
            match action {
                Action::Register => self.register(self.owner),
                Action::Open => self.focus(),
                Action::Menu => self.popup(a),
            }
        }
    }
    fn popup(&mut self, a: &mut App) {
        unsafe {
            let menu = CreatePopupMenu();
            if menu.is_null() {
                self.restore();
                return;
            }
            let items = [
                (1, "Открыть ECHO"),
                (8, "Мини-плеер"),
                (2, "Пауза / Продолжить"),
                (3, "Предыдущая"),
                (4, "Следующая"),
                (5, "Визуализации"),
                (6, "Отключить пульт"),
                (7, "Выйти из ECHO"),
            ];
            for (id, label) in items {
                let text: Vec<u16> = label.encode_utf16().chain([0]).collect();
                AppendMenuW(menu, MF_STRING, id, text.as_ptr());
            }
            let mut pt = Default::default();
            GetCursorPos(&mut pt);
            SetForegroundWindow(self.owner);
            let result = TrackPopupMenu(
                menu,
                TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_NONOTIFY,
                pt.x,
                pt.y,
                0,
                self.owner,
                null(),
            );
            DestroyMenu(menu);
            PostMessageW(self.owner, WM_NULL, 0, 0);
            match result {
                1 => self.focus(),
                8 => a.studio.mini = true,
                2 => a.toggle_pause(),
                3 => a.previous_song(),
                4 => a.next_track(),
                5 => a.media.show = true,
                6 => a.remote.stop(),
                7 => a.should_quit = true,
                _ => {}
            }
        }
    }
    fn clear_art(&mut self) {
        if !self.balloon.is_null() {
            unsafe {
                DestroyIcon(self.balloon);
            }
            self.balloon = null_mut();
        }
    }
    pub fn notify(&mut self, app: &App) {
        use windows_sys::Win32::UI::Shell::{
            NIF_INFO, NIIF_INFO, NIIF_LARGE_ICON, NIIF_NOSOUND, NIIF_RESPECT_QUIET_TIME, NIIF_USER,
            NIM_MODIFY,
        };
        if app.snapshot.state != TransportState::Playing {
            return;
        }
        let Some(id) = app.snapshot.track_id else {
            return;
        };
        if self.playing != Some(id) {
            self.playing = Some(id);
            self.pending = Some(Instant::now())
        }
        if !self.installed || app.fusion.plus.gaming || !app.fusion.settings.notifications {
            self.pending = None;
            return;
        }
        let Some(when) = self.pending else { return };
        let Some(track) = app.current_track().filter(|t| t.id == id) else {
            return;
        };
        let picture = app.cover.texture.track_id == id;
        if when.elapsed() < Duration::from_millis(if picture { 350 } else { 1800 }) {
            return;
        }
        self.pending = None;
        self.clear_art();
        let mut d = NOTIFYICONDATAW::default();
        d.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
        d.hWnd = self.owner;
        d.uID = 1;
        d.uFlags = NIF_INFO;
        for (x, u) in d
            .szInfoTitle
            .iter_mut()
            .take(63)
            .zip(track.title.encode_utf16())
        {
            *x = u
        }
        let artist = if track.artist.is_empty() {
            "ECHO"
        } else {
            &track.artist
        };
        for (x, u) in d.szInfo.iter_mut().take(255).zip(artist.encode_utf16()) {
            *x = u
        }
        if picture {
            let mut raw = app
                .cover
                .texture
                .raster(48, 48, crate::core::types::CoverMode::StaticGlow, 0.)
                .into_raw();
            for px in raw.chunks_exact_mut(4) {
                px.swap(0, 2)
            }
            let mask = [0u8; 48 * 6];
            self.balloon =
                unsafe { CreateIcon(null_mut(), 48, 48, 1, 32, mask.as_ptr(), raw.as_ptr()) };
        }
        d.hBalloonIcon = self.balloon;
        d.dwInfoFlags = NIIF_NOSOUND
            | NIIF_RESPECT_QUIET_TIME
            | if self.balloon.is_null() {
                NIIF_INFO
            } else {
                NIIF_USER | NIIF_LARGE_ICON
            };
        unsafe {
            Shell_NotifyIconW(NIM_MODIFY, &d);
        }
    }
    pub fn close(&mut self) {
        self.clear_art();
        self.restore();
        self.release_shortcut();
        EVENTS.with_borrow_mut(|q| q.retain(|(h, _)| *h != self.owner));
        if self.installed {
            let mut d = NOTIFYICONDATAW::default();
            d.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
            d.hWnd = self.owner;
            d.uID = 1;
            unsafe {
                Shell_NotifyIconW(NIM_DELETE, &d);
            }
            self.installed = false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::AppConfig;

    #[test]
    fn tray_handles_direct_posted_and_v4_callbacks() {
        let (mut app, _, _) = App::for_test(AppConfig::default());
        let mut desktop = MediaSession::new();
        let owner = desktop.hwnd;
        let terminal = desktop.mini.hwnd;
        assert!(!owner.is_null() && !terminal.is_null());
        unsafe {
            for (direct, message, wp, lp) in [
                (true, TRAY_MSG, 1, WM_LBUTTONUP),
                (false, TRAY_MSG, 1, WM_LBUTTONUP),
                (true, TRAY_MSG, 0x00120034, (1 << 16) | NIN_SELECT),
                (true, TRAY_MSG, 0, (1 << 16) | KEY_SELECT),
                (false, WM_HOTKEY, RESTORE_KEY as usize, 0),
            ] {
                ShowWindow(terminal, SW_HIDE);
                desktop.tray.hidden = terminal;
                if direct {
                    SendMessageW(owner, message, wp, lp as isize);
                } else {
                    assert_ne!(PostMessageW(owner, message, wp, lp as isize), 0);
                }
                desktop.pump(&mut app);
                assert!(!desktop.tray.hidden());
                assert_ne!(IsWindowVisible(terminal), 0);
                assert!(!app.studio.mini);
            }
            for (wp, lp) in [(1, WM_RBUTTONUP), (0x220033, (1 << 16) | WM_CONTEXTMENU)] {
                SendMessageW(owner, TRAY_MSG, wp, lp as isize);
                let action = EVENTS.with_borrow_mut(|q| q.pop_front());
                assert_eq!(action, Some((owner, Action::Menu)));
            }
            SendMessageW(owner, TRAY_MSG, 1, WM_MOUSEMOVE as isize);
            assert!(EVENTS.with_borrow(|q| q.is_empty()));
        }
    }
}
