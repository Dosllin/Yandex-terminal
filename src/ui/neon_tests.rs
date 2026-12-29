use super::*;
use crate::{
    config::AppConfig,
    core::{
        queue::{QueueSource, ytm_track_id},
        types::YtTrackItem,
        ytm::model::{YtmPage, YtmShelf, YtmShelfStatus, track},
    },
};
use crossterm::event::{Event, KeyCode, KeyEvent, KeyModifiers};
use ratatui::{Terminal, backend::TestBackend};
fn key(a: &mut App, c: char) {
    crate::ui::input::handle_event(
        a,
        Event::Key(KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE)),
    )
}
#[test]
fn arrows_follow_catalog_cover_and_queue_focus() {
    let (mut a, _, _) = App::for_test(AppConfig::default());
    a.studio.opts.neon = true;
    a.config.volume = 0.5;
    a.active_tab = SourceTab::Yandex;
    a.ytm.current.wave_focused = false;
    a.ytm.current.page.shelves.push(YtmShelf {
        title: "x".into(),
        items: (1..=3)
            .map(|id| track(&id.to_string(), "t".into(), "a".into(), None, None, None))
            .collect(),
        continuation: None,
    });
    a.ytm.current.cards = vec![0];
    press(&mut a, KeyCode::Down, KeyModifiers::NONE);
    assert_eq!(a.config.volume, 0.5);
    assert_eq!(a.ytm.current.card(), 1);
    key(&mut a, 'j');
    assert_eq!(a.ytm.current.card(), 2);
    press(&mut a, KeyCode::Up, KeyModifiers::SHIFT);
    assert_eq!(a.ytm.current.card(), 1);
    press(&mut a, KeyCode::Up, KeyModifiers::NONE);
    assert_eq!(a.ytm.current.card(), 0);
    key(&mut a, '-');
    assert_eq!(a.config.volume, 0.45);
    key(&mut a, 'f');
    for view in [
        PlayerView::SideLyrics,
        PlayerView::CoverLyrics,
        PlayerView::CoverOnly,
    ] {
        assert_eq!(a.view_mode, view);
        press(&mut a, KeyCode::Up, KeyModifiers::NONE);
        assert_eq!(a.config.volume, 0.5);
        press(&mut a, KeyCode::Down, KeyModifiers::NONE);
        assert_eq!(a.config.volume, 0.45);
        assert_eq!(a.ytm.current.card(), 0);
        if view != PlayerView::CoverOnly {
            press(&mut a, KeyCode::Tab, KeyModifiers::NONE)
        }
    }
    a.queue.replace(
        vec![(1, QueueSource::Local), (2, QueueSource::Local)],
        0,
        false,
    );
    key(&mut a, 't');
    press(&mut a, KeyCode::Down, KeyModifiers::NONE);
    assert_eq!(a.config.volume, 0.45);
    assert_eq!(a.studio.selected, 1);
    assert_eq!(a.queue.position(), Some(0));
    press(&mut a, KeyCode::Tab, KeyModifiers::NONE);
    press(&mut a, KeyCode::Up, KeyModifiers::NONE);
    assert_eq!(a.config.volume, 0.5);
    assert_eq!(a.studio.selected, 1);
    press(&mut a, KeyCode::Tab, KeyModifiers::NONE);
    press(&mut a, KeyCode::Up, KeyModifiers::SHIFT);
    assert_eq!(a.queue.track_ids(), [2, 1]);
    assert_eq!(a.config.volume, 0.5);
    key(&mut a, 'f');
    press(&mut a, KeyCode::Down, KeyModifiers::NONE);
    assert_eq!(a.ytm.current.card(), 1);
    assert_eq!(a.studio.selected, 0);
    key(&mut a, 't');
    key(&mut a, '/');
    press(&mut a, KeyCode::Up, KeyModifiers::NONE);
    assert_eq!(a.ytm.current.card(), 1);
    assert_eq!(a.config.volume, 0.5);
}

#[test]
fn arrows_in_classic_queue_and_radio_preserve_volume() {
    let (mut a, _, _) = App::for_test(AppConfig::default());
    a.config.volume = 0.5;
    a.studio.opts.neon = false;
    a.active_tab = SourceTab::Radio;
    a.radio_stations = (1..=2)
        .map(|id| crate::core::types::RadioStation {
            uuid: id.to_string(),
            name: id.to_string(),
            url_resolved: String::new(),
            country: String::new(),
            codec: String::new(),
            bitrate: 0,
            tags: String::new(),
        })
        .collect();
    press(&mut a, KeyCode::Down, KeyModifiers::NONE);
    assert_eq!(a.radio_selected, 1);
    a.queue.replace(
        vec![(1, QueueSource::Local), (2, QueueSource::Local)],
        1,
        false,
    );
    key(&mut a, 't');
    press(&mut a, KeyCode::Up, KeyModifiers::NONE);
    assert_eq!(a.studio.selected, 0);
    assert_eq!(a.radio_selected, 1);
    assert_eq!(a.config.volume, 0.5);
    key(&mut a, '+');
    assert_eq!(a.config.volume, 0.55);
    key(&mut a, 't');
    press(&mut a, KeyCode::Up, KeyModifiers::NONE);
    assert_eq!(a.radio_selected, 0);
    assert_eq!(a.config.volume, 0.55);
}
#[test]
fn empty_likes_offer_login_and_reload_in_every_layout() {
    let (mut a, _, _) = App::for_test(AppConfig::default());
    a.active_tab = SourceTab::Yandex;
    a.ytm.account.session = crate::core::ytm::session::Session::fixture_account("Test");
    a.ytm.current.target = Target::Likes;
    a.ytm.current.status = YtmShelfStatus::Ready;
    let mut t = Terminal::new(TestBackend::new(120, 36)).unwrap();
    for (neon, density) in [(true, 0), (true, 1), (true, 2), (false, 0)] {
        a.studio.opts.neon = neon;
        a.studio.opts.density = density;
        t.draw(|f| crate::ui::draw(f, &mut a)).unwrap();
        assert!(a.hitboxes.target(&Hit::YtmLogin).is_some());
        assert!(a.hitboxes.target(&Hit::Likes).is_some());
        if neon {
            for hit in [Hit::Back10, Hit::Forward10, Hit::GlyphMode, Hit::Volume] {
                assert!(a.hitboxes.target(&hit).is_some())
            }
        }
    }
}
#[test]
fn same_selection_scroll_and_queue_across_layouts() {
    let (mut a, _, _) = App::for_test(AppConfig::default());
    a.switch_tab(SourceTab::Yandex);
    a.studio.opts.neon = true;
    a.ytm.current.status = YtmShelfStatus::Ready;
    a.ytm.current.target = Target::Likes;
    a.ytm.account.session = crate::core::ytm::session::Session::fixture_account("Test");
    let names = [
        "На краю города",
        "Echo Park",
        "Midnight Tape",
        "Домой",
        "Night Drive",
        "Orbit",
        "Маяк",
        "Blue Hour",
        "Mirage",
        "June",
    ];
    let artists = ["Север", "Signal", "NOVA", "Линии", "Cosmos"];
    a.ytm.current.page = YtmPage {
        title: "Любимое".into(),
        shelves: vec![YtmShelf {
            title: "Любимое".into(),
            continuation: None,
            items: (0..32)
                .map(|i| {
                    track(
                        &format!("{}", 100 + i),
                        names[i % 10].into(),
                        artists[i % 5].into(),
                        Some(164000 + i as u64 * 10543),
                        None,
                        None,
                    )
                })
                .collect(),
        }],
        ..Default::default()
    };
    a.ytm.current.cards = vec![3];
    a.ytm.current.wave_focused = false;
    let id = ytm_track_id("102");
    let track = YtTrackItem {
        id: "102".into(),
        title: "Midnight Tape".into(),
        artist: "NOVA".into(),
        webpage_url: String::new(),
        duration_ms: Some(185000),
        thumbnail: None,
    };
    a.queue
        .replace(vec![(id, QueueSource::Ytm(track))], 0, false);
    a.snapshot.track_id = Some(id);
    a.snapshot.duration_ms = Some(185000);
    a.snapshot.position_ms = 63400;
    a.snapshot.state = TransportState::Playing;
    a.snapshot.seekable = true;
    for (w, h) in [(112, 32), (80, 23), (120, 36), (78, 21)] {
        let mut t = Terminal::new(TestBackend::new(w, h)).unwrap();
        for density in 0..3 {
            t.draw(|f| crate::ui::draw(f, &mut a)).unwrap();
            assert_eq!(a.studio.opts.density, density);
            assert!(a.hitboxes.target(&Hit::YtmCard(0, 3)).is_some());
            if w >= 80 {
                assert!(a.hitboxes.target(&Hit::Density).is_some());
                assert!(a.hitboxes.target(&Hit::Progress).is_some());
                // At 80 columns, Mini stays in Studio to avoid crowding the source tabs.
                assert_eq!(a.hitboxes.target(&Hit::Mini).is_some(), w >= 82);
                assert!(a.hitboxes.target(&Hit::Studio).is_some());
                if density != 2 {
                    assert_eq!(a.ytm.current.grid_columns, 1)
                }
            }
            key(&mut a, '5');
        }
        key(&mut a, '4');
        assert!(!a.studio.opts.neon);
        t.draw(|f| crate::ui::draw(f, &mut a)).unwrap();
        assert_eq!(a.queue.current().unwrap().track_id, id);
        key(&mut a, '4');
        assert!(a.studio.opts.neon);
        assert_eq!(a.ytm.current.card(), 3);
        a.ytm_focus_card(0, 31);
        t.draw(|f| crate::ui::draw(f, &mut a)).unwrap();
        assert!(a.hitboxes.target(&Hit::YtmCard(0, 31)).is_some());
        a.ytm_focus_card(0, 3);
    }
}
#[test]
fn neon_resizes_with_each_source() {
    let (mut a, _, _) = App::for_test(AppConfig::default());
    a.studio.opts.neon = true;
    for tab in [SourceTab::Yandex, SourceTab::Local, SourceTab::Radio] {
        a.active_tab = tab;
        for (w, h) in [(80, 22), (90, 24), (120, 38), (161, 54)] {
            let mut t = Terminal::new(TestBackend::new(w, h)).unwrap();
            t.draw(|f| crate::ui::draw(f, &mut a)).unwrap();
            assert!(a.hitboxes.target(&Hit::Volume).is_some());
            assert!(a.hitboxes.target(&Hit::ChangeTheme).is_some());
            assert!(a.hitboxes.target(&Hit::Queue).is_some());
        }
    }
}
fn press(a: &mut App, code: KeyCode, modifiers: KeyModifiers) {
    crate::ui::input::handle_event(a, Event::Key(KeyEvent::new(code, modifiers)))
}
#[test]
fn neon_full_player_modes_renders_and_returns_to_catalog() {
    use crate::core::lyrics::{LyricLine, LyricsState};
    let (mut a, _, _) = App::for_test(AppConfig::default());
    a.studio.opts.neon = true;
    a.lyrics = LyricsState::Synced {
        lines: (0..20)
            .map(|i| LyricLine {
                time_ms: i * 2000,
                text: format!("Строка {i}"),
            })
            .collect(),
        source: "test".into(),
    };
    a.snapshot.seekable = true;
    a.snapshot.position_ms = 6100;
    a.snapshot.duration_ms = Some(40000);
    for source in [SourceTab::Yandex, SourceTab::Local, SourceTab::Radio] {
        a.active_tab = source;
        key(&mut a, 'f');
        assert_eq!(a.view_mode, PlayerView::SideLyrics);
        for (w, h) in [(80, 22), (110, 32), (160, 44)] {
            let mut t = Terminal::new(TestBackend::new(w, h)).unwrap();
            for _ in 0..3 {
                t.draw(|f| crate::ui::draw(f, &mut a)).unwrap();
                for hit in [
                    Hit::SeekLine(6000),
                    Hit::GlyphMode,
                    Hit::CoverMode,
                    Hit::Visualizer,
                    Hit::Queue,
                    Hit::Volume,
                    Hit::CycleLayout,
                    Hit::ReturnToLibrary,
                    Hit::Progress,
                ] {
                    assert!(a.hitboxes.target(&hit).is_some(), "{hit:?}");
                }
                let old = a.config.glyph_palette;
                key(&mut a, 'g');
                assert_eq!(a.config.glyph_palette, old.next());
                key(&mut a, 'v');
                key(&mut a, 'e');
            }
        }
        let mut t = Terminal::new(TestBackend::new(80, 22)).unwrap();
        for view in [
            PlayerView::CoverLyrics,
            PlayerView::CoverOnly,
            PlayerView::Split,
        ] {
            press(&mut a, KeyCode::Tab, KeyModifiers::NONE);
            assert_eq!(a.view_mode, view);
            t.draw(|f| crate::ui::draw(f, &mut a)).unwrap();
            if view != PlayerView::Split {
                assert!(a.hitboxes.target(&Hit::ToggleZenHands).is_some())
            }
        }
        key(&mut a, 'f');
        press(&mut a, KeyCode::Esc, KeyModifiers::NONE);
        assert_eq!(a.view_mode, PlayerView::Split);
        assert!(!a.ytm.expanded);
    }
}
#[test]
fn drawer_mouse_keyboard_and_controls_can_coexist() {
    use crossterm::event::{MouseButton, MouseEvent, MouseEventKind as M};
    let (mut a, _, _) = App::for_test(AppConfig::default());
    a.studio.opts.neon = true;
    a.queue.replace(
        vec![
            (1, QueueSource::Local),
            (2, QueueSource::Local),
            (3, QueueSource::Local),
        ],
        1,
        false,
    );
    key(&mut a, 't');
    assert!(a.studio.drawer && a.studio.drawer_focus && !a.has_modal());
    for (w, h) in [(80, 22), (105, 30), (150, 41)] {
        let mut t = Terminal::new(TestBackend::new(w, h)).unwrap();
        t.draw(|f| crate::ui::draw(f, &mut a)).unwrap();
        assert!(a.hitboxes.target(&Hit::Volume).is_some());
        assert!(a.hitboxes.target(&Hit::PlayPause).is_some());
        assert_eq!(a.studio.drawer_rect.right(), w);
    }
    let r = a.studio.drawer_rows;
    for (kind, dy) in [
        (M::Down(MouseButton::Left), 2),
        (M::Drag(MouseButton::Left), 0),
        (M::Up(MouseButton::Left), 0),
    ] {
        crate::ui::input::handle_event(
            &mut a,
            Event::Mouse(MouseEvent {
                kind,
                column: r.x,
                row: r.y + dy,
                modifiers: KeyModifiers::NONE,
            }),
        );
    }
    assert_eq!(a.queue.track_ids(), [3, 1, 2]);
    press(&mut a, KeyCode::Down, KeyModifiers::SHIFT);
    assert_eq!(a.queue.track_ids(), [1, 3, 2]);
    press(&mut a, KeyCode::Delete, KeyModifiers::NONE);
    assert_eq!(a.queue.track_ids(), [1, 2]);
    assert_eq!(a.queue.current().unwrap().track_id, 2);
    press(&mut a, KeyCode::Tab, KeyModifiers::NONE);
    assert!(!a.studio.drawer_focus && a.studio.drawer);
    key(&mut a, 'f');
    let mut t = Terminal::new(TestBackend::new(80, 22)).unwrap();
    t.draw(|f| crate::ui::draw(f, &mut a)).unwrap();
    assert_eq!(a.view_mode, PlayerView::SideLyrics);
    assert_eq!(a.studio.drawer_rect.right(), 80);
    press(&mut a, KeyCode::Esc, KeyModifiers::NONE);
    assert!(!a.studio.drawer);
    assert_eq!(a.view_mode, PlayerView::SideLyrics);
    key(&mut a, 't');
    let mut t = Terminal::new(TestBackend::new(68, 18)).unwrap();
    t.draw(|f| crate::ui::draw(f, &mut a)).unwrap();
    assert!(!a.studio.drawer && a.has_modal());
    key(&mut a, 't');
    assert!(!a.has_modal())
}
#[test]
fn ascii_miniature_has_colored_text_and_no_blocks() {
    let img = image::RgbaImage::from_pixel(4, 4, image::Rgba([120, 100, 60, 255]));
    let mut frame = crate::core::art::square_half_blocks(&img);
    ascii_thumbnail(&mut frame);
    assert_eq!(frame.cells.len(), 8);
    assert!(
        frame
            .cells
            .iter()
            .all(|c| c.ch.is_ascii_graphic() && c.bg.is_none())
    );
}
#[test]
fn custom_panel_permutations_keep_action_rects_visible() {
    let (mut a, _, _) = App::for_test(AppConfig::default());
    a.studio.opts.neon = true;
    for side in 0..3 {
        for player in 0..3 {
            for left in [false, true] {
                a.fusion.settings.appearance.side = side;
                a.fusion.settings.appearance.player = player;
                a.fusion.settings.appearance.queue_left = left;
                for (w, h) in [(84, 24), (158, 39)] {
                    a.studio.drawer = true;
                    let mut term = Terminal::new(TestBackend::new(w, h)).unwrap();
                    term.draw(|f| crate::ui::draw(f, &mut a)).unwrap();
                    assert_eq!(a.studio.drawer_rect.x == 0, left);
                    assert!(a.studio.drawer_rect.right() <= w);
                    assert_eq!(a.hitboxes.target(&Hit::PlayPause).is_some(), player != 2);
                }
            }
        }
    }
}
