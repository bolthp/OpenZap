//! Parental control in the app: which channels are locked, and the PIN
//! prompt that opens them until OpenZap is closed.

use eframe::egui;
use openzap::parental::{self, MAX_PIN_LEN};

use super::{Action, App};

/// What a right PIN leads to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum AfterPin {
    Play(usize),
    PlayArchive {
        channel: usize,
        start: i64,
    },
    /// Only unlock (the lock button).
    Unlock,
    /// Lock or unlock one channel (its menu).
    ToggleLock(usize),
    /// Unlock the parental control section of the open settings.
    Settings,
}

#[derive(Debug)]
pub(super) struct PinPrompt {
    pub entry: String,
    pub error: Option<String>,
    pub then: AfterPin,
}

impl PinPrompt {
    fn new(then: AfterPin) -> Self {
        PinPrompt {
            entry: String::new(),
            error: None,
            then,
        }
    }
}

/// The user's answer in the prompt.
#[derive(Clone, Copy)]
enum Answer {
    Submit,
    Cancel,
}

impl App {
    /// The channel is locked by the parental control.
    pub(super) fn is_locked(&self, idx: usize) -> bool {
        self.playlist.channels.get(idx).is_some_and(|c| {
            self.config
                .parental
                .is_locked(c.key(), c.group_title.as_deref())
        })
    }

    /// Locked, and the PIN has not been entered since OpenZap started.
    pub(super) fn needs_pin(&self, idx: usize) -> bool {
        !self.parental_unlocked && self.is_locked(idx)
    }

    pub(super) fn ask_pin(&mut self, then: AfterPin) {
        self.pin_prompt = Some(PinPrompt::new(then));
    }

    /// The lock button: locks again, or asks for the PIN to unlock.
    pub(super) fn toggle_parental_lock(&mut self, time: f64) {
        if !self.config.parental.is_on() {
            return;
        }
        if !self.parental_unlocked {
            self.ask_pin(AfterPin::Unlock);
            return;
        }
        self.relock();
        self.show_osd("Locked channels need the PIN again", time);
    }

    /// Locked channels need the PIN again; a locked one on screen stops.
    fn relock(&mut self) {
        self.parental_unlocked = false;
        if self
            .playing
            .or(self.current)
            .is_some_and(|i| self.is_locked(i))
        {
            self.stop();
        }
    }

    /// After saving changed parental settings: the locks apply right away.
    pub(super) fn lock_parental_now(&mut self) {
        self.relock();
        self.dlog("parental control: settings changed, locked");
        let time = self.ctx.input(|i| i.time);
        self.show_osd("Parental control is on: locked channels need the PIN", time);
    }

    /// Locks or unlocks one channel (needs the PIN).
    pub(super) fn toggle_channel_lock(&mut self, idx: usize, time: f64) {
        if !self.config.parental.is_on() {
            return;
        }
        if !self.parental_unlocked {
            self.ask_pin(AfterPin::ToggleLock(idx));
            return;
        }
        let Some(channel) = self.playlist.channels.get(idx) else {
            return;
        };
        let name = channel.name.clone();
        let locked = self.config.parental.toggle_channel(channel.key());
        self.pending_save = true;
        let text = if locked {
            format!("{name}: locked")
        } else if self.is_locked(idx) {
            format!("{name}: still locked by its group (Settings → Parental control)")
        } else {
            format!("{name}: unlocked")
        };
        self.show_osd(text, time);
    }

    fn pin_accepted(&mut self, then: AfterPin, time: f64) {
        self.parental_unlocked = true;
        self.pin_attempts.succeeded();
        self.dlog("parental control: unlocked");
        match then {
            AfterPin::Play(idx) => self.pending_play = Some(idx),
            AfterPin::PlayArchive { channel, start } => {
                self.actions.push(Action::PlayArchive { channel, start });
            }
            AfterPin::Unlock => {
                self.show_osd("Locked channels are open until OpenZap is closed", time);
            }
            AfterPin::ToggleLock(idx) => self.toggle_channel_lock(idx, time),
            AfterPin::Settings => {
                if let Some(draft) = &mut self.settings {
                    draft.parental_unlocked = true;
                }
            }
        }
    }

    /// Checks the PIN typed into the prompt.
    fn submit_pin(&mut self, time: f64) {
        let Some(prompt) = &mut self.pin_prompt else {
            return;
        };
        if self.pin_attempts.paused_for(time).is_some() {
            return;
        }
        let entry = std::mem::take(&mut prompt.entry);
        if self.config.parental.pin_matches(&entry) {
            let then = prompt.then;
            self.pin_prompt = None;
            self.pin_accepted(then, time);
            return;
        }
        prompt.error = Some("Wrong PIN".into());
        if self.pin_attempts.failed(time) {
            self.dlog("parental control: too many wrong PINs, pausing");
        }
    }

    /// Draws the PIN prompt while one is open.
    pub(super) fn pin_dialog(&mut self, ctx: &egui::Context) {
        let Some(prompt) = &mut self.pin_prompt else {
            return;
        };
        let time = ctx.input(|i| i.time);
        let paused = self.pin_attempts.paused_for(time);
        if paused.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(500));
        }
        let what = match prompt.then {
            AfterPin::Play(_) | AfterPin::PlayArchive { .. } => "This channel is locked.",
            AfterPin::Unlock => "Open the locked channels until OpenZap is closed.",
            AfterPin::ToggleLock(_) => "Changing locks needs the PIN.",
            AfterPin::Settings => "Changing parental control needs the PIN.",
        };
        let modal = egui::Modal::new(egui::Id::unique("pin-prompt")).show(ctx, |ui| {
            ui.set_width(260.0);
            // Read before the field, which takes the key for itself.
            let enter = ui.input(|i| i.key_pressed(egui::Key::Enter));
            ui.heading("Enter the PIN");
            ui.label(what);
            ui.add_space(6.0);
            let field = ui.add_enabled(
                paused.is_none(),
                egui::TextEdit::singleline(&mut prompt.entry)
                    .password(true)
                    .char_limit(MAX_PIN_LEN)
                    .desired_width(f32::INFINITY),
            );
            if paused.is_none() && !field.has_focus() && ui.memory(|m| m.focused().is_none()) {
                field.request_focus();
            }
            prompt.entry.retain(|c| c.is_ascii_digit());
            let mut answer = None;
            if enter && (field.has_focus() || field.lost_focus()) {
                answer = Some(Answer::Submit);
            }
            match (paused, &prompt.error) {
                (Some(left), _) => {
                    let text = format!("Too many wrong PINs. Try again in {} s", left.ceil());
                    ui.colored_label(ui.visuals().error_fg_color, text);
                }
                (None, Some(error)) => {
                    ui.colored_label(ui.visuals().error_fg_color, error.as_str());
                }
                (None, None) => {}
            }
            ui.add_space(6.0);
            // A keypad for touch screens and gamepads.
            egui::Grid::new("pin-keypad")
                .num_columns(3)
                .spacing([6.0, 6.0])
                .show(ui, |ui| {
                    let key = egui::vec2(76.0, 34.0);
                    for row in [["1", "2", "3"], ["4", "5", "6"], ["7", "8", "9"]] {
                        for digit in row {
                            if ui
                                .add_enabled(
                                    paused.is_none(),
                                    egui::Button::new(digit).min_size(key),
                                )
                                .clicked()
                                && prompt.entry.len() < MAX_PIN_LEN
                            {
                                prompt.entry.push_str(digit);
                            }
                        }
                        ui.end_row();
                    }
                    if ui
                        .add_enabled(paused.is_none(), egui::Button::new("⌫").min_size(key))
                        .clicked()
                    {
                        prompt.entry.pop();
                    }
                    if ui
                        .add_enabled(paused.is_none(), egui::Button::new("0").min_size(key))
                        .clicked()
                        && prompt.entry.len() < MAX_PIN_LEN
                    {
                        prompt.entry.push('0');
                    }
                    let ready = paused.is_none() && parental::is_valid_pin(&prompt.entry);
                    if ui
                        .add_enabled(ready, egui::Button::new("OK").min_size(key))
                        .clicked()
                    {
                        answer = Some(Answer::Submit);
                    }
                    ui.end_row();
                });
            ui.add_space(6.0);
            if ui.button("Cancel").clicked() {
                answer = Some(Answer::Cancel);
            }
            answer
        });
        let close = modal.should_close().then_some(Answer::Cancel);
        let answer = modal.inner.or(close);
        match answer {
            Some(Answer::Submit) => self.submit_pin(time),
            Some(Answer::Cancel) => self.pin_prompt = None,
            None => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::demo_data;
    use openzap::parental::{MAX_FAILURES, hash_pin};

    /// The demo playlist with "Example Film" (#1) locked by its group.
    fn locked_app() -> App {
        let (playlist, epg) = demo_data(0);
        let mut app = App::new(playlist, epg, vec![]);
        app.config.parental.pin_hash = Some(hash_pin("1234"));
        app.config.parental.locked_groups.insert("Movies".into());
        app
    }

    fn enter(app: &mut App, pin: &str, time: f64) {
        app.pin_prompt.as_mut().expect("a prompt is open").entry = pin.into();
        app.submit_pin(time);
    }

    #[test]
    fn a_locked_channel_asks_for_the_pin_once() {
        let mut app = locked_app();
        assert!(app.is_locked(1) && !app.is_locked(0));
        app.play(1);
        assert_eq!(app.playing, None);
        assert_eq!(
            app.pin_prompt.as_ref().map(|p| p.then),
            Some(AfterPin::Play(1))
        );

        enter(&mut app, "0000", 1.0);
        assert_eq!(
            app.pin_prompt.as_ref().and_then(|p| p.error.as_deref()),
            Some("Wrong PIN")
        );
        enter(&mut app, "1234", 2.0);
        assert!(app.pin_prompt.is_none() && app.parental_unlocked);
        assert_eq!(app.pending_play, Some(1), "plays after the PIN");
        assert!(!app.needs_pin(1), "open until closed");
    }

    #[test]
    fn without_a_pin_nothing_is_locked() {
        let mut app = locked_app();
        app.config.parental.pin_hash = None;
        assert!(!app.needs_pin(1));
        app.toggle_channel_lock(0, 0.0);
        assert!(app.config.parental.locked_channels.is_empty());
    }

    #[test]
    fn zapping_skips_locked_channels() {
        let mut app = locked_app();
        app.playing = Some(0);
        app.switch_channel(1, 0.0);
        assert_eq!(app.pending_play, Some(2), "Example Film is skipped");
        app.zap = None;
        app.playing = Some(2);
        app.switch_channel(-1, 0.0);
        assert_eq!(app.pending_play, Some(0));

        app.zap = None;
        app.playing = Some(0);
        app.parental_unlocked = true;
        app.switch_channel(1, 0.0);
        assert_eq!(app.pending_play, Some(1), "unlocked: not skipped");
    }

    #[test]
    fn locking_again_stops_a_locked_channel() {
        let mut app = locked_app();
        app.parental_unlocked = true;
        app.playing = Some(1);
        app.current = Some(1);
        app.toggle_parental_lock(0.0);
        assert!(!app.parental_unlocked);
        assert_eq!(app.playing, None);
        // The lock button asks for the PIN to open them again.
        app.toggle_parental_lock(0.0);
        assert_eq!(
            app.pin_prompt.as_ref().map(|p| p.then),
            Some(AfterPin::Unlock)
        );
    }

    #[test]
    fn single_channels_are_locked_with_the_pin() {
        let mut app = locked_app();
        app.toggle_channel_lock(0, 0.0);
        assert_eq!(
            app.pin_prompt.as_ref().map(|p| p.then),
            Some(AfterPin::ToggleLock(0))
        );
        enter(&mut app, "1234", 0.0);
        assert!(app.is_locked(0) && app.pending_save);
        app.toggle_channel_lock(0, 0.0);
        assert!(!app.is_locked(0));
    }

    #[test]
    fn wrong_pins_pause_the_prompt() {
        let mut app = locked_app();
        app.ask_pin(AfterPin::Unlock);
        for _ in 0..MAX_FAILURES {
            enter(&mut app, "0000", 10.0);
        }
        // Even the right PIN waits now.
        enter(&mut app, "1234", 11.0);
        assert!(!app.parental_unlocked);
        enter(&mut app, "1234", 10.0 + parental::PAUSE_SECS + 0.1);
        assert!(app.parental_unlocked);
    }
}
