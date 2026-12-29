use super::extra::{BASE, DIM, FG, GOLD, open, write};
use crate::app::App;
use crossterm::event::{
    Event, KeyCode as K, KeyEventKind as Kind, KeyModifiers as Mods, MouseButton,
    MouseEventKind as M,
};
use ratatui::{
    Frame,
    layout::{Position, Rect},
    style::{Color, Style},
    widgets::{Block, Clear},
};
use serde::{Deserialize, Serialize};
const N: usize = 11;
const PRESETS: [(&str, [[u8; 3]; 4], [u8; 3]); 5] = [
    (
        "ECHO",
        [[8, 8, 10], [232, 237, 251], [147, 159, 192], [51, 42, 25]],
        [255, 215, 58],
    ),
    (
        "Нефрит",
        [[7, 17, 17], [227, 250, 242], [138, 180, 171], [20, 66, 59]],
        [98, 238, 193],
    ),
    (
        "Сумерки",
        [[16, 13, 28], [248, 239, 255], [176, 154, 201], [61, 40, 87]],
        [206, 150, 255],
    ),
    (
        "Кассета",
        [[29, 19, 16], [255, 244, 218], [202, 163, 139], [88, 46, 29]],
        [255, 148, 91],
    ),
    (
        "Лёд",
        [[9, 16, 29], [226, 239, 255], [147, 171, 205], [36, 57, 90]],
        [110, 200, 255],
    ),
];
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub(crate) struct Appearance {
    pub colors: [[u8; 3]; 4],
    pub side: u8,
    pub queue_left: bool,
    pub player: u8,
    pub flip: bool,
    pub preset: usize,
}
impl Default for Appearance {
    fn default() -> Self {
        Self {
            colors: PRESETS[0].1,
            side: 0,
            queue_left: false,
            player: 0,
            flip: false,
            preset: 0,
        }
    }
}
impl Appearance {
    pub fn validate(&mut self) {
        self.side %= 3;
        self.player %= 3;
        self.preset %= PRESETS.len()
    }
}
pub(crate) type Snapshot = (Appearance, u8, [u8; 3]);
fn swatch([r, g, b]: [u8; 3]) -> Color {
    Color::Rgb(r, g, b)
}
fn hex([r, g, b]: [u8; 3]) -> String {
    format!("#{r:02X}{g:02X}{b:02X}")
}
fn parse(s: &str) -> Option<[u8; 3]> {
    let s = s.trim().trim_start_matches('#');
    if s.len() != 6 || !s.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let mut c = [0; 3];
    for (i, x) in c.iter_mut().enumerate() {
        *x = u8::from_str_radix(&s[i * 2..i * 2 + 2], 16).ok()?
    }
    Some(c)
}
pub(super) fn begin(a: &mut App) {
    let s = &mut a.fusion;
    s.plus.original = Some((s.settings.appearance, s.settings.theme, s.settings.rgb))
}
fn finish(a: &mut App, commit: bool) {
    let s = &mut a.fusion;
    let old = s.plus.original.take();
    if commit {
        s.save()
    } else if let Some((appearance, theme, rgb)) = old {
        s.settings.appearance = appearance;
        s.settings.theme = theme;
        s.settings.rgb = rgb
    }
    open(a, 0);
    a.set_status(if commit {
        "Оформление сохранено"
    } else {
        "Изменения отменены"
    })
}
fn step(a: &mut App, d: isize) {
    a.fusion.cursor = a.fusion.cursor.saturating_add_signed(d).min(N - 1)
}
fn adjust(a: &mut App, d: isize) {
    let s = &mut a.fusion;
    let o = &mut s.settings;
    let v = &mut o.appearance;
    match s.cursor {
        0 => {
            v.preset = (v.preset as isize + d).rem_euclid(PRESETS.len() as isize) as usize;
            v.colors = PRESETS[v.preset].1;
            o.rgb = PRESETS[v.preset].2;
            o.theme = 2
        }
        1 => o.theme = (o.theme as isize + d).rem_euclid(3) as u8,
        2..=6 => {
            s.finding = true;
            s.query.clear()
        }
        7 => v.side = (v.side as isize + d).rem_euclid(3) as u8,
        8 => v.queue_left ^= true,
        9 => v.player = (v.player as isize + d).rem_euclid(3) as u8,
        10 => v.flip ^= true,
        _ => {}
    }
    a.hitboxes.invalidate();
}
pub(super) fn event(a: &mut App, ev: &Event) -> bool {
    if matches!(ev, Event::Resize(..)) {
        a.fusion.rows = Rect::ZERO;
        return false;
    }
    if let Event::Key(k) = ev {
        if k.kind == Kind::Release {
            return true;
        }
        if super::keymap::is_quit_shortcut(*k) || matches!(k.code, K::Media(_)) {
            return false;
        }
    }
    if a.fusion.finding {
        let s = &mut a.fusion;
        match ev {
            Event::Paste(t) => {
                s.query = t
                    .trim()
                    .trim_start_matches('#')
                    .chars()
                    .filter(|c| c.is_ascii_hexdigit())
                    .take(6)
                    .collect()
            }
            Event::Key(k) => match k.code {
                K::Esc => s.finding = false,
                K::Backspace => {
                    s.query.pop();
                }
                K::Char(c) if c.is_ascii_hexdigit() && s.query.len() < 6 => {
                    s.query.push(c.to_ascii_uppercase())
                }
                K::Enter => {
                    if let Some(rgb) = parse(&s.query) {
                        if s.cursor == 2 {
                            s.settings.rgb = rgb;
                            s.settings.theme = 2
                        } else {
                            s.settings.appearance.colors[s.cursor - 3] = rgb
                        }
                        s.finding = false
                    }
                }
                _ => {}
            },
            _ => {}
        }
        return true;
    }
    match ev {
        Event::Mouse(m) => match m.kind {
            M::Down(MouseButton::Right) => finish(a, false),
            M::Down(MouseButton::Left)
                if a.fusion.rows.contains(Position::new(m.column, m.row)) =>
            {
                a.fusion.cursor = a.fusion.scroll + (m.row - a.fusion.rows.y) as usize;
                adjust(a, 1)
            }
            M::ScrollDown => step(a, 1),
            M::ScrollUp => step(a, -1),
            _ => {}
        },
        Event::Key(k) => match k.code {
            K::Esc => finish(a, false),
            K::Up => step(a, -1),
            K::Down => step(a, 1),
            K::Enter | K::Right => adjust(a, 1),
            K::Left => adjust(a, -1),
            K::Char('s' | 'S' | 'ы' | 'Ы')
                if k.modifiers == Mods::NONE || k.modifiers == Mods::CONTROL =>
            {
                finish(a, true)
            }
            K::Delete => {
                a.fusion.settings.appearance = Default::default();
                a.fusion.settings.rgb = PRESETS[0].2;
                a.fusion.settings.theme = 0;
            }
            _ => {}
        },
        _ => {}
    }
    true
}
pub(super) fn draw(f: &mut Frame, a: &mut App) {
    let area = f.area();
    let (w, h) = (area.width.min(69), area.height.min(20));
    let r = Rect::new(
        area.x + (area.width - w) / 2,
        area.y + (area.height - h) / 2,
        w,
        h,
    );
    f.render_widget(Clear, r);
    f.render_widget(
        Block::bordered()
            .style(Style::new().fg(GOLD).bg(BASE))
            .title("  >_ ОФОРМЛЕНИЕ  ·  ECHO 4  "),
        r,
    );
    a.fusion.rows = Rect::ZERO;
    if w < 18 || h < 8 {
        return;
    }
    let inner = Rect::new(r.x + 2, r.y + 1, w - 4, h - 2);
    let ac = super::studio::accent(a);
    let s = &mut a.fusion;
    let o = &s.settings;
    let v = o.appearance;
    let [bg, fg, dim, mark] = v.colors;
    let sample = Rect::new(inner.x, inner.y, inner.width, 1);
    f.render_widget(Block::default().style(Style::new().bg(swatch(bg))), sample);
    write(f, sample, 0, " >_ ECHO     ▶    Воспроизведение", ac);
    let values = [
        (
            "Палитра",
            if v.colors == PRESETS[v.preset].1 {
                PRESETS[v.preset].0
            } else {
                "Своя"
            }
            .to_owned(),
        ),
        (
            "Акцент",
            ["От обложки", "Золотой", "Свой цвет"][o.theme as usize].into(),
        ),
        ("Свой акцент", hex(o.rgb)),
        ("Фон", hex(bg)),
        ("Текст", hex(fg)),
        ("Подсказки", hex(dim)),
        ("Выделение", hex(mark)),
        (
            "Навигация",
            ["Слева", "Справа", "Скрыть"][v.side as usize].into(),
        ),
        (
            "Очередь · T",
            if v.queue_left {
                "Слева"
            } else {
                "Справа"
            }
            .into(),
        ),
        (
            "Плеер в каталоге",
            ["Внизу", "Вверху", "Скрыть"][v.player as usize].into(),
        ),
        (
            "Обложка и текст",
            if v.flip {
                "Текст слева"
            } else {
                "Обложка слева"
            }
            .into(),
        ),
    ];
    let height = (h as usize - 7).min(N);
    let offset = s.cursor.saturating_sub(height - 1);
    s.scroll = offset;
    s.rows = Rect::new(inner.x, inner.y + 2, inner.width, height as u16);
    for (i, (k, value)) in values.iter().enumerate().skip(offset).take(height) {
        let y = (i - offset) as u16 + 2;
        let sel = s.cursor == i;
        let text = if sel && s.finding {
            format!("#{}▌", s.query)
        } else {
            value.clone()
        };
        write(
            f,
            inner,
            y,
            &format!(" {} {:<20}  {}", if sel { "›" } else { " " }, k, text),
            if sel { GOLD } else { FG },
        );
        if inner.width > 41
            && let Some(color) = parse(value)
        {
            write(
                f,
                Rect::new(inner.right() - 7, inner.y + y, 6, 1),
                0,
                "██████",
                swatch(color),
            )
        }
    }
    write(
        f,
        inner,
        h - 5,
        if s.finding {
            "HEX · 6 символов   Enter применить   Esc отменить"
        } else {
            "↑↓ выбор    ← → изменить    Enter цвет    Del сброс"
        },
        DIM,
    );
    write(
        f,
        inner,
        h - 4,
        if o.theme == 0 && !a.studio.opts.dynamic {
            "Цвета обложки выключены в U · S сохранить"
        } else {
            "S сохранить    Esc отменить    Панели в режиме Неон"
        },
        GOLD,
    );
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn legacy_options_and_layout_roundtrip() {
        let mut old:crate::fusion::Settings=serde_json::from_str(
            r#"{"normalize":true,"theme":2,"rgb":[21,34,56],"quality":3,"restore":1,"notifications":true}"#
        ).unwrap();
        assert_eq!(old.appearance, Appearance::default());
        old.appearance.side = 2;
        old.appearance.player = 1;
        old.appearance.colors[2] = [4, 5, 6];
        old.appearance.queue_left = true;
        let restored: crate::fusion::Settings =
            serde_json::from_slice(&serde_json::to_vec(&old).unwrap()).unwrap();
        assert_eq!(restored.appearance, old.appearance);
        assert!(restored.normalize && restored.notifications);
        assert_eq!(
            (
                restored.theme,
                restored.rgb,
                restored.quality,
                restored.restore
            ),
            (2, [21, 34, 56], 3, 1)
        );
    }
    #[test]
    fn edit_undo_and_save() {
        let (mut a, _, _) = App::for_test(crate::config::AppConfig::default());
        let before = a.fusion.settings.appearance;
        open(&mut a, 9);
        adjust(&mut a, 1);
        a.fusion.cursor = 7;
        adjust(&mut a, -1);
        assert_eq!(a.fusion.settings.appearance.side, 2);
        finish(&mut a, false);
        assert_eq!(before, a.fusion.settings.appearance);
        open(&mut a, 9);
        a.fusion.cursor = 3;
        adjust(&mut a, 1);
        event(&mut a, &Event::Paste("#193859".into()));
        event(
            &mut a,
            &Event::Key(crossterm::event::KeyEvent::new(K::Enter, Mods::NONE)),
        );
        finish(&mut a, true);
        assert_eq!(a.fusion.settings.appearance.colors[0], [25, 56, 89]);
        assert_eq!(parse("ééé"), None)
    }
}
