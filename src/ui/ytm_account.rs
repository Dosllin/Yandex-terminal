use crate::app::App;
use crate::app::ytm_account::{CollectionAction, Dialog, FormKind};
use crate::core::ytm::model::YtmItem;
use crate::ui::hitboxes::{HitAction, HitLayer};
use crossterm::event::{KeyCode, KeyEvent};
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::widgets::{Block, Clear, Paragraph};

const ACCENT: Color = Color::Rgb(255, 125, 139);
const ACTIONS: [(CollectionAction, &str); 13] = [
    (CollectionAction::PlayNext, "Играть следующим · F9"),
    (CollectionAction::PlayLast, "В конец очереди · F10"),
    (CollectionAction::Library, "Мои плейлисты"),
    (CollectionAction::Likes, "Понравившиеся"),
    (CollectionAction::Create, "+ Приватный плейлист"),
    (CollectionAction::Add, "Добавить выбранный трек…"),
    (
        CollectionAction::Remove,
        "Убрать выбранную запись из плейлиста",
    ),
    (CollectionAction::Like, "Поставить лайк"),
    (CollectionAction::Unlike, "Снять лайк с трека"),
    (CollectionAction::Dislike, "Поставить дизлайк треку"),
    (CollectionAction::UndoDislike, "Снять дизлайк с трека"),
    (CollectionAction::LikePlaylist, "Поставить лайк плейлисту"),
    (CollectionAction::UnlikePlaylist, "Снять лайк с плейлиста"),
];

pub fn handle_key(app: &mut App, key: KeyEvent) {
    match key.code {
        KeyCode::Esc => app.cancel_ytm_dialog(),
        KeyCode::Enter => {
            if let Some(Dialog::Collections) = app.ytm.account.dialog {
                let action = ACTIONS[app.ytm.account.collection_focus].0;
                if enabled(app, action) {
                    app.ytm_collection_action(action);
                }
            } else {
                app.submit_ytm_dialog();
            }
        }
        code => match &mut app.ytm.account.dialog {
            Some(Dialog::Edit(form)) => {
                let choices = form.choices();
                let count = form.fields.len() + usize::from(!choices.is_empty());
                match code {
                    KeyCode::Tab | KeyCode::Down => form.focus = (form.focus + 1) % count,
                    KeyCode::BackTab | KeyCode::Up => form.focus = (form.focus + count - 1) % count,
                    KeyCode::Left | KeyCode::Right if form.focus == 0 && !choices.is_empty() => {
                        let step = if code == KeyCode::Right {
                            1
                        } else {
                            choices.len() - 1
                        };
                        form.choice = (form.choice + step) % choices.len();
                    }
                    _ => {
                        if let Some(field) = form.field() {
                            field.handle_key(key);
                        }
                    }
                }
            }
            Some(Dialog::Choose {
                lists, selected, ..
            }) => {
                *selected = move_selection(code, *selected, lists.len());
            }
            Some(Dialog::Collections) => {
                app.ytm.account.collection_focus =
                    move_selection(code, app.ytm.account.collection_focus, ACTIONS.len());
            }
            _ => {}
        },
    }
}

pub fn scroll(app: &mut App, delta: isize) {
    if let Some(Dialog::Choose {
        lists, selected, ..
    }) = &mut app.ytm.account.dialog
    {
        *selected = selected
            .saturating_add_signed(delta)
            .min(lists.len().saturating_sub(1));
    }
}

fn move_selection(code: KeyCode, index: usize, count: usize) -> usize {
    match code {
        KeyCode::Up | KeyCode::BackTab => index.saturating_sub(1),
        KeyCode::Down | KeyCode::Tab => (index + 1).min(count.saturating_sub(1)),
        _ => index,
    }
}

fn enabled(app: &App, action: CollectionAction) -> bool {
    if matches!(action, CollectionAction::Library | CollectionAction::Likes) {
        return true;
    }
    if matches!(
        action,
        CollectionAction::PlayNext | CollectionAction::PlayLast
    ) {
        return matches!(app.action_item(), Some(YtmItem::Track { .. }));
    }
    if !app.ytm.account.session.writable() || app.ytm.account.pending() {
        return false;
    }
    if matches!(
        action,
        CollectionAction::LikePlaylist | CollectionAction::UnlikePlaylist
    ) {
        return app.action_playlist().is_some();
    }
    match (action, app.action_item()) {
        (CollectionAction::Create, _) => true,
        (CollectionAction::Remove, Some(YtmItem::Track { occurrence, .. })) => occurrence.is_some(),
        (
            CollectionAction::Add
            | CollectionAction::Like
            | CollectionAction::Unlike
            | CollectionAction::Dislike
            | CollectionAction::UndoDislike,
            Some(YtmItem::Track { .. }),
        ) => true,
        _ => false,
    }
}

pub fn click_collection(app: &mut App, action: CollectionAction) {
    if enabled(app, action) {
        app.ytm_collection_action(action);
    }
}

pub fn click_field(app: &mut App, index: usize) {
    match &mut app.ytm.account.dialog {
        Some(Dialog::Edit(form)) => {
            if index == 0 && form.focus == 0 && !form.choices().is_empty() {
                form.choice = (form.choice + 1) % form.choices().len();
            }
            form.focus = index;
        }
        Some(Dialog::Choose { selected, .. }) => {
            *selected = index;
            app.submit_ytm_dialog();
        }
        _ => {}
    }
}

struct Row {
    text: String,
    focused: bool,
    action: Option<HitAction>,
}

impl Row {
    fn new(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            focused: false,
            action: None,
        }
    }

    fn action(text: impl Into<String>, focused: bool, action: HitAction) -> Self {
        Self {
            text: text.into(),
            focused,
            action: Some(action),
        }
    }
}

pub fn draw(frame: &mut Frame, app: &mut App, area: Rect) {
    if let Some(Dialog::Waiting { code: Some(code) }) = &app.ytm.account.dialog
        && area.width >= 66
        && area.height >= 21
        && super::qr::draw(frame, code, area)
    {
        return;
    }
    let Some(dialog) = &app.ytm.account.dialog else {
        return;
    };
    let mut rows = Vec::new();
    let mut submit = false;
    let title = match dialog {
        Dialog::Edit(form) => {
            let choices = form.choices();
            if !choices.is_empty() {
                rows.push(Row::action(
                    format!("‹ {} ›", choices[form.choice]),
                    form.focus == 0,
                    HitAction::YtmDialogField(0),
                ));
            }
            let shift = usize::from(!choices.is_empty());
            for (i, label) in form.labels().iter().enumerate() {
                let field = &form.fields[i];
                let focused = i + shift == form.focus;
                let width = area
                    .width
                    .min(72)
                    .saturating_sub(crate::ui::icons::cells(label) + 5);
                let value = if focused {
                    let (before, after) = field.visible_parts(width);
                    format!("{before}▌{after}")
                } else {
                    field.as_str().to_owned()
                };
                rows.push(Row::action(
                    format!("{label} · {value}"),
                    focused,
                    HitAction::YtmDialogField(i + shift),
                ));
            }
            submit = true;
            match form.kind {
                FormKind::Create => "Новый приватный плейлист",
            }
        }
        Dialog::SwitchAccount(next) => {
            rows.push(Row::new("Яндекс вернул другой профиль. Сменить аккаунт?"));
            rows.push(Row::new(format!(
                "Сейчас   {}",
                app.ytm.account.session.profile_label()
            )));
            rows.push(Row::new(format!("Новый    {}", next.profile_label())));
            rows.push(Row::new("У каждого профиля свои треки, плейлисты и волна."));
            rows.push(Row::new("После смены воспроизведение Яндекса остановится."));
            submit = true;
            "Смена аккаунта"
        }
        Dialog::Waiting { code } => {
            if let Some(code) = code {
                rows.push(Row::new("Открой в браузере"));
                rows.push(Row::new(&code.verification_url));
                rows.push(Row::new(format!("Код · {}", code.user_code)));
                rows.push(Row::new(
                    "Перед вводом кода выбери профиль с нужной музыкой.",
                ));
                rows.push(Row::new(format!(
                    "Осталось {} с · Для QR разверни окно",
                    code.expires.saturating_sub(code.issued.elapsed().as_secs())
                )));
            } else {
                rows.push(Row::new("Подключаю аккаунт…"));
            }
            "Авторизация"
        }
        Dialog::Collections => {
            let visible = usize::from(area.height.saturating_sub(5)).max(1);
            let start = app
                .ytm
                .account
                .collection_focus
                .saturating_sub(visible.saturating_sub(1));
            for (index, (action, label)) in ACTIONS.iter().enumerate().skip(start).take(visible) {
                rows.push(if enabled(app, *action) {
                    Row::action(
                        *label,
                        app.ytm.account.collection_focus == index,
                        HitAction::YtmCollectionAction(*action),
                    )
                } else {
                    Row::new(*label)
                });
            }
            "Коллекции"
        }
        Dialog::Choose {
            lists, selected, ..
        } => {
            let visible = usize::from(area.height.saturating_sub(5)).max(1);
            let start = selected.saturating_sub(visible.saturating_sub(1));
            for (index, (title, _)) in lists.iter().enumerate().skip(start).take(visible) {
                rows.push(Row::action(
                    title,
                    *selected == index,
                    HitAction::YtmDialogField(index),
                ));
            }
            submit = true;
            "Куда добавить трек"
        }
    };
    if let Some(status) = app.ytm.account.status {
        rows.push(Row::new(status));
    }
    if submit {
        rows.push(Row::action(
            "Enter · Подтвердить",
            false,
            HitAction::YtmDialogSubmit,
        ));
    }
    rows.push(Row::action(
        "Esc · Закрыть / отменить",
        false,
        HitAction::YtmDialogCancel,
    ));
    let width = area.width.min(72);
    let height = ((rows.len() + 2) as u16).min(area.height);
    let rect = Rect::new(
        area.x + (area.width - width) / 2,
        area.y + (area.height - height) / 2,
        width,
        height,
    );
    let block = Block::bordered()
        .title(title)
        .border_style(Style::new().fg(ACCENT));
    let inner = block.inner(rect);
    frame.render_widget(Clear, rect);
    frame.render_widget(block, rect);
    for (offset, row) in rows.into_iter().take(usize::from(inner.height)).enumerate() {
        let line = Rect::new(inner.x, inner.y + offset as u16, inner.width, 1);
        let style = if row.focused {
            Style::new().fg(ACCENT).add_modifier(Modifier::BOLD)
        } else if row.action.is_none() {
            Style::new().fg(Color::Gray)
        } else {
            Style::new().fg(Color::White)
        };
        frame.render_widget(Paragraph::new(row.text).style(style), line);
        if let Some(action) = row.action {
            app.hitboxes.register(line, inner, action, HitLayer::Modal);
        }
    }
}
