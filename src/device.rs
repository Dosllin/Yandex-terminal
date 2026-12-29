//! Output disappearance detection runs off the input and audio threads.
use crate::{
    app::App,
    core::types::{AudioCommand, TransportState},
};
use crossbeam_channel::{Receiver, bounded};
use std::time::{Duration, Instant};
#[derive(Default)]
pub struct Monitor {
    next: Option<Instant>,
    pending: Option<Receiver<(String, bool)>>,
    present: Option<String>,
}
impl App {
    pub fn monitor_output(&mut self) {
        let d = &mut self.monitor;
        if !self.fusion.settings.unplug || self.snapshot.state != TransportState::Playing {
            *d = Monitor::default();
            return;
        }
        let Some(out) = self.snapshot.output_format.as_ref() else {
            return;
        };
        if let Some(rx) = &d.pending {
            match rx.try_recv() {
                Ok((name, found)) => {
                    d.pending = None;
                    if name == out.device_name {
                        if found {
                            d.present = Some(name)
                        } else if d.present.as_ref() == Some(&name) {
                            d.present = None;
                            let _ = self.audio.cmd_tx.send(AudioCommand::SetPaused(true));
                            self.set_status("Устройство вывода отключено · пауза")
                        }
                    }
                }
                Err(crossbeam_channel::TryRecvError::Disconnected) => d.pending = None,
                _ => {}
            }
            return;
        }
        if d.next.is_some_and(|t| t > Instant::now()) {
            return;
        }
        d.next = Some(Instant::now() + Duration::from_secs(2));
        let name = out.device_name.clone();
        let (tx, rx) = bounded(1);
        d.pending = Some(rx);
        std::thread::spawn(move || {
            let found = crate::core::audio::shared::list_output_devices().contains(&name);
            let _ = tx.send((name, found));
        });
    }
}
