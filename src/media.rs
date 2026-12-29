use crate::{app::App, core::types::TransportState};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Command {
    Next,
    Previous,
    Toggle,
    Play,
    Pause,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Origin {
    Terminal,
    System,
    Hotkey,
    Window,
    Fallback,
}

#[derive(Default)]
pub struct MediaInput {
    last: Option<(Command, Origin, Instant)>,
    pub disabled: bool,
    pub status: String,
    pub show: bool,
    #[cfg(windows)]
    pub scene: Option<usize>,
}

impl MediaInput {
    fn accept(&mut self, command: Command, source: Origin, now: Instant) -> bool {
        use Command::*;
        // One press can surface via both the desktop session and a physical key.
        if let Some((prev, via, when)) = self.last
            && source != via
            && now.duration_since(when) < Duration::from_millis(240)
            && (prev == command
                || matches!(
                    (prev, command),
                    (Toggle, Play | Pause) | (Play | Pause, Toggle)
                ))
        {
            return false;
        }
        self.last = Some((command, source, now));
        true
    }
    pub fn report(&self) -> String {
        let last = match self.last.map(|(_, source, _)| source) {
            Some(Origin::Terminal) => "терминал",
            Some(Origin::System) => "SMTC",
            Some(Origin::Window) => "окно",
            Some(Origin::Hotkey) => "горячая клавиша",
            Some(Origin::Fallback) => "медиакнопка",
            None => "нет",
        };
        format!("{} · Последняя команда — {last}", self.status)
    }
}

impl App {
    pub fn media_command(&mut self, command: Command, origin: Origin) {
        use Command::*;
        if !self.media.accept(command, origin, Instant::now()) {
            return;
        }
        match command {
            Next => self.next_track(),
            Previous => self.previous_song(),
            Toggle => self.toggle_pause(),
            Play if self.snapshot.state != TransportState::Playing => self.toggle_pause(),
            Pause if self.snapshot.state == TransportState::Playing => self.toggle_pause(),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn one_press_multiple_paths_and_rapid_deliberate_skips() {
        let mut input = MediaInput::default();
        let now = Instant::now();
        assert!(input.accept(Command::Next, Origin::Hotkey, now));
        assert!(!input.accept(
            Command::Next,
            Origin::System,
            now + Duration::from_millis(90)
        ));
        assert!(input.accept(
            Command::Next,
            Origin::Hotkey,
            now + Duration::from_millis(120)
        ));
        assert!(input.accept(
            Command::Previous,
            Origin::Window,
            now + Duration::from_millis(130)
        ));
        assert!(input.accept(
            Command::Pause,
            Origin::System,
            now + Duration::from_millis(160)
        ));
        assert!(!input.accept(
            Command::Toggle,
            Origin::Fallback,
            now + Duration::from_millis(200)
        ));
        assert!(input.accept(
            Command::Toggle,
            Origin::Fallback,
            now + Duration::from_millis(500)
        ));
    }
}
