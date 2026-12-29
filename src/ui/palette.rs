use super::{
    extra::{self, BASE, DIM, FG, GOLD, write},
    hub,
};
use crate::{app::App, core::types::SourceTab};
use crossterm::event::{
    Event, KeyCode as K, KeyEventKind as Kind, KeyModifiers as Mods, MouseButton,
    MouseEventKind as Mouse,
};
use ratatui::{
    Frame,
    layout::{Position, Rect},
    style::Style,
    widgets::{Block, Clear},
};
#[derive(Clone, Copy)]
enum Route {
    Panel(u8),
    #[cfg(windows)]
    Scene(usize),
    Hub(u8),
    Setting(usize),
    Key(char),
}
const QUICK: &[(&str, Route)] = &[
    ("Пульт 2.0 · телефон и QR", Route::Panel(4)),
    ("Обновления · проверить версию", Route::Panel(8)),
    ("Диагностика сети · VPN и звук", Route::Panel(7)),
    ("Поиск по Яндексу и файлам", Route::Hub(1)),
    ("Горячие клавиши · переназначить", Route::Hub(7)),
    ("Таймер сна · через N треков", Route::Panel(3)),
    ("Качество звука · FLAC / MP3", Route::Setting(0)),
    ("Восстановление сессии", Route::Setting(1)),
    ("Умная очередь", Route::Setting(2)),
    ("Анимации", Route::Setting(3)),
    ("Детализация визуализаций", Route::Setting(4)),
    ("Заставка", Route::Setting(5)),
    ("Запись истории", Route::Setting(6)),
    ("Нормализация громкости", Route::Setting(9)),
    ("Экономия в простое", Route::Setting(10)),
    ("Пауза при отключении устройства", Route::Setting(11)),
    ("Игровой режим", Route::Setting(15)),
    ("Уведомления Windows", Route::Setting(16)),
    ("Шкала трека · звуковая волна", Route::Setting(17)),
    ("Тема и цвет", Route::Hub(8)),
    ("Редактор тем и панели", Route::Panel(9)),
    #[cfg(windows)]
    ("Ambient · цвета обложки", Route::Scene(29)),
    #[cfg(windows)]
    ("Виниловый проигрыватель", Route::Scene(19)),
    #[cfg(windows)]
    ("Караоке · полноэкранный текст", Route::Scene(30)),
    #[cfg(windows)]
    ("3D-туннель", Route::Scene(25)),
    #[cfg(windows)]
    ("Частицы · орбиты", Route::Scene(26)),
    #[cfg(windows)]
    ("Осциллограф · фосфор", Route::Scene(27)),
    #[cfg(windows)]
    ("Звёздное поле", Route::Scene(28)),
];
fn results(a: &App) -> Vec<(&'static str, Route)> {
    let q = a.fusion.query.to_lowercase().replace('ё', "е");
    QUICK
        .iter()
        .copied()
        .chain(
            hub::ACTIONS
                .iter()
                .filter(|(k, _)| *k != '9')
                .map(|(k, t)| (*t, Route::Key(*k))),
        )
        .filter(|(label, r)| {
            if q.is_empty() {
                return true;
            }
            let mut name = label.to_lowercase().replace('ё', "е");
            if let Route::Key(c) = r {
                name.push(' ');
                name.push_str(&hub::label(hub::physical(a, *c)).to_lowercase())
            }
            q.split_whitespace().all(|w| name.contains(w))
        })
        .collect()
}
pub(super) fn open(a: &mut App, p: u8) {
    extra::open(a, p);
    if p == 7 {
        a.fusion.plus.diagnose()
    }
}
fn execute(a: &mut App) {
    match a.fusion.panel {
        6 => {
            let Some(&(_, route)) = results(a).get(a.fusion.cursor) else {
                return;
            };
            open(a, 0);
            match route {
                #[cfg(windows)]
                Route::Scene(m) => a.media.scene = Some(m),
                Route::Setting(i) => {
                    open(a, 1);
                    a.fusion.cursor = i
                }
                Route::Hub(n) => {
                    open(a, 5);
                    hub::page(a, n)
                }
                Route::Panel(n) => {
                    open(a, n);
                    if n == 3 {
                        a.fusion.cursor = 10
                    }
                }
                Route::Key(c) => {
                    let key = hub::decode(c);
                    if matches!(key, K::F(1..=8) | K::Char('w' | 'm'))
                        && a.active_tab != SourceTab::Yandex
                    {
                        a.switch_tab(SourceTab::Yandex)
                    }
                    if key == K::Char('c') && a.active_tab != SourceTab::Local {
                        a.switch_tab(SourceTab::Local)
                    }
                    let m = if c.is_ascii_uppercase() {
                        Mods::SHIFT
                    } else {
                        Mods::NONE
                    };
                    super::input::action(a, key, m)
                }
            }
        }
        7 => a.fusion.plus.diagnose(),
        8 if a.fusion.cursor == 1 => {
            a.fusion.settings.check_updates = (a.fusion.settings.check_updates + 1) % 3;
            a.fusion.save()
        }
        8 => {
            if a.fusion.plus.updates.step() {
                a.should_quit = true
            }
        }
        _ => {}
    }
}
fn step(a: &mut App, d: isize) {
    let n = match a.fusion.panel {
        6 => results(a).len(),
        8 => 2,
        _ => 1,
    };
    a.fusion.cursor = a
        .fusion
        .cursor
        .saturating_add_signed(d)
        .min(n.saturating_sub(1))
}
pub(super) fn event(a: &mut App, ev: &Event) -> bool {
    if let Event::Key(k) = ev
        && k.kind == Kind::Press
        && k.modifiers == Mods::CONTROL
        && matches!(k.code, K::Char('k' | 'K' | 'л' | 'Л'))
    {
        if a.fusion.panel == 6 {
            open(a, 0)
        } else if !a.has_modal() || a.fusion.panel != 0 {
            a.search_focused = false;
            open(a, 6)
        }
        return true;
    }
    if a.fusion.panel < 6 {
        return false;
    }
    match ev {
        Event::Resize(..) => {
            a.fusion.rows = Rect::ZERO;
            return false;
        }
        Event::Mouse(m) => match m.kind {
            Mouse::Down(MouseButton::Right) => open(a, 0),
            Mouse::ScrollDown => step(a, 1),
            Mouse::ScrollUp => step(a, -1),
            Mouse::Down(MouseButton::Left)
                if a.fusion.rows.contains(Position::new(m.column, m.row)) =>
            {
                a.fusion.cursor = a.fusion.scroll + (m.row - a.fusion.rows.y) as usize;
                execute(a)
            }
            _ => {}
        },
        Event::Paste(s) if a.fusion.panel == 6 => {
            let n = 80usize.saturating_sub(a.fusion.query.chars().count());
            a.fusion
                .query
                .extend(s.chars().filter(|c| !c.is_control()).take(n));
            a.fusion.cursor = 0
        }
        Event::Key(k) if k.kind != Kind::Release => {
            if super::keymap::is_quit_shortcut(*k) || matches!(k.code, K::Media(_)) {
                return false;
            }
            match k.code {
                K::Esc => open(a, 0),
                K::Up => step(a, -1),
                K::Down => step(a, 1),
                K::PageUp => step(a, -8),
                K::PageDown => step(a, 8),
                K::Enter if k.kind == Kind::Press => execute(a),
                K::Backspace if a.fusion.panel == 6 => {
                    a.fusion.query.pop();
                    a.fusion.cursor = 0
                }
                K::Char(c)
                    if a.fusion.panel == 6
                        && !c.is_control()
                        && (k.modifiers - Mods::SHIFT).is_empty()
                        && a.fusion.query.chars().count() < 80 =>
                {
                    a.fusion.query.push(c);
                    a.fusion.cursor = 0
                }
                _ => {}
            }
        }
        _ => {}
    }
    true
}
pub(super) fn draw(f: &mut Frame, a: &mut App) {
    let area = f.area();
    let p = a.fusion.panel;
    let w = area.width.min(78);
    let h = area.height.min(if p == 6 {
        21
    } else if p == 7 {
        16
    } else {
        13
    });
    let rect = Rect::new(
        area.x + (area.width - w) / 2,
        area.y + (area.height - h) / 2,
        w,
        h,
    );
    f.render_widget(Clear, rect);
    a.fusion.rows = Rect::ZERO;
    let title = match p {
        6 => "КОМАНДЫ   Ctrl+K",
        7 => "СЕТЬ И ЗВУК",
        _ => "ОБНОВЛЕНИЯ",
    };
    f.render_widget(
        Block::bordered()
            .style(Style::new().fg(GOLD).bg(BASE))
            .title(format!("  >_ {title}  ")),
        rect,
    );
    if w < 14 || h < 6 {
        return;
    }
    let inner = Rect::new(rect.x + 2, rect.y + 1, w - 4, h - 2);
    let line = |i: u16| Rect::new(inner.x, inner.y + i, inner.width, 1);
    let s = &a.fusion.plus;
    if p == 7 {
        let signed = if a.ytm.account.session.signed_in() {
            "есть сессия"
        } else {
            "нет сессии · F6"
        };
        write(f, inner, 0, &format!("Яндекс         {signed}"), FG);
        for (i, t) in s.diagnostics.iter().enumerate() {
            write(f, inner, i as u16 + 1, t, FG)
        }
        write(
            f,
            inner,
            5,
            &format!(
                "С начала запуска · сбои потока {} · задержки звука {}",
                s.retries, a.snapshot.underruns
            ),
            GOLD,
        );
        write(
            f,
            inner,
            7,
            "HTTP 403 и 404 тоже подтверждают связь с сервером.",
            DIM,
        );
        write(
            f,
            inner,
            8,
            "Проверка не запускает музыку и не передаёт токен.",
            DIM,
        );
        write(
            f,
            inner,
            10,
            "Если каталог работает, а треки нет, проверь правило",
            FG,
        );
        write(
            f,
            inner,
            11,
            "для ECHO.exe в ryNET и путь к текущей установке.",
            FG,
        );
        write(
            f,
            inner,
            h - 3,
            "Enter проверить снова    Esc закрыть",
            GOLD,
        );
        a.fusion.rows = line(h - 3);
        return;
    }
    let (start, items, tip) = if p == 6 {
        let hits = results(a);
        let list = hits
            .iter()
            .map(|(title, route)| {
                let key = match route {
                    Route::Key(c) => hub::label(hub::physical(a, *c)),
                    Route::Setting(_) => "опция".into(),
                    _ => "→".into(),
                };
                format!("{key:<9} {title}")
            })
            .collect::<Vec<_>>();
        write(f, inner, 0, &format!(" / {}▌", a.fusion.query), GOLD);
        if hits.is_empty() {
            write(f, inner, 2, "Команда не найдена", DIM)
        }
        (2, list, "↑ ↓ выбор    Enter выполнить    Esc закрыть")
    } else {
        write(
            f,
            inner,
            0,
            &format!("ECHO {}   ·   Windows x64", env!("CARGO_PKG_VERSION")),
            FG,
        );
        write(
            f,
            inner,
            2,
            if s.updates.status.is_empty() {
                "Канал GitHub Releases · только стабильные версии"
            } else {
                &s.updates.status
            },
            GOLD,
        );
        write(
            f,
            inner,
            7,
            "При включении — на старте и каждые 12 часов.",
            DIM,
        );
        write(
            f,
            inner,
            8,
            "Мастер запустится только с твоего подтверждения.",
            DIM,
        );
        (
            4,
            vec![
                s.updates.label().into(),
                format!(
                    "Автообновление    ‹ {} ›",
                    ["Выкл", "Проверять", "Проверять и скачивать"]
                        [a.fusion.settings.check_updates as usize]
                ),
            ],
            "↑ ↓ выбор    Enter подтвердить    Esc закрыть",
        )
    };
    let n = (h - 3).saturating_sub(start) as usize;
    if n > 0 {
        let first = a.fusion.cursor.saturating_sub(n - 1);
        a.fusion.scroll = first;
        a.fusion.rows = Rect::new(
            inner.x,
            inner.y + start,
            inner.width,
            n.min(items.len().saturating_sub(first)) as u16,
        );
        for (idx, item) in items.iter().enumerate().skip(first).take(n) {
            let y = start + (idx - first) as u16;
            let chosen = idx == a.fusion.cursor;
            if chosen {
                f.render_widget(Block::new().style(Style::new().bg(GOLD)), line(y))
            }
            write(
                f,
                inner,
                y,
                &format!(" {} {item}", if chosen { "›" } else { " " }),
                if chosen { BASE } else { FG },
            )
        }
    }
    write(f, inner, h - 3, tip, DIM);
}
#[cfg(test)]
mod tests {
    use super::*;
    use crossterm::event::KeyEvent;
    #[test]
    fn russian_search_and_routes() {
        let (mut a, _, _) = App::for_test(crate::config::AppConfig::default());
        event(
            &mut a,
            &Event::Key(KeyEvent::new(K::Char('л'), Mods::CONTROL)),
        );
        assert_eq!(a.fusion.panel, 6);
        event(&mut a, &Event::Paste("уведом".into()));
        execute(&mut a);
        assert_eq!((a.fusion.panel, a.fusion.cursor), (1, 16));
        for p in [6, 7, 8] {
            a.fusion.panel = p;
            for (w, h) in [(1, 1), (24, 7), (100, 32)] {
                let mut t =
                    ratatui::Terminal::new(ratatui::backend::TestBackend::new(w, h)).unwrap();
                t.draw(|f| draw(f, &mut a)).unwrap();
            }
        }
    }
}
