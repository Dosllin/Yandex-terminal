use crate::app::App;
use crate::core::art::AsciiFrame;
use crate::core::types::CoverMode;
use crate::core::ytm::model::{BrowseTarget, YtmItem};
use crate::core::ytm::thumbnails::{LARGE_SIDE, SMALL_SIDE};
use crate::ui::art_widget::AsciiFrameWidget;
use crate::ui::hitboxes::HitAction;
use crate::ui::icons::{cells, fit_cells};
use crate::ui::terminal_graphics::{PlacementRequest, RasterSource, Surface};
use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Paragraph};

const ACCENT: Color = Color::Rgb(255, 125, 139);
const DIM: Color = Color::Rgb(150, 161, 181);
const EDGE: Color = Color::Rgb(56, 64, 82);
const PLACEHOLDER: Color = Color::Rgb(31, 37, 51);

pub fn draw(frame: &mut Frame, app: &mut App, area: Rect) {
    let [tabs, area] = Layout::vertical([Constraint::Length(1), Constraint::Min(0)]).areas(area);
    let library = app.in_music_library();
    let settings = app.ytm.current.target == BrowseTarget::WaveSettings;
    let mut x = tabs.x;
    for (label, action, active) in [
        (" F1 Главная ", HitAction::YtmHome, !library && !settings),
        (" F3 Моя музыка ", HitAction::YtmLibrary, library),
        (" W Настроить волну ", HitAction::WaveSettings, settings),
        (" A К артисту ", HitAction::Artist(false), false),
        #[cfg(windows)]
        (" X Визуализации ", HitAction::Show, false),
    ] {
        let w = cells(label);
        if x + w > tabs.right() || tabs.is_empty() {
            break;
        }
        draw_action(
            frame,
            app,
            Rect::new(x, tabs.y, w, 1),
            label,
            action,
            active,
        );
        x += w;
    }
    let home = app.ytm.current.target == BrowseTarget::Home;
    let back = !home && app.ytm.can_go_back();
    let moods = !home && !app.ytm.moods().is_empty();
    let status = app
        .ytm
        .playback_error
        .as_deref()
        .or(app.ytm.account.pending().then_some("Запрос аккаунта…"))
        .or(app.ytm.pagination_status.message())
        .or(app.status_msg.as_ref().map(|(message, _)| message.as_str()))
        .or(Some(if app.ytm.account.session.guest() {
            "F6 Войти в Яндекс · / Поиск"
        } else {
            "F4 Лайки · F7 Волна · M По треку · Shift+A Артист в плеере · +/- Звук"
        }));
    let [search, hero, page, mood_row, grid, footer] = Layout::vertical([
        Constraint::Length(3),
        Constraint::Length(if home { 3 } else { 0 }),
        Constraint::Length(u16::from(!home)),
        Constraint::Length(u16::from(moods)),
        Constraint::Min(0),
        Constraint::Length(u16::from(status.is_some())),
    ])
    .areas(area);

    if let Some(message) = status {
        frame.render_widget(Paragraph::new(message).style(Style::new().fg(DIM)), footer);
    }
    draw_search(
        frame,
        app,
        centered(search, area.width.saturating_mul(55) / 100),
    );
    let search_rect = centered(search, area.width.saturating_mul(55) / 100);
    if search.right().saturating_sub(search_rect.right()) >= 15 && search.height >= 2 {
        let rect = Rect::new(search.right() - 15, search.y + 1, 15, 1);
        frame.render_widget(
            Paragraph::new("F5 Действия").style(Style::new().fg(ACCENT)),
            rect,
        );
        app.hitboxes.add(rect, HitAction::YtmCollections);
    }
    if home {
        draw_wave(frame, app, centered(hero, 24));
    } else {
        if back {
            let rect = Rect::new(page.x, page.y, 9, page.height).intersection(page);
            frame.render_widget(
                Paragraph::new("Esc Назад").style(Style::new().fg(ACCENT)),
                rect,
            );
            app.hitboxes.add(rect, HitAction::YtmBack);
        }
        let title = match &app.ytm.current.target {
            BrowseTarget::Search(query) => query.as_str(),
            _ if app.ytm.current.page.title.is_empty() => app
                .ytm
                .current
                .page
                .shelves
                .get(app.ytm.current.shelf)
                .map_or("", |shelf| shelf.title.as_str()),
            _ => app.ytm.current.page.title.as_str(),
        };
        let rect = Rect::new(
            page.x + page.width.min(10),
            page.y,
            page.width.saturating_sub(10),
            page.height,
        );
        frame.render_widget(Paragraph::new(title).style(Style::new().fg(DIM)), rect);
    }
    if moods {
        draw_moods(frame, app, mood_row);
    }
    if let Some(message) = app.ytm.current.status.message() {
        frame.render_widget(
            Paragraph::new(message)
                .centered()
                .style(Style::new().fg(DIM)),
            grid,
        );
        app.ytm.thumbnails.visible(&[], &[], false);
    } else if app.ytm.current.target.needs_account()
        && matches!(
            app.ytm.account.session,
            crate::core::ytm::session::Session::Guest
        )
    {
        let link = centered(
            Rect::new(grid.x, grid.y, grid.width, grid.height.min(1)),
            40,
        );
        frame.render_widget(
            Paragraph::new("Войти в аккаунт · Настройки")
                .centered()
                .style(Style::new().fg(ACCENT)),
            link,
        );
        app.hitboxes.add(link, HitAction::YtmOpenSettings);
        app.ytm.thumbnails.visible(&[], &[], false);
    } else if !library_notice(frame, app, grid) {
        draw_grid(frame, app, grid);
    }
}

/// Shares the same diagnosis and sign-in action across list, tiles and classic.
pub(super) fn library_notice(frame: &mut Frame, app: &mut App, area: Rect) -> bool {
    let p = &app.ytm.current;
    if !app.ytm.account.session.signed_in()
        || !matches!(p.status, crate::core::ytm::model::YtmShelfStatus::Ready)
    {
        return false;
    }
    if p.target != BrowseTarget::Likes || p.grid_len() != 0 {
        return false;
    }
    app.ytm.thumbnails.visible(&[], &[], false);
    let account = app.ytm.account.session.profile_label();
    for (i, (s, action)) in [
        ("В этом профиле нет любимых треков", None),
        (account.as_str(), None),
        ("F4  Обновить список", Some(HitAction::Likes)),
        (
            "F6  Выбрать другой аккаунт Яндекса",
            Some(HitAction::YtmLogin),
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let y = area.y + i as u16 + u16::from(area.height >= 6);
        if y >= area.bottom() {
            break;
        }
        let rect = Rect::new(area.x, y, area.width, 1);
        let style = Style::new().fg(if action.is_some() { ACCENT } else { DIM });
        frame.render_widget(Paragraph::new(fit_cells(s, area.width)).style(style), rect);
        if let Some(hit) = action {
            app.hitboxes.add(rect, hit)
        }
    }
    true
}

fn centered(area: Rect, width: u16) -> Rect {
    let width = width.min(area.width);
    Rect::new(
        area.x + (area.width - width) / 2,
        area.y,
        width,
        area.height,
    )
}

pub(super) fn draw_search(frame: &mut Frame, app: &mut App, area: Rect) {
    let search = &app.ytm.search;
    let text = if app.search_focused {
        let (before, after) = search.visible_parts(area.width.saturating_sub(6));
        Line::from(vec![
            Span::raw(" / "),
            Span::raw(before),
            Span::styled("▌", Style::new().fg(ACCENT)),
            Span::raw(after),
        ])
    } else if search.as_str().is_empty() {
        Line::styled(
            if app.in_music_library() {
                " / поиск… сначала в любимых"
            } else {
                " / поиск…   @исполнитель"
            },
            Style::new().fg(DIM),
        )
    } else {
        Line::from(format!(" / {}", search.as_str()))
    };
    let border = if app.search_focused { ACCENT } else { EDGE };
    frame.render_widget(
        Paragraph::new(text).block(Block::bordered().border_style(Style::new().fg(border))),
        area,
    );
    app.hitboxes.add(area, HitAction::Search);
}

fn draw_wave(frame: &mut Frame, app: &mut App, area: Rect) {
    let focused = app.ytm.current.wave_focused && !app.search_focused;
    let style = Style::new().fg(ACCENT).add_modifier(Modifier::BOLD);
    let border = Style::new().fg(if focused { ACCENT } else { EDGE });
    let button = Paragraph::new("▶ Моя волна")
        .centered()
        .style(style)
        .block(Block::bordered().border_style(border));
    frame.render_widget(button, area);
    app.hitboxes.add(area, HitAction::YtmWave);
}

pub(super) fn draw_moods(frame: &mut Frame, app: &mut App, area: Rect) {
    if area.height == 0 || area.width < 8 {
        return;
    }
    let offset = app.ytm.current.mood_scroll;
    if offset > 0 {
        draw_action(
            frame,
            app,
            Rect::new(area.x, area.y, 3, 1),
            " ‹ ",
            HitAction::YtmMoodScroll(-1),
            false,
        );
    }
    let moods = app
        .ytm
        .moods()
        .iter()
        .skip(offset)
        .enumerate()
        .map(|(index, chip)| {
            (
                offset + index,
                chip.label.clone(),
                app.ytm.current.mood.as_ref() == Some(&chip.target),
            )
        })
        .collect::<Vec<_>>();
    let mut x = area.x + 3;
    let right = area.right() - 3;
    for (index, label, active) in moods {
        let width = cells(&label).saturating_add(2);
        if x + width > right && x > area.x + 3 {
            draw_action(
                frame,
                app,
                Rect::new(right, area.y, 3, 1),
                " › ",
                HitAction::YtmMoodScroll(1),
                false,
            );
            break;
        }
        let rect = Rect::new(x, area.y, width.min(right - x), 1);
        draw_action(
            frame,
            app,
            rect,
            &format!(" {label} "),
            HitAction::YtmMood(index),
            active,
        );
        x += rect.width;
    }
}

fn draw_action(
    frame: &mut Frame,
    app: &mut App,
    rect: Rect,
    label: &str,
    action: HitAction,
    selected: bool,
) {
    let style = if selected {
        Style::new().fg(ACCENT).add_modifier(Modifier::BOLD)
    } else {
        Style::new().fg(DIM)
    };
    frame.render_widget(Paragraph::new(label).style(style), rect);
    app.hitboxes.add(rect, action);
}

pub(super) fn draw_grid(frame: &mut Frame, app: &mut App, area: Rect) {
    let large = area.width >= 100 && area.height >= 21;
    let side = if large { LARGE_SIDE } else { SMALL_SIDE };
    let columns = (area.width / 15).clamp(1, 5);
    let slot = (area.width / columns).min(24);
    let show_art =
        app.ytm.current.target != BrowseTarget::WaveSettings && area.height >= 6 && slot > side;
    let cover_height = if show_art { side / 2 } else { 0 };
    let card_height = cover_height + 2;
    let gap = u16::from(show_art && area.height > card_height * 2);
    let stride = card_height + gap;
    let rows = area.height.saturating_add(gap) / stride;
    let grid = centered(area, slot * columns);
    let columns = usize::from(columns);
    let current = &mut app.ytm.current;
    let count = current.grid_len();
    let total_rows = count.div_ceil(columns);
    let selected_row = current.grid_index() / columns;
    let rows = usize::from(rows);
    current.grid_columns = columns;
    if count == 0 && !area.is_empty() {
        frame.render_widget(
            Paragraph::new("Здесь пока нет треков · Esc назад")
                .centered()
                .style(Style::new().fg(DIM)),
            area,
        );
    }
    if rows == 0 || count == 0 {
        app.ytm.thumbnails.visible(&[], &[], false);
        return;
    }
    current.grid_scroll = current
        .grid_scroll
        .min(total_rows.saturating_sub(rows))
        .clamp((selected_row + 1).saturating_sub(rows), selected_row);
    let start = current.grid_scroll * columns;
    let visible: Vec<_> = (start..(start + rows * columns).min(count))
        .map(|index| current.grid_card(index).unwrap())
        .collect();
    let urls: Vec<_> = visible
        .iter()
        .filter_map(|&(shelf, card)| {
            show_art
                .then(|| current.page.shelves[shelf].items[card].thumbnail_url())
                .flatten()
        })
        .collect();
    let end = (start + rows * columns).min(count);
    let nearby: Vec<_> = (end..(end + columns).min(count))
        .chain(start.saturating_sub(columns)..start)
        .filter_map(|index| {
            let (shelf, card) = current.grid_card(index)?;
            show_art
                .then(|| current.page.shelves[shelf].items[card].thumbnail_url())
                .flatten()
        })
        .collect();
    let covers = app.ytm.thumbnails.visible(&urls, &nearby, large);
    let mut covers = covers.iter();

    for (index, (shelf, card)) in visible.into_iter().enumerate() {
        let item = &current.page.shelves[shelf].items[card];
        let art = if show_art && item.thumbnail_url().is_some() {
            covers.next().and_then(Option::as_deref)
        } else {
            None
        };
        let rect = Rect::new(
            grid.x + (index % columns) as u16 * slot,
            grid.y + (index / columns) as u16 * stride,
            slot.saturating_sub(1),
            card_height,
        );
        let selected = !current.wave_focused
            && !app.search_focused
            && current.shelf == shelf
            && current.card() == card;
        let cover = centered(
            Rect {
                height: cover_height,
                ..rect
            },
            cover_height * 2,
        );
        let ready = app.graphics.enabled()
            && art.is_some_and(|art| {
                app.graphics.request(PlacementRequest {
                    surface: Surface::Card(shelf, card),
                    rect: cover,
                    texture_key: art.id,
                    source: RasterSource::Thumbnail(art.rgba.clone()),
                    mode: CoverMode::StaticGlow,
                    angle: 0.0,
                })
            });
        let blocks = art.filter(|_| !ready).map(|art| &art.half_blocks);
        let converted = blocks
            .filter(|_| {
                app.studio.opts.neon
                    && app.config.glyph_palette == crate::core::types::GlyphPalette::Ascii
            })
            .map(|b| {
                let mut ascii = AsciiFrame {
                    width: b.width,
                    height: b.height,
                    cells: b.cells.clone(),
                };
                super::neon::ascii_thumbnail(&mut ascii);
                ascii
            });
        draw_card(
            frame,
            item,
            rect,
            cover,
            converted.as_ref().or(blocks),
            selected,
            ready,
            app.ytm.account.pending_for(item),
        );
        if let YtmItem::Collection {
            target: BrowseTarget::WaveOption { group, seed },
            title,
            ..
        } = item
            && app.config.wave_options.get(group) == Some(seed)
        {
            let label = format!("✓ {title}");
            frame.render_widget(
                Paragraph::new(fit_cells(&label, rect.width))
                    .centered()
                    .style(
                        Style::new()
                            .fg(if selected { ACCENT } else { Color::Green })
                            .add_modifier(Modifier::BOLD),
                    ),
                Rect::new(rect.x, rect.y, rect.width, 1),
            );
        }
        app.hitboxes.add(rect, HitAction::YtmCard(shelf, card));
    }
}

fn draw_card(
    frame: &mut Frame,
    item: &YtmItem,
    area: Rect,
    cover: Rect,
    art: Option<&AsciiFrame>,
    selected: bool,
    ready: bool,
    pending: bool,
) {
    if !ready && !cover.is_empty() {
        if let Some(art) = art {
            frame.render_widget(AsciiFrameWidget { frame: art }, cover);
        } else if let YtmItem::Collection { target, .. } = item
            && matches!(
                target,
                BrowseTarget::Likes
                    | BrowseTarget::Explore
                    | BrowseTarget::World
                    | BrowseTarget::Library
                    | BrowseTarget::WaveSettings
            )
        {
            let (pattern, color) = match target {
                BrowseTarget::Likes => (
                    ["0110110", "1111111", "0111110", "0011100", "0001000"],
                    ACCENT,
                ),
                BrowseTarget::Explore | BrowseTarget::World => (
                    ["0000001", "0000101", "0010101", "1010101", "1010101"],
                    Color::Rgb(255, 196, 95),
                ),
                _ => (
                    ["0011111", "0010001", "0010001", "0110011", "1100110"],
                    Color::Rgb(178, 154, 246),
                ),
            };
            frame.render_widget(Block::default().style(Style::new().bg(PLACEHOLDER)), cover);
            let scale = ((cover.width / 14).min(cover.height / 5)).max(1);
            if cover.width >= 14 && cover.height >= 5 {
                let x = cover.x + (cover.width - 14 * scale) / 2;
                let y = cover.y + (cover.height - 5 * scale) / 2;
                for (r, line) in pattern.iter().enumerate() {
                    for (i, bit) in line.bytes().enumerate() {
                        if bit == b'1' {
                            let pixel = Rect::new(
                                x + i as u16 * 2 * scale,
                                y + r as u16 * scale,
                                2 * scale,
                                scale,
                            );
                            frame.render_widget(
                                Block::default().style(Style::new().bg(color)),
                                pixel,
                            );
                        }
                    }
                }
            } else {
                frame.render_widget(
                    Paragraph::new("♪").centered().style(Style::new().fg(color)),
                    cover,
                );
            }
        } else {
            let glyph = if matches!(item, YtmItem::Track { .. }) {
                "♪"
            } else {
                "▤"
            };
            let mut rows = vec![Line::default(); usize::from(cover.height)];
            rows[usize::from(cover.height / 2)] = Line::from(glyph);
            frame.render_widget(
                Paragraph::new(rows)
                    .centered()
                    .style(Style::new().fg(DIM).bg(PLACEHOLDER)),
                cover,
            );
        }
    }
    let title_style = if selected {
        Style::new()
            .fg(ACCENT)
            .add_modifier(Modifier::BOLD | Modifier::UNDERLINED)
    } else {
        Style::new().fg(Color::White)
    };
    let meta = Rect::new(area.x, cover.bottom(), area.width, 2);
    frame.render_widget(
        Paragraph::new(vec![
            clip(item.title(), area.width, title_style),
            clip(
                if pending {
                    "Ожидает подтверждения…"
                } else {
                    item.subtitle()
                },
                area.width,
                Style::new().fg(DIM),
            ),
        ])
        .centered(),
        meta,
    );
}

fn clip(text: &str, width: u16, style: Style) -> Line<'_> {
    if cells(text) > width && width > 0 {
        Line::from(vec![
            Span::styled(fit_cells(text, width - 1), style),
            Span::styled("…", style),
        ])
    } else {
        Line::styled(text, style)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::AppConfig;
    use crate::core::types::{PlayerView, SourceTab};
    use crate::core::ytm::model::{YtmPage, YtmShelf, YtmShelfStatus, track};
    use crossterm::event::{
        Event, KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
    };
    use ratatui::{Terminal, backend::TestBackend};

    fn event(app: &mut App, key: KeyCode) {
        super::super::input::handle_event(app, Event::Key(KeyEvent::new(key, KeyModifiers::NONE)));
    }

    fn click(app: &mut App, action: HitAction) {
        let rect = app.hitboxes.target(&action).unwrap().rect;
        super::super::input::handle_event(
            app,
            Event::Mouse(MouseEvent {
                kind: MouseEventKind::Down(MouseButton::Left),
                column: rect.x,
                row: rect.y,
                modifiers: KeyModifiers::NONE,
            }),
        );
    }

    fn draw(terminal: &mut Terminal<TestBackend>, app: &mut App) -> String {
        terminal
            .draw(|frame| super::super::draw(frame, app))
            .unwrap();
        terminal
            .backend()
            .buffer()
            .content()
            .iter()
            .map(|cell| cell.symbol())
            .collect()
    }

    #[test]
    fn source_tabs_stay_in_place_and_home_renders_centered_controls_and_cover_grid() {
        for (width, height) in [(80, 24), (120, 36)] {
            let (mut app, _, _) = App::for_test(AppConfig::default());
            let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
            let tabs = |app: &App| {
                [SourceTab::Local, SourceTab::Yandex, SourceTab::Radio]
                    .map(|tab| app.hitboxes.target(&HitAction::Tab(tab)).unwrap().rect)
            };
            draw(&mut terminal, &mut app);
            let split_tabs = tabs(&app);
            assert_eq!(
                split_tabs,
                [
                    Rect::new(0, 0, 11, 1),
                    Rect::new(14, 0, 8, 1),
                    Rect::new(26, 0, 7, 1)
                ]
            );
            click(&mut app, HitAction::Tab(SourceTab::Radio));
            draw(&mut terminal, &mut app);
            assert_eq!(tabs(&app), split_tabs);
            click(&mut app, HitAction::Tab(SourceTab::Yandex));

            app.ytm.current.status = YtmShelfStatus::Ready;
            app.ytm.current.page = YtmPage {
                shelves: vec![YtmShelf {
                    title: "Recommendations".into(),
                    continuation: None,
                    items: (0..20)
                        .map(|card| {
                            track(
                                &format!("SampleID{card:03}"),
                                format!("Track {card}"),
                                "Artist".into(),
                                None,
                                None,
                                None,
                            )
                        })
                        .collect(),
                }],
                ..YtmPage::default()
            };
            app.ytm.current.cards = vec![0];
            let screen = draw(&mut terminal, &mut app);
            assert_eq!(tabs(&app), split_tabs);
            let header = terminal.backend().buffer().cell((14, 0)).unwrap();
            assert!(
                header
                    .modifier
                    .contains(Modifier::BOLD | Modifier::UNDERLINED)
            );
            for label in [
                "1 локальные",
                "2 яндекс",
                "3 радио",
                "поиск…",
                "▶ Моя волна",
                "Track 0",
                "Track 5",
            ] {
                assert!(screen.contains(label), "{width} {label}");
            }
            assert!(!screen.contains("Навигатор"));
            let target = |action| app.hitboxes.target(&action).unwrap().rect;
            let search = target(HitAction::Search);
            let wave = target(HitAction::YtmWave);
            for rect in [search, wave] {
                assert!((rect.x * 2 + rect.width).abs_diff(width) <= 1);
                assert_eq!(rect.height, 3);
            }
            assert_eq!(wave.y, search.bottom());
            let first = target(HitAction::YtmCard(0, 0));
            let second_row = target(HitAction::YtmCard(0, 5));
            let cover_h = if width == 80 {
                SMALL_SIDE / 2
            } else {
                LARGE_SIDE / 2
            };
            assert_eq!(first.height, cover_h + 2);
            assert!(second_row.y >= first.bottom());
            let cover = centered(
                Rect {
                    height: cover_h,
                    ..first
                },
                cover_h * 2,
            );
            assert_eq!(
                terminal
                    .backend()
                    .buffer()
                    .cell((cover.x, cover.y))
                    .unwrap()
                    .bg,
                PLACEHOLDER
            );
            assert!(second_row.bottom() < height - 2);

            event(&mut app, KeyCode::Enter);
            assert!(app.queue.current().is_none());
            assert!(app.status_msg.as_ref().unwrap().0.contains("F6"));
            let before = app.config.volume;
            event(&mut app, KeyCode::Down);
            assert_eq!(app.config.volume, before);
            assert!(!app.ytm.current.wave_focused);
            assert_eq!(app.ytm.current.card(), 0);
            event(&mut app, KeyCode::Right);
            event(&mut app, KeyCode::Down);
            assert_eq!(app.ytm.current.card(), 6);
            assert_eq!(app.config.volume, before);
            draw(&mut terminal, &mut app);
            click(&mut app, HitAction::YtmWave);
            assert!(app.status_msg.is_some());
            assert!(app.ytm.current.wave_focused);

            event(&mut app, KeyCode::Tab);
            assert_eq!(app.view_mode, PlayerView::Split);
            assert!(!app.showing_ytm());
            draw(&mut terminal, &mut app);
            assert_eq!(tabs(&app), split_tabs);
            event(&mut app, KeyCode::Char('f'));
            assert_eq!(app.view_mode, PlayerView::CoverLyrics);
            draw(&mut terminal, &mut app);
            assert!(
                app.hitboxes
                    .target(&HitAction::Tab(SourceTab::Yandex))
                    .is_none()
            );
            event(&mut app, KeyCode::Char('2'));
            assert!(app.showing_ytm());
            assert_eq!(app.ytm.current.card(), 6);
            draw(&mut terminal, &mut app);
            click(&mut app, HitAction::Search);
            assert!(app.search_focused);
            app.ytm.search.set("Example");
            event(&mut app, KeyCode::Enter);
            draw(&mut terminal, &mut app);
            assert_eq!(tabs(&app), split_tabs);
            assert_eq!(
                app.hitboxes.target(&HitAction::Search).unwrap().rect,
                search
            );
            click(&mut app, HitAction::YtmBack);
            assert_eq!(app.ytm.current.target, BrowseTarget::Home);
            event(&mut app, KeyCode::Char('/'));
            assert!(app.search_focused);
        }
    }
}
