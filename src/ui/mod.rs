pub(crate) mod appearance;
pub mod art_widget;
mod compact_player;
pub mod cover_pane;
mod extra;
pub mod hitboxes;
pub(crate) mod hub;
pub mod icons;
pub mod input;
pub mod keymap;
pub mod list_pane;
mod neon;
mod palette;
pub mod player_pane;
mod qr;
pub mod settings;
pub(crate) mod studio;
pub mod terminal_graphics;
pub mod text_input;
mod ytm_account;
mod ytm_view;
pub mod zen_view;

use crate::app::App;
use crate::core::types::{PlayerView, SourceTab};
use hitboxes::HitAction;
use ratatui::Frame;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Clear, Paragraph, Wrap};

pub fn draw(frame: &mut Frame, app: &mut App) {
    let area = frame.area();
    // On small terminals retain the full editor instead of an invisible drawer.
    if app.studio.drawer
        && !app.has_modal()
        && (!app.studio.opts.neon
            || area.width < 80
            || area.height < 22 + u16::from(app.playing_yandex_id().is_some()))
    {
        app.studio.drawer = false;
        app.studio.drawer_focus = false;
        app.studio.drag = None;
        app.studio.panel = Some(crate::studio::Panel::Queue);
        app.studio.scroll = app.studio.drawer_scroll;
    }
    app.hitboxes.begin_frame(area, app.has_modal());
    let context = terminal_graphics::FrameContext {
        area,
        tab: app.active_tab,
        view: app.view_mode,
        ytm: app.showing_ytm(),
        palette: app.config.glyph_palette,
    };
    let modal = app.has_modal();
    app.graphics.begin_frame(context, modal);
    if app.fusion.intro.is_some() && !app.has_modal() {
        extra::splash(frame, app);
        return;
    }
    let rating_height = u16::from(app.playing_yandex_id().is_some() && area.height >= 8);
    let [content, rating] =
        Layout::vertical([Constraint::Min(0), Constraint::Length(rating_height)]).areas(area);
    let [header, body] =
        Layout::vertical([Constraint::Length(1), Constraint::Min(0)]).areas(content);
    if neon::enabled(app, content) {
        neon::draw(frame, app, content);
    } else {
        if app.view_mode == PlayerView::Split || app.showing_ytm() {
            draw_source_header(frame, app, header);
        }
        if app.view_mode != PlayerView::Split || app.active_tab != SourceTab::Yandex {
            app.ytm.thumbnails.visible(&[], &[], false);
        }
        if app.showing_ytm() {
            let [content, player] =
                Layout::vertical([Constraint::Min(0), Constraint::Length(3)]).areas(body);
            ytm_view::draw(frame, app, content);
            compact_player::draw(frame, app, player);
        } else {
            let root_chunks = Layout::default()
                .direction(Direction::Vertical)
                .constraints([
                    Constraint::Min(10),   // Main content
                    Constraint::Length(1), // Thin divider
                    Constraint::Length(1), // Status / key hints
                ])
                .split(body);

            let main_area = root_chunks[0];
            let sep_area = root_chunks[1];
            let footer_area = root_chunks[2];

            if app.view_mode != PlayerView::Split {
                zen_view::draw(frame, app, main_area);
            } else {
                // Clean CLI split: left player (~42%), 3-col divider with subtle vertical line, right list (~58%)
                let cols = Layout::default()
                    .direction(Direction::Horizontal)
                    .constraints([
                        Constraint::Length(2),      // Left margin
                        Constraint::Percentage(40), // Player column
                        Constraint::Length(3),      // Subtle vertical separator
                        Constraint::Min(20),        // Library column
                        Constraint::Length(2),      // Right margin
                    ])
                    .split(main_area);

                player_pane::draw(frame, app, cols[1]);

                let vlines: Vec<Line> = (0..cols[2].height)
                    .map(|_| {
                        Line::from(Span::styled(
                            " │ ",
                            Style::default().fg(Color::Rgb(42, 46, 56)),
                        ))
                    })
                    .collect();
                frame.render_widget(Paragraph::new(vlines), cols[2]);

                list_pane::draw(frame, app, cols[3]);
            }

            // Subtle horizontal separator above footer
            let hline = "─".repeat(sep_area.width as usize);
            frame.render_widget(
                Paragraph::new(hline).style(Style::default().fg(Color::Rgb(42, 46, 56))),
                sep_area,
            );

            draw_footer(frame, app, footer_area);
        }
    }
    if rating_height > 0 {
        draw_playing_rating(frame, app, rating);
    }
    studio::tint(frame, app);
    if app.fusion.panel != 0 {
        extra::draw(frame, app)
    } else if let Some(panel) = app.studio.panel {
        studio::draw(frame, app, panel)
    } else if app.ytm.account.dialog.is_some() {
        ytm_account::draw(frame, app, area);
    } else if app.show_folder_picker {
        draw_folder_picker(frame, app, area);
    } else if app.show_settings {
        settings::draw_settings_overlay(frame, app, area);
    } else if app.show_help {
        if app.studio.opts.neon && area.width >= 80 && area.height >= 22 {
            neon::help(frame, area);
        } else {
            draw_help_overlay(frame, area, app.active_tab);
        }
    }
}

fn draw_playing_rating(frame: &mut Frame, app: &mut App, area: Rect) {
    let background = Color::Rgb(32, 34, 44);
    let [status, like, dislike] = Layout::horizontal([
        Constraint::Min(5),
        Constraint::Length(12),
        Constraint::Length(14),
    ])
    .areas(area);
    let text = if area.width >= 55 {
        format!(" Сейчас играет · {}", app.playing_rating_label())
    } else {
        app.playing_rating_label().to_owned()
    };
    frame.render_widget(
        Paragraph::new(text).style(Style::new().bg(background).fg(Color::White)),
        status,
    );
    for (rect, positive, label, color) in [
        (like, true, " L · Лайк", Color::Rgb(255, 154, 176)),
        (dislike, false, " D · Дизлайк", Color::Rgb(174, 184, 207)),
    ] {
        frame.render_widget(
            Paragraph::new(label).style(Style::new().bg(background).fg(color)),
            rect,
        );
        app.hitboxes.add(rect, HitAction::PlayingRating(positive));
    }
}

fn draw_source_header(frame: &mut Frame, app: &mut App, area: Rect) {
    let dim = Style::new().fg(Color::Rgb(150, 161, 181));
    let tabs = [
        (SourceTab::Local, "1 локальные", 0),
        (SourceTab::Yandex, "2 яндекс", 14),
        (SourceTab::Radio, "3 радио", 26),
    ];
    for (tab, label, offset) in tabs {
        let rect = Rect::new(
            area.x.saturating_add(offset),
            area.y,
            icons::cells(label),
            1,
        )
        .intersection(area);
        let style = if app.active_tab == tab {
            Style::new()
                .fg(Color::White)
                .add_modifier(Modifier::BOLD | Modifier::UNDERLINED)
        } else {
            dim
        };
        frame.render_widget(Paragraph::new(label).style(style), rect);
        app.hitboxes.add(rect, HitAction::Tab(tab));
    }

    let count = match app.active_tab {
        SourceTab::Local if app.scanning => format!("Скан: {}…", app.scanned_count),
        SourceTab::Local => app.visible_ids.len().to_string(),
        SourceTab::Yandex
            if app.ytm.current.status == crate::core::ytm::model::YtmShelfStatus::Loading =>
        {
            "Загрузка…".into()
        }
        SourceTab::Yandex => app.ytm.current.grid_len().to_string(),
        SourceTab::Radio if app.radio_busy => "Загрузка…".into(),
        SourceTab::Radio => app.radio_stations.len().to_string(),
    };
    let width = icons::cells(&count);
    let mut x = area.x + 36;
    for (label, action) in [
        ("U Студия", HitAction::Studio),
        ("T Очередь", HitAction::Queue),
        ("Shift+M Мини", HitAction::Mini),
    ] {
        let w = icons::cells(label);
        if x + w + 2 + width > area.right() {
            break;
        }
        let rect = Rect::new(x, area.y, w, 1);
        frame.render_widget(
            Paragraph::new(label).style(Style::new().fg(studio::accent(app))),
            rect,
        );
        app.hitboxes.add(rect, action);
        x += w + 3;
    }
    if area.width >= 35_u16.saturating_add(width) {
        let rect = Rect::new(area.right() - width, area.y, width, area.height);
        frame.render_widget(Paragraph::new(count).style(dim), rect);
    }
}

fn draw_footer(frame: &mut Frame, app: &App, area: Rect) {
    let status = app
        .config_save_error
        .as_deref()
        .or_else(|| app.status_msg.as_ref().map(|(message, _)| message.as_str()));
    let text = if let Some(msg) = status {
        Line::from(vec![
            Span::styled(
                "  ! ",
                Style::default()
                    .fg(Color::Yellow)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(msg, Style::default().fg(Color::Yellow)),
        ])
    } else {
        let out_info = app
            .snapshot
            .output_format
            .as_ref()
            .map(|o| {
                format!(
                    "{} · {:.1}kHz",
                    o.device_name,
                    o.sample_rate as f32 / 1000.0
                )
            })
            .unwrap_or_else(|| {
                #[cfg(windows)]
                {
                    "WASAPI".to_string()
                }
                #[cfg(not(windows))]
                {
                    "ALSA".to_string()
                }
            });
        let key = Style::default().fg(Color::Rgb(190, 198, 212));
        let dim = Style::default().fg(Color::Rgb(100, 108, 122));
        Line::from(vec![
            Span::styled("  space", key),
            Span::styled(" пауза  ", dim),
            Span::styled("←/→", key),
            Span::styled(" ±10с  ", dim),
            Span::styled("n/p", key),
            Span::styled(" трек  ", dim),
            Span::styled("tab", key),
            Span::styled(" вид  ", dim),
            #[cfg(windows)]
            Span::styled("x", key),
            #[cfg(windows)]
            Span::styled(" шоу  ", dim),
            Span::styled("v/g/e", key),
            Span::styled(" арт  ", dim),
            Span::styled("/ .", key),
            Span::styled(" поиск  ", dim),
            Span::styled("o", key),
            Span::styled(" цап/настр  ", dim),
            Span::styled("? ,", key),
            Span::styled(" справка  ", dim),
            Span::styled("q", key),
            Span::styled(" выход   ", dim),
            Span::styled(out_info, dim),
        ])
    };
    frame.render_widget(Paragraph::new(text), area);
}

fn draw_help_overlay(frame: &mut Frame, area: Rect, tab: SourceTab) {
    let popup = centered_rect(64, 68, area);
    frame.render_widget(Clear, popup);
    let rule = "─".repeat(popup.width as usize);
    let dim = Style::default().fg(Color::Rgb(110, 118, 132));
    let key = Style::default()
        .fg(Color::White)
        .add_modifier(Modifier::BOLD);

    let lines = vec![
        Line::from(Span::styled(&rule, dim)),
        Line::from(Span::styled("  ECHO — управление", key)),
        Line::from(Span::styled(&rule, dim)),
        Line::from(""),
        if tab == SourceTab::Yandex {
            Line::from("  F1–F4  Главная / Чарт / Моя музыка / Лайки")
        } else {
            Line::from("  1 / 2 / 3         локальные / яндекс / радио")
        },
        #[cfg(windows)]
        Line::from("  X  шоу на весь экран · 1–9 сцены · R авто · Esc назад"),
        #[cfg(windows)]
        Line::from("  Ctrl+Alt+PgUp/PgDn  треки · Ctrl+Alt+Home пауза"),
        #[cfg(windows)]
        Line::from("  4  Неон / Классика · 5  Список / компактный / плитки"),
        Line::from("  U  Студия · T очередь · Shift+M мини-плеер · X затем K караоке"),
        Line::from("  I  проверка медиаклавиш · Y включить/отключить"),
        Line::from("  enter / 2×клик    воспроизвести выбранный трек"),
        Line::from("  space             пауза / продолжить"),
        Line::from("  L / D             лайк / дизлайк звучащей песни · повтор снимает оценку"),
        Line::from("  Esc / Backspace   назад · также Alt+←"),
        Line::from("  ← / →             перемотка −10с / +10с (или клик по полосе)"),
        Line::from("  n / p             следующий / предыдущий трек"),
        Line::from("  + / −             громкость ±5% (на экране обложки также ↑ / ↓)"),
        Line::from("  ↑ / ↓ или K / J   выбор в списке и очереди"),
        Line::from("  / или .           поиск (esc — выход)"),
        Line::from("  s / shift+s       сменить сортировку / направление"),
        Line::from("  z / r             перемешивание / повтор"),
        Line::from("  tab / f           сменить вид плеера (esc — Split)"),
        Line::from("  A / Shift+A       артист выделенного / звучащего трека · W настройки волны"),
        Line::from("  v / g / e         обложка · ASCII/Pixel/HD · визуализатор"),
        Line::from("  h / р              руки в Zen с обложкой по центру"),
        Line::from("  F5 / F6 / F7      коллекции / вход / волна · M волна по треку"),
        #[cfg(windows)]
        Line::from("  o                 настройки (выбор ЦАП / WASAPI Shared & Exclusive)"),
        #[cfg(not(windows))]
        Line::from("  o                 настройки (выбор ЦАП / ALSA & PipeWire)"),
        Line::from("  ? / , / esc       закрыть справку"),
        Line::from("  q                 выход"),
        Line::from(""),
        Line::from(Span::styled(&rule, dim)),
    ];
    let p = Paragraph::new(lines).wrap(Wrap { trim: false });
    frame.render_widget(p, popup);
}

fn draw_folder_picker(frame: &mut Frame, app: &App, area: Rect) {
    let popup = centered_rect(72, 62, area);
    frame.render_widget(Clear, popup);
    let rule = "─".repeat(popup.width as usize);
    let dim = Style::default().fg(Color::Rgb(110, 118, 132));
    let key = Style::default()
        .fg(Color::White)
        .add_modifier(Modifier::BOLD);
    let (before, after) = app
        .folder_input
        .visible_parts(popup.width.saturating_sub(4));

    let mut lines = vec![
        Line::from(Span::styled(&rule, dim)),
        Line::from(Span::styled("  выбор папки с музыкой", key)),
        Line::from(Span::styled(&rule, dim)),
        Line::from(""),
        Line::from(Span::styled(
            "  введи или вставь путь (ctrl+v) и нажми enter — или выбери ниже (↑/↓):",
            dim,
        )),
        Line::from(""),
        Line::from(vec![
            Span::styled(
                "  > ",
                Style::default()
                    .fg(Color::Cyan)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(before, Style::default().fg(Color::White)),
            Span::styled("▌", Style::default().fg(Color::Cyan)),
            Span::styled(after, Style::default().fg(Color::White)),
        ]),
        Line::from(""),
    ];

    if !app.folder_presets.is_empty() {
        lines.push(Line::from(Span::styled("  быстрый выбор:", dim)));
        for (i, (label, _)) in app.folder_presets.iter().enumerate() {
            let is_sel = i == app.folder_preset_idx;
            let prefix = if is_sel { "  ▸ " } else { "    " };
            let st = if is_sel {
                Style::default()
                    .bg(Color::Rgb(28, 34, 46))
                    .fg(Color::Cyan)
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default().fg(Color::Rgb(175, 185, 200))
            };
            lines.push(Line::from(Span::styled(format!("{prefix}{label}"), st)));
        }
    }

    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        "  enter: открыть папку · ↑/↓: выбрать из списка · esc: закрыть (можно слушать яндекс/радио)",
        dim,
    )));
    lines.push(Line::from(Span::styled(&rule, dim)));

    frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), popup);
}

fn centered_rect(percent_x: u16, percent_y: u16, r: Rect) -> Rect {
    let vert = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Percentage((100 - percent_y) / 2),
            Constraint::Percentage(percent_y),
            Constraint::Percentage((100 - percent_y) / 2),
        ])
        .split(r);
    Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Percentage((100 - percent_x) / 2),
            Constraint::Percentage(percent_x),
            Constraint::Percentage((100 - percent_x) / 2),
        ])
        .split(vert[1])[1]
}
