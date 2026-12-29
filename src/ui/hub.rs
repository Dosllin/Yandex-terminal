use super::extra::{BASE, DIM, FG, GOLD, write};
use crate::{
    app::App,
    core::{
        queue::{QueueSource, ytm_track_id},
        ytm::{
            model::{BrowseTarget, YtmItem},
            session::Session,
        },
    },
    studio::Stats,
};
use crossbeam_channel::{Receiver, bounded};
use crossterm::event::{Event, KeyCode as K, KeyEventKind};
use ratatui::{
    Frame,
    layout::Rect,
    style::Style,
    widgets::{Block, Clear},
};
use std::collections::{BTreeMap, HashSet};
pub(crate) type Rows = Vec<(u64, QueueSource)>;
pub(super) const ACTIONS: &[(char, &str)] = &[
    ('f', "Обложка"),
    ('n', "Далее"),
    ('p', "Назад"),
    ('l', "Лайк"),
    ('d', "Дизлайк"),
    ('a', "Артист"),
    ('t', "Очередь"),
    ('x', "Визуализатор"),
    ('g', "Палитра символов · HD / Pixel / ASCII"),
    ('u', "Студия"),
    ('r', "Повтор"),
    ('z', "Случайный порядок"),
    ('v', "Эффекты обложки"),
    ('e', "Спектр"),
    ('h', "Руки"),
    ('w', "Настройки Моей волны"),
    ('m', "Волна по треку"),
    ('o', "Настройки"),
    ('i', "Медиаклавиши"),
    ('y', "Глобальные клавиши"),
    ('s', "Сортировка"),
    ('b', "Избранное радио"),
    ('c', "Папка на ПК"),
    (' ', "Играть / пауза"),
    ('+', "Громче"),
    ('-', "Тише"),
    ('1', "Файлы на ПК"),
    ('2', "Яндекс Музыка"),
    ('3', "Радио"),
    ('4', "Классический вид"),
    ('5', "Компактный вид"),
    ('6', "Параметры ECHO"),
    ('7', "История прослушивания"),
    ('8', "Таймер сна"),
    ('9', "Пульт 2.0 · телефон и QR"),
    ('0', "Свернуть в трей"),
    ('`', "Поиск, итоги и клавиши"),
    ('M', "Мини-плеер"),
    ('S', "Сортировка в обратном порядке"),
    ('/', "Поиск"),
    ('?', "Помощь"),
    ('j', "Ниже / текст вниз"),
    ('k', "Выше / текст вверх"),
    ('\u{e001}', "Главная"),
    ('\u{e002}', "Чарт"),
    ('\u{e003}', "Моя музыка · плейлисты"),
    ('\u{e004}', "Мне нравится · любимые треки"),
    ('\u{e005}', "Действия с треком"),
    ('\u{e006}', "Вход в Яндекс"),
    ('\u{e007}', "Моя волна"),
    ('\u{e008}', "Радио по треку"),
    ('\u{e009}', "Сыграть следующей"),
    ('\u{e00a}', "В конец очереди"),
    ('\u{e00c}', "Студия · дополнительные настройки"),
    ('\u{e020}', "Выше / громче"),
    ('\u{e021}', "Ниже / тише"),
    ('\u{e022}', "Влево / назад 10 с"),
    ('\u{e023}', "Вправо / вперёд 10 с"),
    ('\u{e024}', "Следующая панель"),
    ('\u{e025}', "Назад по разделам"),
    ('\u{e026}', "На страницу вверх"),
    ('\u{e027}', "На страницу вниз"),
    ('\u{e028}', "В начало"),
    ('\u{e029}', "В конец"),
    ('\u{e02a}', "Играть выбранное"),
    ('A', "Перейти к артисту текущего трека"),
];
#[derive(Default)]
pub struct Hub {
    mode: u8,
    cursor: usize,
    typing: bool,
    query: String,
    rows: Rows,
    network: Option<Receiver<Result<Rows, ()>>>,
    note: String,
    lines: Vec<String>,
}
const SPECIAL: [K; 11] = [
    K::Up,
    K::Down,
    K::Left,
    K::Right,
    K::Tab,
    K::Backspace,
    K::PageUp,
    K::PageDown,
    K::Home,
    K::End,
    K::Enter,
];
fn encode(key: K) -> Option<char> {
    match key {
        K::F(n @ 1..=12) => char::from_u32(0xe000 + u32::from(n)),
        K::Char(c) if c.is_ascii_graphic() || c == ' ' => Some(c),
        _ => SPECIAL
            .iter()
            .position(|k| *k == key)
            .and_then(|i| char::from_u32(0xe020 + i as u32)),
    }
}
pub(super) fn decode(c: char) -> K {
    match c as u32 {
        0xe001..=0xe00c => K::F((c as u32 - 0xe000) as u8),
        n @ 0xe020..=0xe02a => SPECIAL[(n - 0xe020) as usize],
        _ => K::Char(c),
    }
}
pub(super) fn label(c: char) -> String {
    match decode(c) {
        K::F(n) => format!("F{n}"),
        K::Char(' ') => "Space".into(),
        K::Char('`') => "Ё".into(),
        K::Char(c) if c.is_ascii_uppercase() => format!("Shift+{c}"),
        K::Char(c) => c.to_ascii_uppercase().to_string(),
        k => format!("{k:?}"),
    }
}
pub fn mapped(a: &App, k: K) -> K {
    encode(k)
        .and_then(|c| a.fusion.settings.bindings.get(&c).copied())
        .map(decode)
        .unwrap_or(k)
}
pub(super) fn physical(a: &App, c: char) -> char {
    a.fusion
        .settings
        .bindings
        .iter()
        .find_map(|(&k, &v)| (v == c).then_some(k))
        .unwrap_or(c)
}
fn assign(a: &mut App, key: char, action: char) {
    let old = physical(a, action);
    let Some(other) = encode(mapped(a, decode(key))) else {
        return;
    };
    let m = &mut a.fusion.settings.bindings;
    m.insert(key, action);
    m.insert(old, other);
    m.retain(|a, b| a != b);
    a.fusion.save()
}
pub fn search(session: Session, query: String) -> Receiver<Result<Rows, ()>> {
    let (tx, rx) = bounded(1);
    std::thread::spawn(move || {
        let result = session
            .page(
                &ureq::Agent::new_with_defaults(),
                &BrowseTarget::Search(query),
                None,
            )
            .map(|page| {
                page.shelves
                    .into_iter()
                    .flat_map(|s| s.items)
                    .filter_map(|it| {
                        if let YtmItem::Track { item, .. } = it {
                            Some((ytm_track_id(&item.id), QueueSource::Ytm(item)))
                        } else {
                            None
                        }
                    })
                    .take(50)
                    .collect()
            })
            .map_err(|_| ());
        let _ = tx.send(result);
    });
    rx
}
fn submit(a: &mut App) {
    let q = a.hub.query.trim().to_lowercase();
    if q.is_empty() || a.hub.network.is_some() {
        return;
    }
    let mut hits: Vec<_> = a
        .tracks_by_id
        .values()
        .filter(|t| {
            format!("{} {}", t.artist, t.title)
                .to_lowercase()
                .contains(&q)
        })
        .collect();
    hits.sort_by_key(|t| (&t.artist, &t.title));
    a.hub.rows = hits
        .into_iter()
        .take(100)
        .map(|t| (t.id, QueueSource::Local))
        .collect();
    a.hub.network = Some(search(a.ytm.account.session.clone(), a.hub.query.clone()));
    a.hub.note = "Запрашиваю Яндекс…".into();
    a.hub.typing = false;
    a.hub.cursor = 0;
}
pub fn tick(a: &mut App) {
    if a.hub.mode == 1
        && let Some(rx) = &a.hub.network
        && let Ok(result) = rx.try_recv()
    {
        a.hub.network = None;
        match result {
            Ok(mut rows) => {
                rows.sort_by_key(|(_,s)|!matches!(s,QueueSource::Ytm(t) if a.ytm.account.rating_mark(&t.id,false)=="♥"));
                a.hub.rows.extend(rows);
                a.hub.note = format!("Найдено · {}", a.hub.rows.len())
            }
            Err(_) => a.hub.note = "Яндекс недоступен · результаты с ПК".into(),
        }
    }
}
fn smart(a: &App, mode: u8) -> Rows {
    let mut seen = HashSet::new();
    let mut list: Vec<_> = a
        .fusion
        .history
        .iter()
        .filter(|r| match &r.source {
            QueueSource::Ytm(t) => {
                let mark = a.ytm.account.rating_mark(&t.id, false);
                mark != "−"
                    && match mode {
                        2 => mark == "♥",
                        3 => r.wave || r.suggested,
                        4 => true,
                        _ => false,
                    }
            }
            QueueSource::Local => mode == 4 && a.tracks_by_id.contains_key(&r.id),
            _ => false,
        })
        .filter(|r| seen.insert(r.id))
        .map(|r| (r.id, r.source.clone()))
        .collect();
    if mode == 4 {
        let totals: BTreeMap<_, _> = a
            .studio
            .stats
            .songs
            .iter()
            .filter_map(|(k, s)| Some((k.split_once(':')?.0.parse::<u64>().ok()?, s.ms)))
            .collect();
        list.retain(|(id, _)| totals.contains_key(id));
        list.sort_by_key(|(id, _)| std::cmp::Reverse(totals[id]));
    }
    list.truncate(50);
    list
}
fn wrapped(a: &App, year: bool) -> Vec<String> {
    let current = &a.studio.stats;
    let y = current.month.split('-').next().unwrap_or_default();
    let mut all = vec![];
    if year && y.len() == 4 && y.bytes().all(|c| c.is_ascii_digit()) {
        for n in 1..=12 {
            let name = format!("{y}-{n:02}");
            if name == current.month {
                continue;
            }
            if let Ok(b) =
                std::fs::read(crate::config::app_data_dir().join(format!("listening-{name}.json")))
                && let Ok(v) = serde_json::from_slice::<Stats>(&b)
            {
                all.push(v)
            }
        }
    }
    let mut artists = BTreeMap::new();
    let mut songs = BTreeMap::new();
    let mut time = 0u64;
    let mut plays = 0;
    for v in all.iter().chain([current]) {
        for s in v.songs.values() {
            time += s.ms;
            plays += s.plays;
            *artists.entry(s.artist.clone()).or_insert(0u64) += s.ms;
            *songs
                .entry(format!("{} · {}", s.title, s.artist))
                .or_insert(0u64) += s.ms;
        }
    }
    let mut out = vec![
        format!(
            "  {}   /   {} ч {} мин   /   {} запусков",
            if year { y } else { current.month.as_str() },
            time / 3600000,
            time / 60000 % 60,
            plays
        ),
        format!("  {} исполнителей    {} треков", artists.len(), songs.len()),
    ];
    for (heading, table) in [("ИСПОЛНИТЕЛИ", artists), ("ПЕСНИ", songs)] {
        out.push(format!("  // {heading}"));
        let mut v: Vec<_> = table.into_iter().collect();
        v.sort_by_key(|(_, ms)| std::cmp::Reverse(*ms));
        let max = v.first().map_or(1, |p| p.1.max(1));
        for (i, (name, ms)) in v.into_iter().take(10).enumerate() {
            out.push(format!(
                "  {:>2}  {:12}  {:>4} мин   {}",
                i + 1,
                "▰".repeat((ms * 12 / max).max(1) as usize),
                ms / 60000,
                name
            ))
        }
    }
    out
}
const MENU: [&str; 8] = [
    "Поиск · Яндекс и файлы",
    "Лайки из истории",
    "Из Моей волны и рекомендаций",
    "Чаще всего слушаю · месяц",
    "Wrapped · месяц",
    "Wrapped · год",
    "Клавиши · переназначить",
    "Тема · цвет интерфейса",
];
pub(super) fn page(a: &mut App, mode: u8) {
    a.hub = Hub {
        mode,
        typing: mode == 1,
        ..Default::default()
    };
    if (2..=4).contains(&mode) {
        a.hub.rows = smart(a, mode)
    }
    if matches!(mode, 5 | 6) {
        a.hub.lines = wrapped(a, mode == 6)
    }
}
fn count(a: &App) -> usize {
    match a.hub.mode {
        0 => MENU.len(),
        1..=4 => a.hub.rows.len(),
        5 | 6 => a.hub.lines.len(),
        7 => ACTIONS.len(),
        _ => 4,
    }
}
pub fn event(a: &mut App, ev: &Event) -> bool {
    if matches!(ev, Event::Resize(..)) {
        return false;
    }
    if let Event::Paste(text) = ev
        && a.hub.mode == 1
        && a.hub.typing
    {
        a.hub.query.extend(
            text.chars()
                .filter(|c| !c.is_control())
                .take(120usize.saturating_sub(a.hub.query.chars().count())),
        );
        return true;
    }
    let Event::Key(k) = ev else { return true };
    if k.kind == KeyEventKind::Release {
        return true;
    }
    if super::keymap::is_quit_shortcut(*k) || matches!(k.code, K::Media(_)) {
        return false;
    }
    let m = a.hub.mode;
    let idx = a.hub.cursor;
    if m == 1 && a.hub.typing {
        match k.code {
            K::Esc => page(a, 0),
            K::Enter => submit(a),
            K::Char(c) if a.hub.query.chars().count() < 120 => a.hub.query.push(c),
            K::Backspace => {
                a.hub.query.pop();
            }
            _ => {}
        }
        return true;
    }
    let Some(key) = super::keymap::command_key(*k) else {
        return true;
    };
    if m == 7 && a.hub.typing {
        if let Some(c) = encode(key)
            && ACTIONS.iter().any(|(v, _)| *v == c)
        {
            assign(a, c, ACTIONS[idx].0)
        }
        a.hub.typing = false;
        return true;
    }
    match key {
        K::Esc if m == 0 => super::extra::open(a, 0),
        K::Esc => page(a, 0),
        K::Down | K::PageDown => {
            a.hub.cursor =
                (idx + if key == K::Down { 1 } else { 10 }).min(count(a).saturating_sub(1))
        }
        K::Up | K::PageUp => a.hub.cursor = idx.saturating_sub(if key == K::Up { 1 } else { 10 }),
        K::Enter if m == 0 => page(a, idx as u8 + 1),
        K::Char('/') if m == 1 => a.hub.typing = true,
        K::Enter if (1..=4).contains(&m) && !a.hub.rows.is_empty() => {
            let rows = std::mem::take(&mut a.hub.rows);
            super::extra::open(a, 0);
            a.start_queue(rows, idx, true, None, false)
        }
        K::F(9) | K::F(10) if (1..=4).contains(&m) => {
            if let Some((id, s)) = a.hub.rows.get(idx).cloned() {
                a.enqueue_record(id, s, key == K::F(9));
                a.hub.note = "Добавлено в очередь".into()
            }
        }
        K::Enter if m == 7 => a.hub.typing = true,
        K::Delete if m == 7 => {
            a.fusion.settings.bindings.clear();
            a.fusion.save()
        }
        K::Left | K::Right | K::Enter if m == 8 => {
            let o = &mut a.fusion.settings;
            if idx == 0 {
                o.theme = if key == K::Left {
                    (o.theme + 2) % 3
                } else {
                    (o.theme + 1) % 3
                }
            } else {
                let v = &mut o.rgb[idx - 1];
                *v = v.saturating_add_signed(if key == K::Left { -5 } else { 5 });
                o.theme = 2
            }
            a.fusion.save()
        }
        _ => {}
    }
    true
}
pub fn draw(f: &mut Frame, a: &App) {
    let area = f.area();
    let w = area.width.min(92);
    let h = area.height.min(29);
    if w < 15 || h < 7 {
        return;
    }
    let r = Rect::new((area.width - w) / 2, (area.height - h) / 2, w, h);
    let m = a.hub.mode;
    let idx = a.hub.cursor;
    let label = if m == 0 {
        "ECHO  /  БИБЛИОТЕКА"
    } else {
        MENU[m as usize - 1]
    };
    f.render_widget(Clear, r);
    f.render_widget(
        Block::bordered()
            .style(Style::new().fg(GOLD).bg(BASE))
            .title(format!(" >_ {label} ")),
        r,
    );
    let inner = Rect::new(r.x + 2, r.y + 1, w - 4, h - 2);
    let info = match m {
        1 => format!(
            "/ {}{}   {}",
            a.hub.query,
            if a.hub.typing { "▌" } else { "" },
            a.hub.note
        ),
        2..=4 => format!(
            "{} треков из истории этого профиля   {}",
            a.hub.rows.len(),
            a.hub.note
        ),
        7 if a.hub.typing => "Нажми клавишу из списка · команды поменяются местами".into(),
        7 => "Enter переназначить · Del сбросить · Esc вернуться".into(),
        8 => "← → меняют цвет · RGB с шагом 5".into(),
        _ => "↑ ↓ выбор    Enter открыть    Esc назад".into(),
    };
    write(f, inner, 0, &info, DIM);
    let len = count(a);
    let height = usize::from(h - 5);
    let start = (idx + 1).saturating_sub(height);
    for (y, i) in (start..len).take(height).enumerate() {
        let line = match m {
            0 => format!("  {:02}   {}", i + 1, MENU[i]),
            1..=4 => match &a.hub.rows[i] {
                (id, QueueSource::Local) => a
                    .tracks_by_id
                    .get(id)
                    .map(|t| format!("  ПК       {} · {}", t.title, t.artist))
                    .unwrap_or_default(),
                (_, QueueSource::Ytm(t)) => format!("  Яндекс   {} · {}", t.title, t.artist),
                _ => String::new(),
            },
            5 | 6 => a.hub.lines[i].clone(),
            7 => format!(
                "  {:9}  {}",
                self::label(physical(a, ACTIONS[i].0)),
                ACTIONS[i].1
            ),
            _ if i == 0 => format!(
                "  Режим     {}",
                ["От обложки", "Золотой", "Свой цвет"][a.fusion.settings.theme as usize]
            ),
            _ => format!(
                "  {:9}  {:3}  {}",
                ["Красный", "Зелёный", "Синий"][i - 1],
                a.fusion.settings.rgb[i - 1],
                "█".repeat(usize::from(a.fusion.settings.rgb[i - 1]) / 10)
            ),
        };
        write(
            f,
            inner,
            2 + y as u16,
            &format!("{}{}", if i == idx { "›" } else { " " }, line),
            if i == idx {
                GOLD
            } else if m == 8 {
                super::studio::accent(a)
            } else {
                FG
            },
        );
    }
    let tip = match m {
        1..=4 => "Enter играть    F9 следующий    F10 в конец    / поиск    Esc назад",
        7 => "Enter назначить    Del сбросить всё    Esc назад",
        _ => "Esc назад",
    };
    write(f, inner, h - 3, tip, DIM)
}
#[test]
fn remap_and_navigation() {
    let (mut a, _, _) = App::for_test(crate::config::AppConfig::default());
    for (key, _) in ACTIONS {
        assert_eq!(encode(decode(*key)), Some(*key))
    }
    assign(&mut a, '\u{e004}', '9');
    assert_eq!(mapped(&a, K::F(4)), K::Char('9'));
    assert_eq!(mapped(&a, K::Char('9')), K::F(4));
    assign(&mut a, '9', '9');
    assign(&mut a, 'l', 'f');
    assert_eq!(mapped(&a, K::Char('f')), K::Char('l'));
    assign(&mut a, 'f', 'f');
    assert!(a.fusion.settings.bindings.is_empty());
    for m in [0, 2, 3, 4, 5, 6, 7, 8] {
        page(&mut a, m);
        let mut term = ratatui::Terminal::new(ratatui::backend::TestBackend::new(72, 20)).unwrap();
        term.draw(|f| draw(f, &a)).unwrap();
    }
}
