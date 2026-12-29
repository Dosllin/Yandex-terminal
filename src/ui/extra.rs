use super::icons::{cells, fit_cells};
use crate::{
    app::App,
    fusion::{Sleep, State},
};
use crossterm::event::{Event, KeyCode as K, KeyEventKind, MouseButton, MouseEventKind as M};
use ratatui::{
    Frame,
    layout::{Position, Rect},
    style::{Color, Modifier, Style},
    widgets::{Block, Clear, Paragraph},
};
use std::time::{Duration, Instant};
pub(super) const GOLD: Color = Color::Rgb(255, 215, 58);
pub(super) const FG: Color = Color::Rgb(228, 232, 248);
pub(super) const DIM: Color = Color::Rgb(150, 160, 185);
pub(super) const BASE: Color = Color::Rgb(10, 11, 17);
const PINK: Color = Color::Rgb(255, 137, 190);
pub(super) fn write(f: &mut Frame, r: Rect, y: u16, text: &str, color: Color) {
    if y < r.height && r.width > 0 {
        f.render_widget(
            Paragraph::new(fit_cells(text, r.width)).style(Style::new().fg(color)),
            Rect::new(r.x, r.y + y, r.width, 1),
        )
    }
}
// Draw a terminal prompt followed by E C H O. Each row has the same width.
const WORDMARK: [&str; 5] = [
    "▀▄         ███████   ▄█████▄  ██   ██   ▄█████▄",
    "  ▀▄       ██        ██       ██   ██   ██   ██",
    "   █       ██████    ██       ███████   ██   ██",
    "  ▄▀       ██        ██       ██   ██   ██   ██",
    "▄▀   ▀▀▀   ███████   ▀█████▀  ██   ██   ▀█████▀",
];
fn draw_wordmark(f: &mut Frame, r: Rect, t: f32, accent: Color) {
    let width = cells(WORDMARK[0]);
    let left = r.width.saturating_sub(width) / 2;
    let n = (t * 108.) as usize;
    for (i, s) in WORDMARK.iter().enumerate() {
        let mut line: String = s.chars().take(n).collect();
        if n < usize::from(width) {
            line.push('▌')
        }
        write(
            f,
            Rect::new(r.x + left, r.y, r.width - left, 5),
            i as u16,
            &line,
            if i == 2 { accent } else { GOLD },
        );
    }
}
pub(super) fn splash(f: &mut Frame, a: &App) {
    let area = f.area();
    f.render_widget(Block::default().style(Style::new().bg(Color::Black)), area);
    if area.width < 48 || area.height < 14 {
        write(
            f,
            area,
            area.height / 2,
            "   >_ ECHO   /   Яндекс Музыка",
            GOLD,
        );
        return;
    }
    let t = a.fusion.intro.unwrap().elapsed().as_secs_f32();
    let w = area.width.min(63);
    let r = Rect::new((area.width - w) / 2, (area.height - 14) / 2, w, 14);
    let accent = if a.studio.opts.dynamic && a.snapshot.track_id.is_some() {
        super::studio::accent(a)
    } else {
        GOLD
    };
    draw_wordmark(f, r, t, accent);
    let session = if a.ytm.account.pending() {
        "Проверка…".to_string()
    } else {
        a.ytm.account.session.profile_label()
    };
    let device = a
        .snapshot
        .output_format
        .as_ref()
        .map(|o| {
            format!(
                "{:.1} кГц · {}",
                o.sample_rate as f32 / 1000.,
                o.device_name
            )
        })
        .unwrap_or_else(|| "Подключение…".into());
    for (i, (k, v)) in [
        ("ПРОФИЛЬ", session),
        ("АУДИО", device),
        (
            "МУЗЫКА",
            format!(
                "{} файлов · {} в очереди",
                a.tracks_by_id.len(),
                a.queue.len()
            ),
        ),
    ]
    .iter()
    .enumerate()
    {
        if t > 0.14 * i as f32 {
            write(
                f,
                r,
                7 + i as u16,
                &format!("  {k:9}  {v}"),
                if i == 0 { accent } else { FG },
            )
        }
    }
    let mut meter = String::new();
    for i in 0..r.width - 4 {
        let wave = (t * 8. + i as f32 * 0.43).sin();
        meter.push(['▁', '▂', '▃', '▄', '▅', '▆', '▇', '█'][((1. + wave) * 3.49) as usize])
    }
    write(f, r, 11, &format!("  {meter}"), accent);
    write(
        f,
        r,
        13,
        "  ECHO 4.0.0  /    Любая клавиша пропускает заставку",
        DIM,
    )
}
pub(super) fn title(a: &App, s: &str, width: u16) -> String {
    if a.fusion.settings.motion == 2 || a.snapshot.track_id.is_none() {
        return s.into();
    }
    let t = a.fusion.changed.map_or(5., |t| t.elapsed().as_secs_f32());
    if a.fusion.settings.motion == 0 && t < 0.58 {
        let chars = b"2345789*+=<>?~#";
        let n = (s.chars().count().min(width as usize) as f32 * t / 0.55) as usize;
        return s
            .chars()
            .take(width as usize)
            .enumerate()
            .map(|(i, c)| {
                if i < n || c == ' ' {
                    c
                } else {
                    chars[(i * 7 + (t * 22.) as usize) % chars.len()] as char
                }
            })
            .collect();
    }
    if cells(s) > width && t > 1.8 {
        let looped = format!("{s}     ");
        let n = ((t - 1.8) * 4.) as usize % looped.chars().count();
        return looped
            .chars()
            .cycle()
            .skip(n)
            .take(width as usize + 4)
            .collect();
    }
    s.into()
}
pub(super) fn open(a: &mut App, p: u8) {
    if p == 5 || a.fusion.panel == 5 {
        a.hub = Default::default()
    }
    if p == 9 {
        super::appearance::begin(a)
    }
    if p == 4 {
        a.remote.start(false)
    }
    let s = &mut a.fusion;
    s.panel = p;
    s.cursor = 0;
    s.scroll = 0;
    s.finding = false;
    s.query.clear();
    s.confirm = false;
    s.rows = Rect::ZERO;
    a.hitboxes.invalidate();
}
fn count(s: &State) -> usize {
    match s.panel {
        1 => 21,
        2 => s.matches().len(),
        3 => 11,
        _ => 0,
    }
}
fn step(s: &mut State, d: isize) {
    s.cursor = s
        .cursor
        .saturating_add_signed(d)
        .min(count(s).saturating_sub(1))
}
fn toggle(v: bool) -> &'static str {
    if v { "Вкл" } else { "Выкл" }
}
fn change(a: &mut App, d: isize, enter: bool) {
    let cycle = |v: &mut u8, n: isize| *v = (*v as isize + d).rem_euclid(n) as u8;
    let i = a.fusion.cursor;
    match a.fusion.panel {
        1 => {
            let s = &mut a.fusion.settings;
            match i {
                0 => cycle(&mut s.quality, 4),
                1 => cycle(&mut s.restore, 3),
                2 => cycle(&mut s.smart, 4),
                3 => cycle(&mut s.motion, 3),
                4 => cycle(&mut s.visuals, 3),
                5 => s.skip_intro ^= true,
                6 => s.no_history ^= true,
                7 => return open(a, 2),
                8 => return open(a, 3),
                9 => {
                    s.normalize ^= true;
                    let _ = a
                        .audio
                        .cmd_tx
                        .send(crate::core::types::AudioCommand::Normalize(s.normalize));
                }
                10 => s.no_eco ^= true,
                11 => s.unplug ^= true,
                12 => return open(a, 4),
                13 => return open(a, 5),
                14 => return super::palette::open(a, 7),
                15 => cycle(&mut s.game_mode, 3),
                16 => s.notifications ^= true,
                17 => s.flat_progress ^= true,
                18 => return super::palette::open(a, 8),
                19 => return super::palette::open(a, 6),
                20 => return open(a, 9),
                _ => return,
            }
            a.fusion.save();
            if i == 0 {
                a.reprime_fusion();
                a.set_status("Качество применится со следующего открытия трека")
            }
            if i == 2 {
                a.fusion.smart_attempt = None;
                if a.fusion.smart_active && a.fusion.settings.smart == 0 {
                    a.queue.continuation = None;
                    a.fusion.smart_active = false;
                    a.ytm.reset_mix()
                }
            }
        }
        2 => {
            if let Some(&j) = a.fusion.matches().get(i) {
                open(a, 0);
                a.history_play(j)
            }
        }
        3 => {
            if i == 9 {
                a.fusion.settings.exit ^= true;
                a.fusion.save();
                return;
            }
            if i == 10 && !enter {
                a.fusion.plus.sleep_count =
                    (a.fusion.plus.sleep_count as isize + d).clamp(1, 99) as u16;
                return;
            }
            if i == 6 && !enter {
                a.fusion.minutes = (a.fusion.minutes as isize + d).clamp(1, 720) as u32;
                return;
            }
            if !enter {
                return;
            }
            let sleep = match i {
                0 => None,
                7 => Some(Sleep::Song),
                8 => Some(Sleep::Queue),
                10 => Some(Sleep::Tracks(a.fusion.plus.sleep_count.max(1))),
                _ => Some(Sleep::At(
                    Instant::now()
                        + Duration::from_secs(
                            u64::from([15, 30, 45, 60, 90, a.fusion.minutes][i - 1]) * 60,
                        ),
                )),
            };
            a.arm_sleep(sleep);
            open(a, 0);
            a.set_status(format!("Таймер сна · {}", a.fusion.sleep_label()));
        }
        _ => {}
    }
}
pub(super) fn event(a: &mut App, ev: &Event) -> bool {
    if a.fusion.intro.is_some()
        && matches!(
            ev,
            Event::Key(_)
                | Event::Mouse(crossterm::event::MouseEvent {
                    kind: M::Down(_),
                    ..
                })
        )
    {
        a.fusion.intro = None;
        if let Event::Key(k) = ev
            && (super::keymap::is_quit_shortcut(*k) || matches!(k.code, K::Media(_)))
        {
            return false;
        }
        return true;
    }
    if a.fusion.panel == 9 {
        return super::appearance::event(a, ev);
    }
    if super::palette::event(a, ev) {
        return true;
    }
    if a.fusion.panel == 5 {
        return super::hub::event(a, ev);
    }
    if a.fusion.panel == 0 {
        return false;
    }
    if let Event::Mouse(m) = ev {
        let r = a.fusion.rows;
        match m.kind {
            M::Down(MouseButton::Right) => open(a, 0),
            M::Down(MouseButton::Left) if r.contains(Position::new(m.column, m.row)) => {
                let i = a.fusion.scroll + usize::from(m.row - r.y);
                if i < count(&a.fusion) {
                    a.fusion.cursor = i;
                    change(a, 1, true)
                }
            }
            M::ScrollDown => step(&mut a.fusion, 1),
            M::ScrollUp => step(&mut a.fusion, -1),
            _ => {}
        }
        return true;
    }
    if matches!(ev, Event::Resize(..)) {
        return false;
    }
    let Event::Key(k) = ev else { return true };
    if k.kind == KeyEventKind::Release {
        return true;
    }
    if super::keymap::is_quit_shortcut(*k) || matches!(k.code, K::Media(_)) {
        return false;
    }
    if a.fusion.finding {
        let s = &mut a.fusion;
        match k.code {
            K::Esc => {
                s.query.clear();
                s.finding = false
            }
            K::Enter => s.finding = false,
            K::Backspace => {
                s.query.pop();
            }
            K::Char(c) if s.query.len() < 160 => s.query.push(c),
            _ => {}
        }
        s.cursor = 0;
        return true;
    }
    let Some(code) = super::keymap::command_key(*k) else {
        return true;
    };
    if a.fusion.panel == 4 {
        match code {
            K::Esc | K::Char('9' | 'q') => open(a, 0),
            K::Char('d' | 'D') => a.remote.stop(),
            K::Char('n' | 'N') if !a.remote.connected() => a.remote.start(true),
            K::Enter if !a.remote.listening() => a.remote.start(false),
            K::Enter => a.remote.approve(),
            _ => {}
        }
        return true;
    }
    if a.fusion.confirm {
        a.fusion.confirm = false;
        if code == K::Enter {
            a.fusion.history.clear();
            a.fusion.cursor = 0;
            a.save_profile(true)
        }
        return true;
    }
    match code {
        K::Esc | K::Char('q' | 'Q') => open(a, 0),
        K::Char(c @ '6'..='8') => {
            let p = c as u8 - b'5';
            open(a, if p == a.fusion.panel { 0 } else { p })
        }
        K::Up | K::Char('k') => step(&mut a.fusion, -1),
        K::Down | K::Char('j') => step(&mut a.fusion, 1),
        K::PageDown => step(&mut a.fusion, 10),
        K::PageUp => step(&mut a.fusion, -10),
        K::Left | K::Right if a.fusion.panel != 2 => {
            change(a, if code == K::Left { -1 } else { 1 }, false)
        }
        K::Char('/') if a.fusion.panel == 2 => a.fusion.finding = true,
        K::Delete if a.fusion.panel == 2 => a.fusion.confirm = true,
        K::Enter => change(a, 1, true),
        K::Char(' ') => a.toggle_pause(),
        K::Char('+' | '=') => a.adjust_volume(0.05),
        K::Char('-') => a.adjust_volume(-0.05),
        K::F(9) | K::F(10) | K::Char('a' | 'm' | 'l') if a.fusion.panel == 2 => {
            if let Some(&idx) = a.fusion.matches().get(a.fusion.cursor) {
                let record = a.fusion.history[idx].clone();
                open(a, 0);
                a.from_history(record, code)
            }
        }
        _ => {}
    }
    true
}
fn pairing(f: &mut Frame, a: &App) {
    let area = f.area();
    let w = area.width.min(92);
    let h = area.height.min(23);
    let r = Rect::new((area.width - w) / 2, (area.height - h) / 2, w, h);
    f.render_widget(Clear, r);
    f.render_widget(
        Block::bordered()
            .style(Style::new().fg(GOLD).bg(BASE))
            .title(" >_ ПУЛЬТ 2.0   /   9 "),
        r,
    );
    if h < 4 || w < 10 {
        return;
    }
    let (url, peer, secs) = a.remote.info();
    let st = a.remote.status();
    let inner = Rect::new(r.x + 2, r.y + 1, w - 4, h - 2);
    let mut text = inner;
    if st == 0 && w >= 68 && h >= 21 {
        if let Some(m) = super::qr::code(&url) {
            super::qr::paint(f, r, &m);
            text.x += 38;
            text.width -= 38
        }
    }
    let ip = a
        .remote
        .addresses
        .get(a.remote.selected)
        .map(|v| v.to_string())
        .unwrap_or_default();
    let lines = match st {
        crate::remote::ASK => vec![
            "Запрос подключения".to_string(),
            peer,
            "Разрешить управление?".into(),
            "Enter · подтвердить".into(),
            "D · отклонить и отключить".into(),
        ],
        crate::remote::LIVE => vec![
            "Телефон подключён".into(),
            peer,
            "Esc · вернуться к музыке".into(),
            "D · отключить пульт".into(),
        ],
        0 if text == inner => vec![
            "Увеличь окно до 68 × 21 для QR".into(),
            format!("Сеть · {ip}"),
            "N другая сеть · D выключить".into(),
        ],
        0 => vec![
            "Сканируй телефоном".into(),
            format!(
                "Сеть {}/{} · {ip}",
                a.remote.selected + 1,
                a.remote.addresses.len()
            ),
            format!("QR действует {secs} с"),
            "Одна домашняя сеть".into(),
            "Затем Enter на ПК".into(),
            "N · сменить адаптер".into(),
            "D · отключить".into(),
            "Esc · закрыть окно".into(),
        ],
        _ => vec![
            a.remote.message.clone(),
            "Enter · новый QR".into(),
            "Esc · назад".into(),
        ],
    };
    for (i, s) in lines.iter().enumerate() {
        write(
            f,
            text,
            if h >= 20 { 1 + i as u16 * 2 } else { i as u16 },
            s,
            if i == 0 { GOLD } else { FG },
        )
    }
}
pub(super) fn draw(f: &mut Frame, a: &mut App) {
    if a.fusion.panel == 9 {
        return super::appearance::draw(f, a);
    }
    if a.fusion.panel >= 6 {
        return super::palette::draw(f, a);
    }
    if a.fusion.panel == 5 {
        return super::hub::draw(f, a);
    }
    if a.fusion.panel == 4 {
        return pairing(f, a);
    }
    let area = f.area();
    let s = &mut a.fusion;
    let w = area.width.min(98);
    let h = area.height.min(if s.panel == 2 {
        33
    } else if s.panel == 1 {
        22
    } else {
        17
    });
    let rect = Rect::new((area.width - w) / 2, (area.height - h) / 2, w, h);
    f.render_widget(Clear, rect);
    let name = match s.panel {
        1 => "6  ECHO",
        2 => "7  ИСТОРИЯ",
        _ => "8  ТАЙМЕР СНА",
    };
    f.render_widget(
        Block::bordered()
            .style(Style::new().fg(GOLD).bg(BASE))
            .title(format!("  >_ {name}  ")),
        rect,
    );
    if w < 22 || h < 8 {
        s.rows = Rect::ZERO;
        return;
    }
    let inner = Rect::new(rect.x + 2, rect.y + 1, w - 4, h - 2);
    let rows = Rect::new(inner.x, inner.y + 2, inner.width, inner.height - 5);
    s.rows = rows;
    let indices = if s.panel == 2 { s.matches() } else { vec![] };
    let o = &s.settings;
    let options = match s.panel {
        1 => vec![
            (
                "Аудио",
                ["Авто", "FLAC → MP3", "Лучший MP3", "Экономный MP3"][o.quality as usize],
            ),
            (
                "При запуске",
                ["На паузе", "Автовоспроизведение", "Чистый запуск"][o.restore as usize],
            ),
            (
                "Умная очередь",
                ["Выкл", "По последней песне", "По трём трекам", "Моя волна"][o.smart as usize],
            ),
            ("Анимации", ["Полные", "Минимум", "Выкл"][o.motion as usize]),
            (
                "Визуализации",
                ["Лёгкие", "Баланс", "Детальные"][o.visuals as usize],
            ),
            ("Заставка", toggle(!o.skip_intro)),
            ("Запись истории", toggle(!o.no_history)),
            ("История", "7 →"),
            ("Таймер сна", "8 →"),
            ("Нормализация", toggle(o.normalize)),
            ("Экономия в простое", toggle(!o.no_eco)),
            ("Пауза при отключении", toggle(o.unplug)),
            ("Пульт 2.0", "9 →"),
            ("Поиск, итоги, клавиши", "Ё →"),
            ("Диагностика сети", "Проверить →"),
            (
                "Игровой режим",
                ["Авто", "Вкл", "Выкл"][o.game_mode as usize],
            ),
            ("Уведомления Windows", toggle(o.notifications)),
            (
                "Шкала трека",
                if o.flat_progress {
                    "Линия"
                } else {
                    "Волна"
                },
            ),
            ("Обновления", "Открыть →"),
            ("Команды", "Ctrl+K →"),
            ("Оформление и панели", "Редактор →"),
        ]
        .into_iter()
        .map(|(k, v)| format!("  {k:<22} {v}"))
        .collect::<Vec<_>>(),
        3 => vec![
            "Выключить таймер".into(),
            "15 минут".into(),
            "30 минут".into(),
            "45 минут".into(),
            "60 минут".into(),
            "90 минут".into(),
            format!("Свой интервал   ‹ {} мин ›", s.minutes),
            "До конца песни".into(),
            "До конца очереди".into(),
            format!(
                "После затухания   ‹ {} ›",
                if o.exit {
                    "Закрыть плеер"
                } else {
                    "Пауза"
                }
            ),
            format!("Через несколько треков   ‹ {} ›", s.plus.sleep_count.max(1)),
        ],
        _ => vec![],
    };
    let info = match s.panel {
        1 => match s.cursor {
            15 => "Авто · снижает нагрузку в полноэкранных приложениях",
            16 => "В начале трека · без звука · кроме игрового режима",
            17 => "Онлайн волна заполняется по мере прослушивания",
            18 => "Проверка версии и установка через мастер",
            _ => "Ctrl+K · команды и быстрый поиск настроек",
        }
        .into(),
        2 => format!(
            "{} записей   / {}{}",
            indices.len(),
            s.query,
            if s.finding { "▌" } else { "" }
        ),
        _ => format!(
            "Таймер · {}    Затухание в последнюю минуту",
            s.sleep_label()
        ),
    };
    write(f, inner, 0, &info, DIM);
    let len = if s.panel == 2 {
        indices.len()
    } else {
        options.len()
    };
    s.cursor = s.cursor.min(len.saturating_sub(1));
    s.scroll = s
        .scroll
        .min(len.saturating_sub(rows.height as usize))
        .clamp(
            (s.cursor + 1).saturating_sub(rows.height as usize),
            s.cursor,
        );
    if len == 0 {
        write(f, rows, 0, "Записей пока нет", DIM)
    }
    for y in 0..rows.height {
        let i = s.scroll + y as usize;
        if i >= len {
            break;
        }
        let line = if s.panel == 2 {
            let t = &s.history[indices[i]];
            let pct = t
                .total
                .filter(|&d| d > 0)
                .map(|d| format!("{:3}%", (t.ms.saturating_mul(100) / d).min(100)))
                .unwrap_or_default();
            format!(
                " {:>6}  {:6} {:4}  {} · {}",
                State::age(t),
                t.source_name(),
                pct,
                t.title,
                t.artist
            )
        } else {
            options[i].clone()
        };
        let style = if s.cursor == i {
            Style::new()
                .bg(Color::Rgb(50, 41, 38))
                .fg(GOLD)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::new().fg(FG)
        };
        f.render_widget(
            Paragraph::new(fit_cells(&line, rows.width)).style(style),
            Rect::new(rows.x, rows.y + y, rows.width, 1),
        )
    }
    let tip = if s.confirm {
        "Очистить всю историю? Enter — да, Esc — отмена"
    } else if s.panel == 2 {
        "Enter играть   / поиск   Del очистить   F9/F10 в очередь"
    } else {
        "↑↓ выбор    ← → изменить    Enter применить    Esc закрыть"
    };
    write(
        f,
        inner,
        inner.height - 2,
        tip,
        if s.confirm { PINK } else { GOLD },
    );
    write(
        f,
        inner,
        inner.height - 1,
        if s.panel == 2 {
            "A артист    M волна    L лайк    Esc назад"
        } else {
            "6 настройки    7 история    8 таймер    Пробел пауза"
        },
        DIM,
    )
}

#[test]
fn echo_startup_fits_and_centers_the_complete_logo() {
    let (mut a, _, _) = App::for_test(crate::config::AppConfig::default());
    a.fusion.intro = Some(Instant::now() - Duration::from_secs(1));
    for (w, h) in [(32, 12), (47, 20), (48, 14), (80, 25), (135, 32)] {
        let mut term = ratatui::Terminal::new(ratatui::backend::TestBackend::new(w, h)).unwrap();
        term.draw(|f| splash(f, &a)).unwrap();
        let line = |y: u16| {
            (0..w)
                .map(|x| term.backend().buffer().cell((x, y)).unwrap().symbol())
                .collect::<String>()
        };
        if w < 48 || h < 14 {
            assert!(line(h / 2).contains(">_ ECHO"));
        } else {
            let left = (w - w.min(63)) / 2 + (w.min(63) - 47) / 2;
            for (i, row) in WORDMARK.iter().enumerate() {
                assert_eq!(cells(row), 47);
                let displayed = line((h - 14) / 2 + i as u16);
                assert_eq!(
                    displayed
                        .chars()
                        .skip(left as usize)
                        .take(47)
                        .collect::<String>(),
                    *row
                );
            }
        }
    }
}

#[test]
fn shortcuts_and_small_terminals() {
    use crossterm::event::{KeyEvent, KeyModifiers};
    let (mut a, _, _) = App::for_test(crate::config::AppConfig::default());
    let key = |a: &mut App, k| {
        super::input::handle_event(a, Event::Key(KeyEvent::new(k, KeyModifiers::NONE)))
    };
    for p in 1..=3 {
        key(&mut a, K::Char(char::from(b'5' + p)));
        assert_eq!(a.fusion.panel, p);
        for (w, h) in [(8, 4), (22, 8), (80, 25), (140, 43)] {
            let mut t = ratatui::Terminal::new(ratatui::backend::TestBackend::new(w, h)).unwrap();
            t.draw(|f| draw(f, &mut a)).unwrap();
        }
        if p == 2 {
            key(&mut a, K::Char('/'));
            key(&mut a, K::Char('6'));
            assert_eq!(a.fusion.query, "6");
            key(&mut a, K::Esc);
        }
        key(&mut a, K::Esc);
        assert_eq!(a.fusion.panel, 0);
    }
    a.fusion.intro = Some(Instant::now());
    let mut t = ratatui::Terminal::new(ratatui::backend::TestBackend::new(72, 20)).unwrap();
    t.draw(|f| splash(f, &a)).unwrap();
    key(&mut a, K::Char(' '));
    assert!(a.fusion.intro.is_none());
}
