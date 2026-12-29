use super::App;
use crate::core::{queue::QueueSource, ytm::model::Mutation};
use crossbeam_channel::{Receiver, TryRecvError, bounded};
use serde::Deserialize;
use std::{
    collections::HashSet,
    time::{Duration, Instant},
};

#[derive(Deserialize, Default)]
struct Ratings {
    likes: HashSet<String>,
    dislikes: HashSet<String>,
}

#[derive(Default)]
pub(super) struct RatingState {
    values: Option<Ratings>,
    read: Option<Receiver<Result<Ratings, String>>>,
    refresh_at: Option<Instant>,
    failed: bool,
    queued: Option<(String, bool)>,
}

impl super::ytm_account::AccountState {
    pub(crate) fn rating_mark(&self, id: &str, in_likes: bool) -> &'static str {
        match &self.ratings.values {
            Some(v) if v.dislikes.contains(id) => "−",
            Some(v) if v.likes.contains(id) => "♥",
            None if in_likes => "♥",
            _ => "",
        }
    }
}

impl App {
    pub fn playing_yandex_id(&self) -> Option<&str> {
        use crate::core::types::TransportState;
        if !matches!(
            self.snapshot.state,
            TransportState::Playing | TransportState::Paused
        ) {
            return None;
        }
        let entry = self.queue.current()?;
        if self.snapshot.track_id != Some(entry.track_id) {
            return None;
        }
        match &entry.source {
            QueueSource::Ytm(track) => Some(&track.id),
            _ => None,
        }
    }

    pub fn playing_rating_label(&self) -> &'static str {
        let Some(id) = self.playing_yandex_id() else {
            return "";
        };
        if !self.ytm.account.session.signed_in() {
            return "Войди через F6";
        }
        if self.ytm.account.editing_rating(id) {
            return "Сохраняю…";
        }
        let state = &self.ytm.account.ratings;
        if state.failed {
            return "Оценка недоступна";
        }
        let Some(values) = &state.values else {
            return "Проверяю оценку…";
        };
        match (values.likes.contains(id), values.dislikes.contains(id)) {
            (true, false) => "♥ Нравится",
            (false, true) => "− Не нравится",
            (false, false) => "Без оценки",
            (true, true) => "Лайк и дизлайк",
        }
    }

    pub(super) fn update_playing_rating(&mut self) {
        if self.playing_yandex_id().is_none() || !self.ytm.account.session.signed_in() {
            return;
        }
        let state = &mut self.ytm.account.ratings;
        if let Some(rx) = &state.read {
            match rx.try_recv() {
                Err(TryRecvError::Empty) => return,
                Ok(Ok(values)) => {
                    state.values = Some(values);
                    state.failed = false;
                    state.refresh_at = Some(Instant::now() + Duration::from_secs(180));
                }
                _ => {
                    state.failed = true;
                    state.queued = None;
                    state.refresh_at = Some(Instant::now() + Duration::from_secs(30));
                }
            }
            state.read = None;
            if let Some((id, positive)) = state.queued.take()
                && self.playing_yandex_id() == Some(id.as_str())
            {
                self.toggle_playing_rating(positive);
            }
            return;
        }
        if state
            .refresh_at
            .is_some_and(|deadline| Instant::now() < deadline)
            || self.ytm.account.pending()
        {
            return;
        }
        let session = self.ytm.account.session.clone();
        let (tx, rx) = bounded(1);
        let spawn = std::thread::Builder::new()
            .name("yandex-ratings".into())
            .spawn(move || {
                let _ = tx.send(session.request(serde_json::json!({"op":"ratings"})));
            });
        if spawn.is_ok() {
            self.ytm.account.ratings.read = Some(rx);
        } else {
            self.ytm.account.ratings.failed = true;
            self.ytm.account.ratings.refresh_at = Some(Instant::now() + Duration::from_secs(30));
        }
    }

    pub fn toggle_playing_rating(&mut self, positive: bool) {
        let Some(id) = self.playing_yandex_id().map(str::to_owned) else {
            self.set_status("Сначала включи трек Яндекс Музыки");
            return;
        };
        if !self.ytm.account.session.signed_in() {
            self.set_status("Для оценки войди через F6");
            return;
        }
        if self.ytm.account.pending() {
            self.set_status("Дождись завершения запроса");
            return;
        }
        let state = &mut self.ytm.account.ratings;
        if state.values.is_none() || state.failed || state.read.is_some() {
            state.queued = Some((id, positive));
            state.failed = false;
            state.refresh_at = None;
            self.update_playing_rating();
            return;
        }
        let values = state.values.as_ref().unwrap();
        let (chosen, opposite) = if positive {
            (&values.likes, &values.dislikes)
        } else {
            (&values.dislikes, &values.likes)
        };
        let add = !chosen.contains(&id);
        let remove_opposite = add && opposite.contains(&id);
        let action = Mutation::PlayingRating {
            video_id: id,
            positive,
            add,
            remove_opposite,
        };
        self.start_ytm_edit(action);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        config::AppConfig,
        core::{
            queue::ytm_track_id,
            types::TransportState,
            ytm::{
                model::{YtmItem, YtmShelf, track},
                session::Session,
            },
        },
        ui,
    };
    use ratatui::{Terminal, backend::TestBackend};

    #[test]
    fn rating_bar_uses_audible_track_while_browsing_another_song() {
        let (mut app, _, _) = App::for_test(AppConfig::default());
        app.ytm.account.session = Session::fixture_account("Test");
        let make = |id| track(id, id.to_string(), "Artist".into(), None, None, None);
        let YtmItem::Track { item, .. } = make("101") else {
            unreachable!()
        };
        app.queue.replace(
            vec![(ytm_track_id("101"), QueueSource::Ytm(item))],
            0,
            false,
        );
        app.ytm.current.page.shelves = vec![YtmShelf {
            title: "Search".into(),
            items: vec![make("202")],
            continuation: None,
        }];
        app.snapshot.track_id = Some(ytm_track_id("101"));
        app.snapshot.state = TransportState::Paused;
        let mut values = Ratings::default();
        values.likes.insert("101".into());
        values.dislikes.insert("202".into());
        app.ytm.account.ratings.values = Some(values);
        assert_eq!(app.playing_rating_label(), "♥ Нравится");
        let mut terminal = Terminal::new(TestBackend::new(100, 30)).unwrap();
        terminal.draw(|f| ui::draw(f, &mut app)).unwrap();
        assert!(
            app.hitboxes
                .target(&ui::hitboxes::HitAction::PlayingRating(true))
                .is_some()
        );
        assert!(
            app.hitboxes
                .target(&ui::hitboxes::HitAction::PlayingRating(false))
                .is_some()
        );
        app.snapshot.track_id = Some(ytm_track_id("202"));
        assert!(app.playing_yandex_id().is_none());
    }
}
