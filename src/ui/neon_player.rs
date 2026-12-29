//! Expanded player and queue share the same playback state as the catalogue.
use super::*;
use crate::{
    core::lyrics::LyricsState,
    ui::{cover_pane, zen_view},
};

pub(super) fn glyph(a: &App) -> String {
    let g = a.config.glyph_palette;
    if g != a.graphics.caps().effective(g) {
        "G HD→Pixel".into()
    } else {
        format!("G {}", g.display_name())
    }
}

pub(super) fn queue(f: &mut Frame, a: &mut App, r: Rect) {
    let ac = accent(a);
    let focus = a.studio.drawer_focus;
    let n = a.queue.len();
    let bg = Color::Rgb(15, 18, 31);
    f.render_widget(Block::default().style(st(WHITE).bg(bg)), r);
    let inner = cut(r, 2, r.width - 3);
    for y in 0..r.height {
        put(
            f,
            cut(row(r, y), 0, 1),
            "│",
            st(if focus { ac } else { EDGE }),
        );
    }
    let top = row(inner, 0);
    put(
        f,
        top,
        &format!("Очередь · {n}"),
        bold(if focus { ac } else { WHITE }),
    );
    put(f, cut(top, top.width - 4, 4), "T  ×", st(PINK));
    let rows = Rect::new(inner.x, inner.y + 2, inner.width, inner.height - 5);
    a.studio.drawer_rect = r;
    a.studio.drawer_rows = rows;
    let count = usize::from(rows.height);
    let sel = a.studio.selected.min(n.saturating_sub(1));
    a.studio.selected = sel;
    let start = a
        .studio
        .drawer_scroll
        .min(n.saturating_sub(count))
        .clamp((sel + 1).saturating_sub(count), sel);
    a.studio.drawer_scroll = start;
    for y in 0..rows.height {
        let i = start + usize::from(y);
        let style = if i == sel && n > 0 && focus {
            bold(PINK).bg(ON)
        } else if a.queue.position() == Some(i) {
            bold(ac)
        } else {
            st(WHITE)
        };
        put(f, row(rows, y), &studio::queue_row(a, i), style);
    }
    for (i, s) in [
        "Shift+↑↓ двигать   Del убрать",
        if focus {
            "↑↓ выбор · Enter играть"
        } else {
            "Tab для выбора трека"
        },
        if focus {
            "Esc закрыть · мышь ↕"
        } else {
            "T закрыть очередь"
        },
    ]
    .iter()
    .enumerate()
    {
        put(
            f,
            row(inner, inner.height - 3 + i as u16),
            s,
            st(if i == 2 { ac } else { DIM }),
        );
    }
}
pub(super) fn draw(f: &mut Frame, a: &mut App, r: Rect, drawer: u16) {
    a.ytm.thumbnails.visible(&[], &[], false);
    let ac = accent(a);
    let [header, bar, body, deck, foot] =
        Layout::vertical([Length(2), Length(2), Min(1), Length(5), Length(1)]).areas(r);
    let top = row(header, 0);
    link(
        f,
        a,
        cut(top, 1, 13),
        "‹ Esc Назад",
        bold(PINK),
        Hit::ReturnToLibrary,
    );
    let title = if let Some(t) = a.current_track() {
        format!("{}  ·  {}", t.title, t.artist)
    } else {
        "Сейчас играет".into()
    };
    put(
        f,
        cut(top, 15, top.width - 41),
        &crate::ui::extra::title(a, &title, top.width - 41),
        bold(WHITE),
    );
    link(
        f,
        a,
        cut(top, top.width - 24, 12),
        "T Очередь",
        st(ac),
        Hit::Queue,
    );
    link(
        f,
        a,
        cut(top, top.width - 12, 11),
        "U Студия",
        st(ac),
        Hit::Studio,
    );
    put(
        f,
        row(header, 1),
        &"─".repeat(header.width as usize),
        st(EDGE),
    );
    let mut buttons = cover_pane::mode_buttons(a, format!("Tab {}", a.view_mode.label()));
    buttons[0].1 = Hit::CycleLayout;
    buttons[2].0 = glyph(a);
    let bar = cut(bar, 1, bar.width - 2);
    cover_pane::draw_mode_bar(f, a, bar, &buttons);
    let appearance = a.fusion.settings.appearance;
    let [canvas, q] = if appearance.queue_left {
        let [q, canvas] = Layout::horizontal([Length(drawer), Min(1)]).areas(body);
        [canvas, q]
    } else {
        Layout::horizontal([Min(1), Length(drawer)]).areas(body)
    };
    if drawer > 0 {
        queue(f, a, q)
    }
    let canvas = cut(canvas, 1, canvas.width - 2);
    match a.view_mode {
        PlayerView::CoverLyrics => zen_view::draw_cover_and_lyrics(f, a, canvas),
        PlayerView::CoverOnly => zen_view::draw_centered_cover(f, a, canvas),
        _ => {
            let [art, gap, text] =
                Layout::horizontal([Percentage(46), Length(3), Min(1)]).areas(canvas);
            let (art, text) = if appearance.flip {
                (text, art)
            } else {
                (art, text)
            };
            cover_pane::draw(f, a, art);
            for y in 0..gap.height {
                put(f, cut(row(gap, y), 1, 1), "│", st(EDGE))
            }
            lyrics(f, a, text);
        }
    }
    // No second raster or tiny cover when the full-size one is already visible.
    super::transport(f, a, deck, false);
    let tip = if a.studio.drawer && a.studio.drawer_focus {
        " ↑↓ очередь    Tab к обложке    Shift+↑↓ двигать    T закрыть"
    } else if a.studio.drawer {
        " ↑↓ громкость    Tab в очередь    T закрыть очередь    X визуализации"
    } else {
        " ↑↓ громкость   F назад   Tab вид   G обложка   V эффект   E спектр   X визуал"
    };
    put(
        f,
        foot,
        a.status_msg.as_ref().map_or(tip, |(s, _)| s.as_str()),
        st(if a.status_msg.is_some() { PINK } else { DIM }),
    );
}
fn lyrics(f: &mut Frame, a: &mut App, r: Rect) {
    let ac = accent(a);
    let pos = a.snapshot.position_ms;
    let current = a.lyrics.active_synced_index(pos);
    let (len, index, synced) = match &a.lyrics {
        LyricsState::Synced { lines, .. } => (lines.len(), current.unwrap_or(0), true),
        LyricsState::Plain { lines, .. } => (lines.len(), a.lyrics_scroll, false),
        _ => (0, 0, false),
    };
    let caption = if synced && a.snapshot.seekable {
        "// ТЕКСТ  ·  нажми строку"
    } else if len > 0 && !synced {
        "// ТЕКСТ  ·  J/K"
    } else {
        "// ТЕКСТ"
    };
    put(f, row(r, 0), caption, bold(ac));
    if len == 0 {
        let y = r.height.saturating_sub(5) / 2;
        zen_view::draw_side_focused_lyrics(f, a, Rect::new(r.x, r.y + y, r.width, 5.min(r.height)));
        return;
    }
    let body = Rect::new(r.x, r.y + 2, r.width, r.height - 2);
    a.hitboxes.add(body, Hit::LyricsScroll);
    let center = body.height / 2;
    let step = if body.height >= 17 { 2 } else { 1 };
    for y in 0..body.height {
        let delta = isize::try_from(y).unwrap() - center as isize;
        if delta % step != 0 {
            continue;
        }
        let Some(i) = index.checked_add_signed(delta / step).filter(|&i| i < len) else {
            continue;
        };
        let rect = row(body, y);
        let active = i == index && (!synced || current.is_some());
        let target = cut(rect, 2, rect.width.saturating_sub(2));
        if active {
            f.render_widget(Block::default().style(st(WHITE).bg(ON)), rect);
            put(f, cut(rect, 0, 1), "▌", bold(PINK));
        }
        let color = if active {
            bold(WHITE)
        } else if delta.abs() <= step * 2 {
            st(DIM)
        } else {
            st(Color::Rgb(111, 124, 153))
        };
        match &a.lyrics {
            LyricsState::Synced { lines, .. } => {
                if active {
                    let line =
                        zen_view::build_active_word_line(lines, i, pos, a.snapshot.duration_ms, ac);
                    f.render_widget(Paragraph::new(line), target);
                } else {
                    put(f, target, &lines[i].text, color)
                }
                if a.snapshot.seekable {
                    a.hitboxes.add(rect, Hit::SeekLine(lines[i].time_ms))
                }
            }
            LyricsState::Plain { lines, .. } => put(f, target, &lines[i], color),
            _ => {}
        }
    }
}
