use super::keymap::{command_key, is_quit_shortcut};
use crate::{
    app::App,
    core::{audio::dsp::BANDS, queue::QueueSource},
    studio::Panel,
};
use crossterm::event::{
    Event, KeyCode as K, KeyEventKind, KeyModifiers, MouseButton, MouseEventKind as M,
};
use ratatui::{
    Frame,
    layout::Rect,
    style::{Color, Modifier, Style},
    widgets::{Block, Borders, Clear, Paragraph},
};
const BG: Color = Color::Rgb(16, 18, 24);
const DIM: Color = Color::Rgb(169, 177, 192);
pub fn accent(a: &App) -> Color {
    if a.fusion.settings.theme == 1 {
        return Color::Rgb(255, 215, 58);
    }
    if a.fusion.settings.theme == 2 {
        let [r, g, b] = a.fusion.settings.rgb;
        return Color::Rgb(r, g, b);
    }
    if a.studio.opts.dynamic && a.snapshot.track_id.is_some() {
        if a.fusion.art_time.is_some() {
            let [r, g, b] = a.fusion.tint;
            return Color::Rgb(r, g, b);
        }
        let (c, _) = a.cover.accent_rgb();
        let mix = |n: u8| (90 + u16::from(n) * 165 / 255) as u8;
        Color::Rgb(mix(c.r), mix(c.g), mix(c.b))
    } else {
        Color::Rgb(255, 215, 58)
    }
}
pub fn tint(f: &mut Frame, a: &App) {
    let look = a.fusion.settings.appearance;
    let custom = look.colors != super::appearance::Appearance::default().colors;
    if !custom
        && a.fusion.settings.theme == 0
        && (!a.studio.opts.dynamic || a.snapshot.track_id.is_none())
    {
        return;
    }
    let ac = accent(a);
    let Color::Rgb(r, g, b) = ac else { return };
    let [bg, fg, dim, mark] = look.colors.map(|[r, g, b]| Color::Rgb(r, g, b));
    let shade = if custom {
        mark
    } else {
        Color::Rgb(r / 6 + 8, g / 6 + 8, b / 6 + 8)
    };
    for c in &mut f.buffer_mut().content {
        if custom
            && matches!(
                c.bg,
                Color::Rgb(8, 8, 10) | Color::Rgb(16, 18, 24) | Color::Rgb(10, 11, 17)
            )
        {
            c.bg = bg
        }
        match c.fg {
            Color::Rgb(232, 237, 251) | Color::White if custom => c.fg = fg,
            Color::Rgb(147, 159, 192) | Color::Rgb(169, 177, 192) | Color::Rgb(153, 165, 187)
                if custom =>
            {
                c.fg = dim
            }
            Color::Rgb(255, 215, 58)
            | Color::Rgb(255, 196, 75)
            | Color::Cyan
            | Color::LightRed
            | Color::Rgb(255, 125, 139) => c.fg = ac,
            Color::Rgb(42, 46, 56) | Color::Rgb(56, 64, 82) => {
                c.fg = Color::Rgb(r / 3, g / 3, b / 3)
            }
            _ => {}
        }
        if matches!(
            c.bg,
            Color::Rgb(51, 42, 25)
                | Color::Rgb(28, 34, 46)
                | Color::Rgb(32, 34, 44)
                | Color::Rgb(65, 34, 50)
        ) {
            c.bg = shade
        }
    }
}
fn panel(a: &mut App, p: Option<Panel>) {
    a.studio.panel = p;
    a.studio.drag = None;
    a.studio.scroll = 0;
    a.studio.notice.clear();
    if p == Some(Panel::Queue) {
        a.studio.selected = a.queue.position().unwrap_or_default()
    }
    if p == Some(Panel::Id) {
        a.studio.id_input = a.studio.opts.client.clone()
    }
    a.hitboxes.invalidate();
}
fn save(a: &mut App, audio: bool) {
    a.studio.save();
    if audio {
        a.studio_sync()
    }
}
fn control(a: &mut App) {
    match a.studio.focus {
        0 => {
            a.studio.mini = true;
            panel(a, None)
        }
        1 => panel(a, Some(Panel::Eq)),
        2 => open(a, true),
        3 => panel(a, Some(Panel::Stats)),
        4 => {
            a.studio.opts.dynamic ^= true;
            save(a, false)
        }
        5 => {
            a.studio.opts.fade = match a.studio.opts.fade {
                0 => 3,
                3 => 4,
                4 => 5,
                _ => 0,
            };
            save(a, true)
        }
        6 => {
            a.studio.opts.karaoke ^= true;
            save(a, false)
        }
        7 => {
            a.studio.opts.weak ^= true;
            save(a, true)
        }
        8 => {
            if crate::discord::valid_id(&a.studio.opts.client) {
                a.studio.opts.discord ^= true;
                save(a, false)
            } else {
                panel(a, Some(Panel::Id))
            }
        }
        9 => panel(a, Some(Panel::Id)),
        i @ 10..=12 => {
            panel(a, None);
            super::extra::open(a, (i - 9) as u8)
        }
        _ => {}
    }
}
fn queue_step(a: &mut App, by: isize, move_row: bool) {
    let old = a.studio.selected;
    let next = old
        .saturating_add_signed(by)
        .min(a.queue.len().saturating_sub(1));
    if move_row && next != old {
        a.edit_queue(old, Some(next))
    }
    a.studio.selected = next;
}
fn change_band(a: &mut App, delta: i8) {
    let band = &mut a.studio.opts.bands[a.studio.band];
    *band = (*band + delta).clamp(-12, 12);
    a.studio.save();
    let _ = a
        .audio
        .cmd_tx
        .send(crate::core::types::AudioCommand::Studio(
            a.studio.opts.bands,
            a.studio.opts.fade,
        ));
}
pub fn event(a: &mut App, ev: &Event) -> bool {
    let Some(p) = a.studio.panel else {
        return false;
    };
    if let Event::Paste(s) = ev
        && p == Panel::Id
    {
        let id = s.trim();
        if crate::discord::valid_id(id) {
            a.studio.id_input = id.into()
        }
        return true;
    }
    if let Event::Mouse(m) = ev {
        let r = a.studio.rect;
        let row = m.row.saturating_sub(r.y) as usize;
        let inside = m.column >= r.x && m.column < r.right() && m.row >= r.y && m.row < r.bottom();
        let idx = (a.studio.scroll + row).min(a.queue.len().saturating_sub(1));
        match m.kind {
            M::Down(MouseButton::Right) => panel(a, None),
            M::ScrollDown | M::ScrollUp => {
                let d = if m.kind == M::ScrollDown { 1 } else { -1 };
                match p {
                    Panel::Queue => queue_step(a, d, false),
                    Panel::Control => {
                        a.studio.focus = a.studio.focus.saturating_add_signed(d).min(12)
                    }
                    Panel::Eq => change_band(a, -d as i8),
                    _ => {}
                }
            }
            M::Down(MouseButton::Left) if inside => match p {
                Panel::Queue if row + a.studio.scroll < a.queue.len() => {
                    a.studio.selected = idx;
                    a.studio.drag = Some(idx)
                }
                Panel::Control if row + a.studio.scroll < 13 => {
                    a.studio.focus = row + a.studio.scroll;
                    control(a)
                }
                Panel::Eq if row + a.studio.scroll < 10 => a.studio.band = row + a.studio.scroll,
                _ => {}
            },
            M::Drag(MouseButton::Left) if a.studio.drag.is_some() => a.studio.selected = idx,
            M::Up(MouseButton::Left) => {
                if let Some(from) = a.studio.drag.take()
                    && inside
                    && idx != from
                {
                    a.edit_queue(from, Some(idx));
                    a.studio.selected = idx
                }
            }
            _ => {}
        }
        return true;
    }
    let Event::Key(k) = ev else { return true };
    if k.kind == KeyEventKind::Release {
        return true;
    }
    if is_quit_shortcut(*k) {
        a.should_quit = true;
        return true;
    }
    if matches!(k.code, K::Media(_)) {
        return false;
    }
    let code = command_key(*k).unwrap_or(k.code);
    if code == K::Esc {
        panel(
            a,
            if p == Panel::Control {
                None
            } else {
                Some(Panel::Control)
            },
        );
        return true;
    }
    if p == Panel::Id {
        match code {
            K::Char(c) if c.is_ascii_digit() && a.studio.id_input.len() < 20 => {
                a.studio.id_input.push(c)
            }
            K::Backspace => {
                a.studio.id_input.pop();
            }
            K::Delete => a.studio.id_input.clear(),
            K::Enter
                if crate::discord::valid_id(&a.studio.id_input) || a.studio.id_input.is_empty() =>
            {
                a.studio.opts.client = a.studio.id_input.clone();
                a.studio.opts.discord = false;
                a.studio.presence.clear();
                panel(a, Some(Panel::Control));
                a.studio.focus = 8;
                save(a, false)
            }
            _ => {}
        }
        return true;
    }
    match code {
        K::Char(c @ '6'..='8') if p == Panel::Control => {
            panel(a, None);
            super::extra::open(a, c as u8 - b'5')
        }
        K::Char('M') => {
            a.studio.mini = true;
            panel(a, None)
        }
        K::Char('t' | 'T') if p == Panel::Queue => panel(a, None),
        K::Char('t' | 'T') if p == Panel::Control => open(a, true),
        K::Char('x' | 'X') if p == Panel::Control => {
            a.media.show = true;
            panel(a, None)
        }
        K::F(12) | K::Char('u' | 'U' | 'q' | 'Q') => panel(a, None),
        K::Char(' ') => a.toggle_pause(),
        K::Char('n' | 'N') => a.next_track(),
        K::Char('p' | 'P') => a.previous_song(),
        _ => match p {
            Panel::Control => match code {
                K::Up => a.studio.focus = (a.studio.focus + 12) % 13,
                K::Down => a.studio.focus = (a.studio.focus + 1) % 13,
                K::Right | K::Enter => control(a),
                _ => {}
            },
            Panel::Eq => match code {
                K::Up => a.studio.band = (a.studio.band + 9) % 10,
                K::Down => a.studio.band = (a.studio.band + 1) % 10,
                K::Left => change_band(a, -1),
                K::Right => change_band(a, 1),
                K::Char(c @ '0'..='3') => {
                    a.studio.opts.bands = match c {
                        '1' => [6, 5, 4, 2, 0, -1, 0, 1, 1, 0],
                        '2' => [4, 3, 1, -1, -2, 1, 3, 4, 3, 2],
                        '3' => [5, 4, 1, -2, -1, 1, 0, 3, 4, 5],
                        _ => [0; 10],
                    };
                    change_band(a, 0)
                }
                _ => {}
            },
            Panel::Stats => match code {
                K::Down => a.studio.scroll = (a.studio.scroll + 1).min(10),
                K::Up => a.studio.scroll = a.studio.scroll.saturating_sub(1),
                _ => {}
            },
            Panel::Queue => match code {
                K::Char('+' | '=') => a.adjust_volume(0.05),
                K::Char('-') => a.adjust_volume(-0.05),
                K::Up | K::Down | K::Char('j' | 'J' | 'k' | 'K') => queue_step(
                    a,
                    if matches!(code, K::Up | K::Char('k' | 'K')) {
                        -1
                    } else {
                        1
                    },
                    k.modifiers.contains(KeyModifiers::SHIFT),
                ),
                K::PageUp | K::PageDown => {
                    queue_step(a, if code == K::PageUp { -10 } else { 10 }, false)
                }
                K::Delete | K::Backspace => {
                    a.edit_queue(a.studio.selected, None);
                    queue_step(a, 0, false)
                }
                K::Enter => {
                    a.advance_to(a.studio.selected);
                    panel(a, None)
                }
                _ => {}
            },
            _ => {}
        },
    }
    true
}
fn toggle(b: bool) -> &'static str {
    if b { "Вкл" } else { "Выкл" }
}
pub(super) fn queue_row(a: &App, i: usize) -> String {
    let Some(e) = a.queue.entry(i) else {
        return if i == 0 {
            "Очередь пока пуста".into()
        } else {
            String::new()
        };
    };
    let title = match &e.source {
        QueueSource::Ytm(t) => format!("{}  ·  {}", t.title, t.artist),
        QueueSource::Radio(t) => t.title.clone(),
        QueueSource::Local => a
            .tracks_by_id
            .get(&e.track_id)
            .map(|t| format!("{}  ·  {}", t.title, t.artist))
            .unwrap_or_else(|| "Локальный трек".into()),
    };
    let prefix = if a.studio.drag == Some(i) {
        "↕"
    } else if a.queue.position() == Some(i) {
        "▶"
    } else {
        " "
    };
    format!("{prefix} {:>3}   {title}", i + 1)
}
fn time(ms: u64) -> String {
    format!(
        "{} ч {:02} мин {:02} с",
        ms / 3600000,
        ms / 60000 % 60,
        ms / 1000 % 60
    )
}
fn stats(a: &App) -> Vec<String> {
    let data = &a.studio.stats;
    let mut songs: Vec<_> = data.songs.values().collect();
    songs.sort_by_key(|s| std::cmp::Reverse((s.plays, s.ms)));
    let mut artists = std::collections::BTreeMap::new();
    for s in &songs {
        *artists.entry(&s.artist).or_insert(0u64) += s.ms;
    }
    let mut artists: Vec<_> = artists.into_iter().collect();
    artists.sort_by_key(|(_, t)| std::cmp::Reverse(*t));
    let mut lines = vec![
        format!(
            "{}    {}    {} треков",
            data.month,
            time(songs.iter().map(|s| s.ms).sum()),
            songs.len()
        ),
        "ИСПОЛНИТЕЛИ  /  по времени".into(),
    ];
    for (i, (artist, t)) in artists.iter().take(3).enumerate() {
        lines.push(format!("  {}   {}    {}", i + 1, time(*t), artist))
    }
    lines.push("ТОП ТРЕКОВ  /  по прослушиваниям".into());
    for (i, s) in songs.iter().take(5).enumerate() {
        lines.push(format!(
            "  {}   ×{}   {}  ·  {}",
            i + 1,
            s.plays,
            s.title,
            s.artist
        ))
    }
    lines
}
pub fn draw(f: &mut Frame, a: &mut App, p: Panel) {
    let area = f.area();
    let ac = accent(a);
    let w = area.width.min(78);
    let h = area.height.min(if p == Panel::Queue { 26 } else { 17 });
    let rect = Rect::new(
        area.x + (area.width - w) / 2,
        area.y + (area.height - h) / 2,
        w,
        h,
    );
    f.render_widget(Clear, rect);
    let (name, hint, help, idx) = match p {
        Panel::Control => (
            "Студия",
            "↑ ↓  Выбор    Enter  Изменить    Esc  Закрыть",
            "Shift+M  Мини-плеер     T  Очередь     X  Визуализации",
            a.studio.focus,
        ),
        Panel::Eq => (
            "Эквалайзер",
            "↑ ↓  Полоса    ← →  Усиление    Esc  Назад",
            "0  Сброс    1  Бас    2  Рок    3  Электроника",
            a.studio.band,
        ),
        Panel::Queue => (
            "Очередь",
            "Shift + ↑ ↓  Переместить    Del  Удалить    Enter  Играть",
            "↑↓  Выбрать    +/−  Громкость    T  Закрыть",
            a.studio.selected,
        ),
        Panel::Stats => (
            "Статистика",
            "Считается 30 секунд или половина короткого трека",
            "Esc  Назад",
            usize::MAX,
        ),
        Panel::Id => (
            "Discord",
            "Вставь числовой Application ID из Discord Developer Portal",
            "Enter  Сохранить    Del  Очистить    Esc  Назад",
            usize::MAX,
        ),
    };
    let base = Style::new().fg(Color::White).bg(BG);
    f.render_widget(
        Block::default()
            .borders(Borders::ALL)
            .style(base)
            .title(format!("  >_  {name}  "))
            .border_style(Style::new().fg(ac)),
        rect,
    );
    if h < 7 || w < 12 {
        a.studio.rect = Rect::default();
        return;
    }
    let rows = Rect::new(rect.x + 2, rect.y + 2, w - 4, h - 6);
    a.studio.rect = rows;
    let count = rows.height as usize;
    if p == Panel::Stats {
        a.studio.scroll = a.studio.scroll.min(11usize.saturating_sub(count));
    }
    if idx != usize::MAX {
        a.studio.scroll = a.studio.scroll.clamp((idx + 1).saturating_sub(count), idx);
    }
    let o = &a.studio.opts;
    let lines = match p {
        Panel::Control => vec![
            "Мини-плеер поверх окон".into(),
            "Эквалайзер  ·  10 полос".into(),
            format!("Очередь  ·  {} треков", a.queue.len()),
            "Моя статистика".into(),
            format!("Цвета обложки             {}", toggle(o.dynamic)),
            format!(
                "Плавный переход           {}",
                if o.fade == 0 {
                    "Выкл".into()
                } else {
                    format!("{} с", o.fade)
                }
            ),
            format!("Караоке в окне X          {}", toggle(o.karaoke)),
            format!("Слабая сеть               {}", toggle(o.weak)),
            format!(
                "Discord Rich Presence     {}   {}",
                toggle(o.discord),
                a.studio.presence.status
            ),
            format!(
                "Application ID            {}",
                if o.client.is_empty() {
                    "Ввести"
                } else {
                    &o.client
                }
            ),
            "6  Качество, сессия и эффекты".into(),
            "7  История прослушивания".into(),
            format!("8  Таймер сна             {}", a.fusion.sleep_label()),
        ],
        Panel::Stats => stats(a),
        Panel::Id => vec![
            "Публичный ID приложения Discord".into(),
            format!("> {}▌", a.studio.id_input),
            "После сохранения включи Rich Presence отдельным пунктом.".into(),
            "В профиле будут видны название и исполнитель.".into(),
        ],
        _ => vec![],
    };
    for row in 0..count {
        let i = a.studio.scroll + row;
        let line = match p {
            Panel::Queue => queue_row(a, i),
            Panel::Eq if i < 10 => {
                let db = o.bands[i];
                let bar: String = (-12..=12)
                    .map(|j| {
                        if j == db {
                            '●'
                        } else if j == 0 {
                            '│'
                        } else if j > 0 && j < db || j < 0 && j > db {
                            '━'
                        } else {
                            '─'
                        }
                    })
                    .collect();
                format!("{:>5} Гц   {bar}   {:+} дБ", BANDS[i], db)
            }
            _ => lines.get(i).cloned().unwrap_or_default(),
        };
        let style = if idx == i {
            base.fg(BG).bg(ac).add_modifier(Modifier::BOLD)
        } else if p == Panel::Stats && line.starts_with(['И', 'Т']) {
            base.fg(ac)
        } else {
            base
        };
        f.render_widget(
            Paragraph::new(format!(" {line}")).style(style),
            Rect::new(rows.x, rows.y + row as u16, rows.width, 1),
        )
    }
    for (i, s) in [
        hint,
        if a.studio.notice.is_empty() {
            help
        } else {
            &a.studio.notice
        },
    ]
    .into_iter()
    .enumerate()
    {
        f.render_widget(
            Paragraph::new(s).style(base.fg(if i == 0 { ac } else { DIM })),
            Rect::new(rows.x, rect.bottom() - 3 + i as u16, rows.width, 1),
        )
    }
}
pub fn open(a: &mut App, queue: bool) {
    if queue && a.studio.opts.neon {
        if a.studio.panel.is_some() {
            panel(a, None);
            a.studio.drawer = false;
        }
        a.studio.drawer = !a.studio.drawer;
        a.studio.drawer_focus = a.studio.drawer;
        a.studio.drag = None;
        a.studio.drawer_rect = Rect::ZERO;
        a.studio.drawer_rows = Rect::ZERO;
        if a.studio.drawer {
            a.studio.selected = a.queue.position().unwrap_or_default();
            a.studio.drawer_scroll = a.studio.selected.saturating_sub(2);
            a.search_focused = false;
        }
        a.hitboxes.invalidate();
    } else {
        panel(a, Some(if queue { Panel::Queue } else { Panel::Control }))
    }
}
pub(super) fn drawer_event(a: &mut App, ev: &Event) -> bool {
    if !a.studio.drawer || a.has_modal() {
        return false;
    }
    match ev {
        Event::Resize(..) => {
            a.studio.drag = None;
            a.studio.drawer_rect = Rect::ZERO;
            a.studio.drawer_rows = Rect::ZERO;
            return false;
        }
        Event::Mouse(m) => {
            let at = ratatui::layout::Position::new(m.column, m.row);
            let area = a.studio.drawer_rect;
            let rows = a.studio.drawer_rows;
            if !area.contains(at) {
                if m.kind == M::Up(MouseButton::Left) && a.studio.drag.take().is_some() {
                    return true;
                }
                if matches!(
                    m.kind,
                    M::Down(MouseButton::Left) | M::ScrollUp | M::ScrollDown
                ) {
                    a.studio.drawer_focus = false;
                }
                return false;
            }
            let idx = a.studio.drawer_scroll + usize::from(m.row.saturating_sub(rows.y));
            let hit = rows.contains(at) && idx < a.queue.len();
            match m.kind {
                M::Down(MouseButton::Right) => open(a, true),
                M::Down(MouseButton::Left) => {
                    a.search_focused = false;
                    a.studio.drawer_focus = true;
                    if m.row == area.y {
                        open(a, true)
                    } else if hit {
                        a.studio.selected = idx;
                        a.studio.drag = Some(idx)
                    }
                }
                M::ScrollUp | M::ScrollDown => {
                    a.studio.drawer_focus = true;
                    a.search_focused = false;
                    queue_step(a, if m.kind == M::ScrollUp { -1 } else { 1 }, false)
                }
                M::Drag(MouseButton::Left) if a.studio.drag.is_some() && hit => {
                    a.studio.selected = idx
                }
                M::Up(MouseButton::Left) => {
                    if let Some(from) = a.studio.drag.take()
                        && hit
                        && idx != from
                    {
                        a.edit_queue(from, Some(idx));
                        a.studio.selected = idx;
                    }
                }
                _ => {}
            }
            return true;
        }
        Event::Key(k) if !a.search_focused => {
            if k.code == K::Left
                && k.modifiers == KeyModifiers::ALT
                && k.kind == KeyEventKind::Press
            {
                open(a, true);
                return true;
            }
            let Some(code) = command_key(*k) else {
                return false;
            };
            match code {
                K::Esc | K::Char('t' | 'T') => open(a, true),
                K::Tab | K::BackTab => a.studio.drawer_focus ^= true,
                K::Char('/' | '.' | 'f' | 'F' | '1' | '2' | '3' | '5') | K::F(1..=4) => {
                    a.studio.drawer_focus = false;
                    return false;
                }
                _ if !a.studio.drawer_focus => return false,
                K::Up | K::Down | K::Char('j' | 'k' | 'J' | 'K') => queue_step(
                    a,
                    if matches!(code, K::Up | K::Char('k' | 'K')) {
                        -1
                    } else {
                        1
                    },
                    k.modifiers.contains(KeyModifiers::SHIFT),
                ),
                K::Home => a.studio.selected = 0,
                K::End => a.studio.selected = a.queue.len().saturating_sub(1),
                K::PageUp | K::PageDown => {
                    queue_step(a, if code == K::PageUp { -10 } else { 10 }, false)
                }
                K::Delete | K::Backspace => {
                    if a.studio.selected < a.queue.len() {
                        a.edit_queue(a.studio.selected, None);
                        queue_step(a, 0, false);
                    }
                }
                K::Enter => {
                    if a.studio.selected < a.queue.len() {
                        a.advance_to(a.studio.selected)
                    }
                }
                _ => return false,
            }
            return true;
        }
        _ => {}
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{config::AppConfig, core::queue::QueueSource};
    use crossterm::event::{KeyEvent, MouseEvent};
    #[test]
    fn queue_drag_shift_delete_preserve_current() {
        let (mut a, _, _) = App::for_test(AppConfig::default());
        a.queue.replace(
            vec![
                (1, QueueSource::Local),
                (2, QueueSource::Local),
                (3, QueueSource::Local),
            ],
            1,
            false,
        );
        open(&mut a, true);
        a.studio.rect = Rect::new(1, 2, 70, 10);
        for (kind, row) in [
            (M::Down(MouseButton::Left), 4),
            (M::Drag(MouseButton::Left), 2),
            (M::Up(MouseButton::Left), 2),
        ] {
            event(
                &mut a,
                &Event::Mouse(MouseEvent {
                    column: 3,
                    row,
                    kind,
                    modifiers: KeyModifiers::NONE,
                }),
            );
        }
        assert_eq!(a.queue.track_ids(), [3, 1, 2]);
        assert_eq!(a.queue.position(), Some(2));
        event(
            &mut a,
            &Event::Key(KeyEvent::new(K::Down, KeyModifiers::SHIFT)),
        );
        assert_eq!(a.queue.track_ids(), [1, 3, 2]);
        event(
            &mut a,
            &Event::Key(KeyEvent::new(K::Delete, KeyModifiers::NONE)),
        );
        assert_eq!(a.queue.track_ids(), [1, 2]);
        assert_eq!(a.queue.position(), Some(1));
    }
    #[test]
    fn panels_render_and_eq_shortcuts_send_gains() {
        let (mut a, rx, _) = App::for_test(AppConfig::default());
        for p in [
            Panel::Eq,
            Panel::Control,
            Panel::Queue,
            Panel::Stats,
            Panel::Id,
        ] {
            for (w, h) in [(80, 26), (30, 9), (9, 4)] {
                panel(&mut a, Some(p));
                let mut t =
                    ratatui::Terminal::new(ratatui::backend::TestBackend::new(w, h)).unwrap();
                t.draw(|f| draw(f, &mut a, p)).unwrap();
            }
        }
        panel(&mut a, Some(Panel::Eq));
        event(
            &mut a,
            &Event::Key(KeyEvent::new(K::Char('1'), KeyModifiers::NONE)),
        );
        assert!(matches!(
            rx.try_recv(),
            Ok(crate::core::types::AudioCommand::Studio([6, 5, ..], _))
        ));
    }
}
