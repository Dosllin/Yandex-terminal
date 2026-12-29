//! Alternate layout for the existing player and catalogue. Inspired by DIY0R/navo.
#[path = "neon_player.rs"]
mod focus;
#[cfg(test)]
#[path = "neon_tests.rs"]
mod tests;
use super::{
    art_widget::AsciiFrameWidget,
    cover_pane::request_cover,
    hitboxes::HitAction as Hit,
    icons::{cells, fit_cells},
    studio,
    terminal_graphics::Surface,
    ytm_view,
};
use crate::{
    app::App,
    core::{
        types::{CoverMode, GlyphPalette, PlayerView, SourceTab, TransportState, format_time_ms},
        ytm::model::{BrowseTarget as Target, YtmItem},
    },
};
use ratatui::{
    Frame,
    layout::{Constraint::*, Layout, Rect},
    style::{Color, Modifier, Style},
    widgets::{Block, Paragraph},
};
const INK: Color = Color::Rgb(8, 8, 10);
const CYAN: Color = Color::Rgb(255, 215, 58);
const PINK: Color = Color::Rgb(255, 196, 75);
const WHITE: Color = Color::Rgb(232, 237, 251);
const DIM: Color = Color::Rgb(147, 159, 192);
const EDGE: Color = Color::Rgb(48, 57, 84);
const ON: Color = Color::Rgb(51, 42, 25);
fn st(c: Color) -> Style {
    Style::new().fg(c)
}
fn bold(c: Color) -> Style {
    st(c).add_modifier(Modifier::BOLD)
}
fn row(r: Rect, i: u16) -> Rect {
    Rect::new(r.x, r.y + i, r.width, 1).intersection(r)
}
fn cut(r: Rect, x: u16, w: u16) -> Rect {
    Rect::new(r.x + x, r.y, w, r.height).intersection(r)
}
fn put(f: &mut Frame, r: Rect, s: &str, style: Style) {
    if !r.is_empty() {
        f.render_widget(Paragraph::new(fit_cells(s, r.width)).style(style), r)
    }
}
fn link(f: &mut Frame, a: &mut App, r: Rect, s: &str, style: Style, action: Hit) {
    if !r.is_empty() {
        put(f, r, s, style);
        a.hitboxes.add(r, action)
    }
}
fn accent(a: &App) -> Color {
    if a.fusion.settings.theme != 0 || a.studio.opts.dynamic && a.snapshot.track_id.is_some() {
        studio::accent(a)
    } else {
        CYAN
    }
}
pub fn enabled(a: &App, r: Rect) -> bool {
    a.studio.opts.neon && r.width >= 80 && r.height >= 22
}
pub fn toggle(a: &mut App, density: bool) {
    if !density && a.studio.drawer {
        studio::open(a, true)
    }
    let o = &mut a.studio.opts;
    if density {
        o.density = if o.neon { (o.density + 1) % 3 } else { 0 };
        o.neon = true;
    } else {
        o.neon = !o.neon
    }
    let s = if !o.neon {
        "Классика · 4 вернуться в неон"
    } else {
        match o.density {
            1 => "Неон · компактный список",
            2 => "Неон · плитки",
            _ => "Неон · список с обложками",
        }
    };
    a.studio.save();
    a.hitboxes.invalidate();
    a.ytm.current.grid_scroll = 0;
    if a.active_tab == SourceTab::Yandex {
        a.ytm.expanded = false
    }
    a.show_split();
    a.set_status(s)
}
pub fn draw(f: &mut Frame, a: &mut App, r: Rect) {
    f.render_widget(Block::default().style(st(WHITE).bg(INK)), r);
    let view = a.fusion.settings.appearance;
    let (main_area, drawer) = if a.studio.drawer {
        let w = (r.width / 3).clamp(29, 52);
        let [body, q] = if view.queue_left {
            let [q, b] = Layout::horizontal([Length(w), Min(1)]).areas(r);
            [b, q]
        } else {
            Layout::horizontal([Min(1), Length(w)]).areas(r)
        };
        (body, Some(q))
    } else {
        (r, None)
    };
    if a.view_mode != PlayerView::Split {
        focus::draw(f, a, r, drawer.map_or(0, |q| q.width));
        return;
    }
    let h = if view.player == 2 {
        0
    } else if r.height >= 28 {
        7
    } else {
        5
    };
    let [head, body, deck, foot] = if view.player == 1 {
        let [head, deck, body, foot] =
            Layout::vertical([Length(2), Length(h), Min(1), Length(1)]).areas(r);
        [head, body, deck, foot]
    } else {
        Layout::vertical([Length(2), Min(1), Length(h), Length(1)]).areas(r)
    };
    let color = accent(a);
    put(f, cut(row(head, 0), 1, 14), ">_ ECHO", bold(color));
    let mut x = 14;
    for (label, tab) in [
        ("1 Файлы", SourceTab::Local),
        ("2 Яндекс", SourceTab::Yandex),
        ("3 Радио", SourceTab::Radio),
    ] {
        let w = cells(label);
        let style = if a.active_tab == tab {
            bold(WHITE).add_modifier(Modifier::UNDERLINED)
        } else {
            st(DIM)
        };
        link(f, a, cut(row(head, 0), x, w), label, style, Hit::Tab(tab));
        x += w + 3;
    }
    let mut end = r.width - 1;
    for (label, action) in [
        ("4 Классика", Hit::ChangeTheme),
        ("U Студия", Hit::Studio),
        ("Shift+M Мини", Hit::Mini),
    ] {
        let w = cells(label);
        if end < w + x {
            break;
        }
        end -= w;
        link(f, a, cut(row(head, 0), end, w), label, st(color), action);
        end -= 3;
    }
    put(f, row(head, 1), &"─".repeat(r.width as usize), st(EDGE));
    let inner = body.intersection(main_area);
    if let Some(q) = drawer {
        focus::queue(f, a, q.intersection(body))
    }
    let center = if inner.width >= 78 && view.side != 2 {
        let w = if inner.width >= 100 { 25 } else { 21 };
        let [side, center] = if view.side == 1 {
            let [center, side] = Layout::horizontal([Min(1), Length(w)]).areas(inner);
            [side, center]
        } else {
            Layout::horizontal([Length(w), Min(1)]).areas(inner)
        };
        sidebar(f, a, side);
        center
    } else {
        inner
    };
    let main = cut(center, 2, center.width - 3);
    if a.showing_ytm() {
        catalog(f, a, main)
    } else {
        a.ytm.thumbnails.visible(&[], &[], false);
        super::list_pane::draw(f, a, main)
    }
    if !deck.is_empty() {
        player(f, a, deck)
    }
    let msg = a.status_msg.as_ref().map(|(s, _)| s.as_str()).or_else(|| {
        if a.showing_ytm() {
            a.ytm
                .playback_error
                .as_deref()
                .or(a.ytm.pagination_status.message())
        } else {
            None
        }
    });
    let tip = if a.studio.drawer && a.studio.drawer_focus {
        " ↑↓ очередь    Tab каталог    Shift+↑↓ двигать    T закрыть"
    } else if a.showing_ytm()
        && a.ytm.current.target == Target::Library
        && a.ytm.current.grid_len() == 1
    {
        " Нет плейлистов · F3 обновить · F6 сменить профиль · F4 любимые треки"
    } else if a.studio.drawer {
        " ↑↓ каталог    Tab в очередь    +/− звук    T закрыть"
    } else if a.showing_ytm() && a.ytm.account.session.guest() {
        " F6 вход    / поиск    ↑↓ выбрать    Enter открыть    5 вид    ? помощь"
    } else {
        " ↑↓ выбор   +/− звук   Пробел пауза   F5 действия   L/D оценка   ? помощь"
    };
    put(
        f,
        foot,
        msg.unwrap_or(tip),
        st(if msg.is_some() { PINK } else { DIM }),
    );
}
pub(super) fn help(f: &mut Frame, r: Rect) {
    let w = r.width.min(106);
    let h = r.height.min(23);
    let area = Rect::new(r.x + (r.width - w) / 2, r.y + (r.height - h) / 2, w, h);
    f.render_widget(ratatui::widgets::Clear, area);
    f.render_widget(
        Block::bordered()
            .style(st(WHITE).bg(INK))
            .border_style(st(EDGE)),
        area,
    );
    for (col, lines) in [
        [
            "// БИБЛИОТЕКА",
            "1 Файлы   2 Яндекс   3 Радио",
            "F1 Главная · F2 Чарт · F3 Моя музыка",
            "F4 Любимое · F5 Действия · F6 Вход",
            "/ Поиск · ↑↓ Выбор · Enter Открыть",
            "F7 Волна · W фильтры · M по треку",
            "A Артист · Shift+A из плеера",
            "S Сортировка · 5 Вид каталога",
            "C Папка файлов · B Избранное радио",
            "// ОЧЕРЕДЬ  ·  T",
            "F9 Следующим · F10 В конец",
            "↑↓ Выбор · Shift+↑↓ Переставить",
            "Del Убрать · Enter Играть",
            "Мышью перетащи строку за название",
            "// СИСТЕМА",
            "O Настройки · 4 Сменить интерфейс",
            "9 Пульт · 0 Трей · Ё Библиотека",
            "Esc Назад · ? Помощь · Q Выход",
        ],
        [
            "// ПЛЕЕР  ·  F",
            "Пробел Пауза · N Далее · P Назад",
            "↑↓ Звук в плеере · +/− Звук в списке",
            "L Лайк · D Дизлайк · ещё раз снять",
            "R Повтор · Z Перемешать",
            "Tab Вид / фокус · ← → Перемотка",
            "G ASCII · Pixel · HD",
            "V Диск · Ось 3D · Статика",
            "E Спектр · H Руки по центру",
            "// ВИЗУАЛИЗАЦИИ  ·  X",
            "1–9 Стиль · R Авто · K Караоке",
            "Esc Вернуться в терминал",
            "// СТУДИЯ  ·  U",
            "Shift+M Мини-плеер поверх окон",
            "Эквалайзер · Статистика · Темы",
            "Переходы · Слабая сеть · Discord",
            "Ctrl+Alt+PgUp/PgDn Треки",
            "Ctrl+Alt+Home Пауза",
        ],
    ]
    .iter()
    .enumerate()
    {
        let half = (w - 2) / 2;
        for (i, s) in lines.iter().enumerate() {
            put(
                f,
                cut(row(area, 2 + i as u16), 2 + col as u16 * half, half - 2),
                s,
                if s.starts_with("//") {
                    bold(CYAN)
                } else {
                    st(WHITE)
                },
            );
        }
    }
}
fn sidebar(f: &mut Frame, a: &mut App, r: Rect) {
    let active = a.showing_ytm();
    let ac = accent(a);
    for y in 0..r.height {
        put(f, cut(row(r, y), r.width - 1, 1), "│", st(EDGE))
    }
    let items = [
        (0, "// МУЗЫКА", "", None, false),
        (
            1,
            "⌂ Главная",
            "F1",
            Some(Hit::YtmHome),
            a.ytm.current.target == Target::Home && !a.ytm.current.wave_focused,
        ),
        (
            2,
            "≈ Моя волна",
            "F7",
            Some(Hit::YtmWave),
            a.ytm.current.wave_focused && a.ytm.current.target == Target::Home,
        ),
        (
            3,
            "# Чарт",
            "F2",
            Some(Hit::Chart),
            a.ytm.current.target == Target::Explore,
        ),
        (
            4,
            "♥ Любимое",
            "F4",
            Some(Hit::Likes),
            a.ytm.current.target == Target::Likes,
        ),
        (
            5,
            "≡ Моя музыка",
            "F3",
            Some(Hit::YtmLibrary),
            a.ytm.current.target == Target::Library,
        ),
        (
            6,
            "± Фильтры",
            "W",
            Some(Hit::WaveSettings),
            a.ytm.current.target == Target::WaveSettings,
        ),
        (8, "// ПЛЕЕР", "", None, false),
        (9, "→ Очередь", "T", Some(Hit::Queue), false),
        (10, "¶ Текст", "", Some(Hit::Lyrics), false),
        (11, "♪ Артист", "⇧A", Some(Hit::Artist(true)), false),
        #[cfg(windows)]
        (12, "▥ Визуал", "X", Some(Hit::Show), false),
        (13, "⚙ Настройки", "O", Some(Hit::YtmOpenSettings), false),
        (14, "◇ ECHO", "6", Some(Hit::Fusion(1)), false),
        (15, "↺ История", "7", Some(Hit::Fusion(2)), false),
        (16, "◷ Таймер сна", "8", Some(Hit::Fusion(3)), false),
        (17, "▣ Пульт", "9", Some(Hit::Fusion(4)), false),
        (18, "◇ Библиотека", "Ё", Some(Hit::Fusion(5)), false),
    ];
    for (y, s, k, action, selected) in items {
        if y >= 14 && r.height < y + 5 {
            continue;
        }
        let rr = cut(row(r, y), 1, r.width - 3);
        let Some(action) = action else {
            put(f, rr, s, bold(ac));
            continue;
        };
        let selected = active && selected || action == Hit::Queue && a.studio.drawer;
        let style = if selected {
            bold(PINK).bg(ON)
        } else {
            st(WHITE)
        };
        put(f, rr, s, style);
        let key = if action == Hit::Queue {
            format!("{} T", a.queue.len())
        } else {
            k.to_owned()
        };
        put(
            f,
            cut(rr, rr.width.saturating_sub(cells(&key)), cells(&key)),
            &key,
            st(if selected { PINK } else { DIM }),
        );
        a.hitboxes.add(rr, action);
    }
    if r.height >= 19 {
        let bottom = r.height - 4;
        put(
            f,
            cut(row(r, bottom), 1, r.width - 3),
            "// СИСТЕМА",
            bold(ac),
        );
        put(
            f,
            cut(row(r, bottom + 1), 1, r.width - 3),
            &a.ytm.account.session.profile_label(),
            st(WHITE),
        );
        if let Some(fmt) = &a.snapshot.output_format {
            let label = format!(
                "{:.1} кГц · {}%",
                fmt.sample_rate as f32 / 1000.,
                (a.config.volume * 100.) as u32
            );
            put(f, cut(row(r, bottom + 2), 1, r.width - 3), &label, st(DIM));
            put(
                f,
                cut(row(r, bottom + 3), 1, r.width - 3),
                &fmt.device_name,
                st(DIM),
            );
        }
    }
}
fn catalog(f: &mut Frame, a: &mut App, r: Rect) {
    let moods = !a.ytm.moods().is_empty() && a.ytm.current.target != Target::Home;
    let [search, title, mood, items] =
        Layout::vertical([Length(3), Length(1), Length(moods as u16), Min(0)]).areas(r);
    let w = search.width - 16;
    ytm_view::draw_search(f, a, cut(search, 0, w));
    let label = match a.studio.opts.density {
        1 => "5 Компактно",
        2 => "5 Плитки",
        _ => "5 Список",
    };
    link(
        f,
        a,
        cut(row(search, 1), w + 2, 14),
        label,
        st(accent(a)),
        Hit::Density,
    );
    let mut x = 0;
    if a.ytm.can_go_back() && a.ytm.current.target != Target::Home {
        link(f, a, cut(title, 0, 10), "‹ Назад", st(PINK), Hit::YtmBack);
        x = 10;
    }
    let p = &a.ytm.current;
    let name = if p.page.title.is_empty() {
        "Яндекс Музыка"
    } else {
        &p.page.title
    };
    put(
        f,
        cut(title, x, title.width - x - 14),
        &format!("// {}  ·  {}", name, p.grid_len()),
        bold(accent(a)),
    );
    link(
        f,
        a,
        cut(title, title.width - 13, 13),
        "F5 Действия",
        st(DIM),
        Hit::YtmCollections,
    );
    if moods {
        ytm_view::draw_moods(f, a, mood)
    }
    let page = &a.ytm.current;
    if let Some(msg) = page.status.message() {
        put(f, row(items, 1), msg, st(DIM));
        a.ytm.thumbnails.visible(&[], &[], false);
    } else if page.target.needs_account() && a.ytm.account.session.guest() {
        link(
            f,
            a,
            row(items, 1),
            "F6 Войти в Яндекс · O Настройки",
            bold(PINK),
            Hit::YtmOpenSettings,
        );
    } else if ytm_view::library_notice(f, a, items) {
        return;
    } else if a.studio.opts.density == 2 || a.ytm.current.target == Target::WaveSettings {
        ytm_view::draw_grid(f, a, items)
    } else {
        songs(f, a, items)
    }
}

fn songs(f: &mut Frame, a: &mut App, r: Rect) {
    let compact = a.studio.opts.density == 1;
    let stride = if compact { 1 } else { 2 };
    let n = (r.height / stride) as usize;
    let playing = a.playing_yandex_id().map(str::to_owned);
    let ac = accent(a);
    let p = &mut a.ytm.current;
    let count = p.grid_len();
    p.grid_columns = 1;
    if count == 0 || n == 0 {
        put(f, row(r, 1), "Здесь пока пусто · Esc назад", st(DIM));
        a.ytm.thumbnails.visible(&[], &[], false);
        return;
    }
    let selected = p.grid_index().min(count - 1);
    let start = p
        .grid_scroll
        .min(count.saturating_sub(n))
        .clamp((selected + 1).saturating_sub(n), selected);
    p.grid_scroll = start;
    let positions: Vec<_> = (start..count.min(start + n))
        .filter_map(|i| p.grid_card(i))
        .collect();
    let urls: Vec<_> = positions
        .iter()
        .filter(|_| !compact)
        .filter_map(|&(s, c)| p.page.shelves[s].items[c].thumbnail_url())
        .collect();
    let covers = a.ytm.thumbnails.visible(&urls, &[], a.graphics.enabled());
    let mut covers = covers.iter();
    for (i, (s, c)) in positions.into_iter().enumerate() {
        let item = &p.page.shelves[s].items[c];
        let span = Rect::new(r.x, r.y + i as u16 * stride, r.width - 1, stride);
        let focus =
            i + start == selected && !a.search_focused && !p.wave_focused && !a.studio.drawer_focus;
        let (active, time) = match item {
            YtmItem::Track { video_id, item, .. } => (
                playing.as_ref() == Some(video_id),
                item.duration_ms.map(format_time_ms).unwrap_or_default(),
            ),
            YtmItem::Collection { .. } => (false, " ›".into()),
        };
        if focus {
            let buf = f.buffer_mut();
            for x in 0..span.width {
                let t = (span.width - x) as u32;
                let mix = |n: u32| (n * t / span.width as u32) as u8;
                for y in 0..stride {
                    buf[(span.x + x, span.y + y)].set_bg(Color::Rgb(
                        19 + mix(49),
                        18 + mix(9),
                        34 + mix(22),
                    ));
                }
            }
        }
        let top = row(span, 0);
        if focus || active {
            for y in 0..stride {
                put(
                    f,
                    cut(row(span, y), 0, 1),
                    "▌",
                    st(if focus { PINK } else { ac }),
                );
            }
        }
        let pos = if compact { 6 } else { 8 };
        if !compact {
            let art = if item.thumbnail_url().is_some() {
                covers.next().and_then(Option::as_ref)
            } else {
                None
            };
            if let Some(art) = art {
                let target = cut(span, 2, 4);
                let ready = a.graphics.enabled()
                    && a.graphics
                        .request(super::terminal_graphics::PlacementRequest {
                            surface: Surface::Card(s, c),
                            rect: target,
                            texture_key: art.id,
                            source: super::terminal_graphics::RasterSource::Thumbnail(
                                art.rgba.clone(),
                            ),
                            mode: CoverMode::StaticGlow,
                            angle: 0.,
                        });
                if !ready {
                    let small = image::imageops::resize(
                        &*art.rgba,
                        4,
                        4,
                        image::imageops::FilterType::Triangle,
                    );
                    let mut blocks = crate::core::art::square_half_blocks(&small);
                    if a.config.glyph_palette == GlyphPalette::Ascii {
                        ascii_thumbnail(&mut blocks)
                    }
                    f.render_widget(AsciiFrameWidget { frame: &blocks }, target);
                }
            } else {
                put(
                    f,
                    cut(top, 2, 4),
                    if time == " ›" { " ≡  " } else { " ♪  " },
                    st(ac).bg(ON),
                );
                put(f, cut(row(span, 1), 2, 4), "    ", st(DIM).bg(ON));
            }
        } else {
            put(f, cut(top, 1, 4), &format!("{:>3}", start + i + 1), st(DIM))
        }
        if let YtmItem::Track { video_id, .. } = item {
            let tag = a
                .ytm
                .account
                .rating_mark(video_id, p.target == Target::Likes);
            put(f, cut(top, span.width - 9, 1), tag, st(PINK));
        }
        let room = span.width - pos - 14;
        let split = if compact { room * 3 / 5 } else { room };
        let text = if focus {
            PINK
        } else if active {
            ac
        } else {
            WHITE
        };
        put(f, cut(top, pos, split), item.title(), bold(text));
        let sub = if compact {
            cut(top, pos + split + 1, room - split - 1)
        } else {
            cut(row(span, 1), pos, room)
        };
        put(
            f,
            sub,
            if a.ytm.account.pending_for(item) {
                "Сохраняю…"
            } else {
                item.subtitle()
            },
            st(DIM),
        );
        if active {
            let bars = if a.snapshot.state == TransportState::Playing {
                spark(a.analyzer.frame(), 3)
            } else {
                " Ⅱ ".into()
            };
            put(f, cut(top, span.width - 13, 3), &bars, st(ac));
        }
        put(
            f,
            cut(top, span.width - 7, 7),
            &time,
            st(if focus { PINK } else { DIM }),
        );
        a.hitboxes.add(span, Hit::YtmCard(s, c));
    }
    if count > n {
        let track = r.height as usize;
        let size = (track * n / count).max(1);
        let offset = (track - size) * start / (count - n);
        for y in 0..track {
            let thumb = (offset..offset + size).contains(&y);
            put(
                f,
                cut(row(r, y as u16), r.width - 1, 1),
                if thumb { "┃" } else { "│" },
                st(if thumb { ac } else { EDGE }),
            );
        }
    }
}
pub(super) fn ascii_thumbnail(frame: &mut crate::core::art::AsciiFrame) {
    const RAMP: &[u8] = b".:~-+*=#%@";
    for cell in &mut frame.cells {
        let bottom = cell.bg.take().unwrap_or(cell.fg);
        let avg = |a: u8, b: u8| a.midpoint(b);
        cell.fg = crate::core::art::Rgb::new(
            avg(cell.fg.r, bottom.r),
            avg(cell.fg.g, bottom.g),
            avg(cell.fg.b, bottom.b),
        );
        let lum = usize::from(cell.fg.r) * 3 + usize::from(cell.fg.g) * 6 + usize::from(cell.fg.b);
        cell.ch = RAMP[lum * RAMP.len() / 2560] as char;
    }
}
fn spark(audio: &crate::core::fft::AnalysisFrame, w: usize) -> String {
    let glyphs = ['▁', '▂', '▃', '▄', '▅', '▆', '▇', '█'];
    (0..w)
        .map(|i| {
            let band = audio.bands[i * audio.bands.len() / w];
            glyphs[(band.clamp(0., 1.) * 7.).round() as usize]
        })
        .collect()
}
pub(super) fn library(a: &mut App) {
    a.ytm.expanded = false;
    a.show_split();
    a.hitboxes.invalidate();
}
pub(super) fn toggle_player(a: &mut App) {
    if a.view_mode == PlayerView::Split {
        a.view_mode = PlayerView::SideLyrics;
        a.ytm.expanded = a.active_tab == SourceTab::Yandex;
        a.hitboxes.invalidate();
    } else {
        library(a)
    }
}
pub(super) fn cycle_layout(a: &mut App) {
    match a.view_mode {
        PlayerView::Split => return toggle_player(a),
        PlayerView::SideLyrics => a.view_mode = PlayerView::CoverLyrics,
        PlayerView::CoverLyrics => a.view_mode = PlayerView::CoverOnly,
        PlayerView::CoverOnly => return library(a),
    }
    if let Some(mode) = a.view_mode.zen_layout() {
        a.config.zen_layout = mode;
        a.persist_config();
    }
    a.hitboxes.invalidate();
}
fn player(f: &mut Frame, a: &mut App, r: Rect) {
    transport(f, a, r, true)
}
fn transport(f: &mut Frame, a: &mut App, r: Rect, compact: bool) {
    let ac = accent(a);
    let live = a.snapshot.state == TransportState::Playing;
    put(f, row(r, 0), &"─".repeat(r.width as usize), st(EDGE));
    let side = r.height - 1;
    let art = Rect::new(r.x + 1, r.y + 1, side * 2, side);
    if compact {
        if a.current_track().is_some() {
            if !request_cover(a, art, Surface::Compact, a.config.cover_mode) {
                a.cover.render(
                    art.width as usize,
                    art.height as usize,
                    a.config.cover_mode,
                    a.graphics.caps().effective(a.config.glyph_palette),
                    a.analyzer.frame().bass,
                    None,
                );
                f.render_widget(
                    AsciiFrameWidget {
                        frame: &a.cover.frame,
                    },
                    art,
                )
            }
        } else {
            f.render_widget(Block::default().style(st(ac).bg(ON)), art);
            put(
                f,
                cut(row(art, side / 2), side - 1, 3),
                ">_",
                bold(Color::Rgb(255, 215, 58)),
            );
        }
        a.hitboxes.add(art, Hit::PlayerView)
    }
    let start = if compact { art.width + 3 } else { 1 };
    let deck = cut(r, start, r.width - start - 1);
    let (name, artist) = a.current_track().map_or(
        ("Выбери трек", "Поиск по клавише /"),
        |m| (m.title.as_str(), m.artist.as_str()),
    );
    let title = if side >= 6 {
        name.to_owned()
    } else {
        format!("{name}  ·  {artist}")
    };
    let textw = deck.width - 36;
    put(
        f,
        cut(row(deck, 1), 0, textw),
        &super::extra::title(a, &title, textw),
        bold(WHITE),
    );
    if side >= 6 {
        put(f, cut(row(deck, 2), 0, textw), artist, st(DIM));
        let mut info = crate::fusion::format(a);
        if a.fusion.sleep.is_some() {
            info.push_str(&format!("  ◷ {}", a.fusion.sleep_label()))
        }
        put(f, cut(row(deck, 2), textw + 1, 35), &info, st(ac));
    }
    link(
        f,
        a,
        cut(row(deck, 1), textw + 1, 11),
        &focus::glyph(a),
        st(ac),
        Hit::GlyphMode,
    );
    let textw_actions = textw + 12;

    a.hitboxes.add(cut(row(deck, 1), 0, textw), Hit::PlayerView);
    link(
        f,
        a,
        cut(row(deck, 1), textw_actions + 1, 11),
        "⇧A Артист",
        st(PINK),
        Hit::Artist(true),
    );
    link(
        f,
        a,
        cut(row(deck, 1), textw_actions + 12, 12),
        if compact {
            "F Плеер ↗"
        } else {
            "F Назад"
        },
        st(ac),
        Hit::PlayerView,
    );
    let y = if side >= 6 { 3 } else { 2 };
    let duration = a.snapshot.duration_ms.filter(|ms| *ms > 0);
    let cur = a.snapshot.position_ms;
    let line = row(deck, y);
    put(f, cut(line, 0, 8), &format_time_ms(cur), st(DIM));
    let end = duration
        .map(format_time_ms)
        .unwrap_or_else(|| "–:––".into());
    put(f, cut(line, line.width - 7, 7), &end, st(DIM));
    let bar = cut(line, 8, line.width - 17);
    let n = bar.width as usize - 1;
    let played = duration
        .filter(|t| *t > 0)
        .map_or(0, |t| (cur.min(t) as u128 * n as u128 / t as u128) as usize);
    if a.fusion.settings.flat_progress || duration.is_none() {
        put(f, bar, &"─".repeat(n + 1), st(EDGE));
        put(f, bar, &format!("{}●", "━".repeat(played)), st(ac));
    } else {
        let peaks = a.fusion.plus.progress(n + 1);
        put(f, bar, &peaks, st(EDGE));
        put(
            f,
            bar,
            &format!("{}●", peaks.chars().take(played).collect::<String>()),
            st(ac),
        )
    }
    if duration.is_some() && a.snapshot.seekable {
        a.hitboxes.add(bar, Hit::Progress)
    }
    let line = row(deck, y + 1);
    let icons = super::icons::ControlIcons::for_set(a.config.icon_set);
    for (i, (label, action)) in [
        (icons.previous, Hit::Previous),
        (if live { "||" } else { icons.play }, Hit::PlayPause),
        (icons.next, Hit::Next),
        (icons.shuffle(a.config.shuffle), Hit::Shuffle),
        (icons.repeat(a.config.repeat), Hit::Repeat),
        ("-10", Hit::Back10),
        ("+10", Hit::Forward10),
    ]
    .into_iter()
    .enumerate()
    {
        let style = if i == 1 {
            bold(INK).bg(ac)
        } else if i == 3 && a.config.shuffle
            || i == 4 && a.config.repeat != crate::core::types::RepeatMode::Off
        {
            bold(PINK)
        } else {
            bold(WHITE)
        };
        let slot = cut(line, i as u16 * 5, 4);
        f.render_widget(Paragraph::new(label).centered().style(style), slot);
        a.hitboxes.add(slot, action);
    }
    super::player_pane::draw_volume(f, a, cut(line, 36, 12));
    put(
        f,
        cut(line, 49, 6),
        &format!("{:>3}%", (a.config.volume * 100.).round()),
        st(DIM),
    );
    let w = deck.width.saturating_sub(56).min(40);
    let x = deck.width - w;
    let audio = a.analyzer.frame();
    let s = spark(audio, w as usize);
    for (i, c) in s.chars().enumerate() {
        let t = i as f32 / w as f32;
        let col = if live {
            Color::Rgb(
                (253. - 196. * t) as u8,
                (122. + 105. * t) as u8,
                (189. + 58. * t) as u8,
            )
        } else {
            EDGE
        };
        put(f, cut(line, x + i as u16, 1), &c.to_string(), st(col))
    }
    if side >= 6 {
        let caption = if let crate::core::lyrics::LyricsState::Synced { lines, .. } = &a.lyrics {
            a.lyrics
                .active_synced_index(cur)
                .and_then(|i| lines.get(i))
                .map(|l| l.text.as_str())
        } else {
            None
        };
        put(
            f,
            row(deck, side),
            caption.unwrap_or(
                "Ctrl+K Команды    6 ECHO    7 История    8 Таймер    9 Пульт    T Очередь    X Визуализации",
            ),
            st(if caption.is_some() { PINK } else { DIM }),
        );
        if caption.is_some() {
            a.hitboxes.add(row(deck, side), Hit::Lyrics)
        }
    }
}
