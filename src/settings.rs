//! The settings dialog. It edits a draft; nothing changes until Save.

use eframe::egui;
use openzap::cache;
use openzap::config::{Config, Profile, SCALES, Theme, UpdatePolicy};
use openzap::lang;
use openzap::parental::{self, Parental};
use openzap::player::{Deinterlace, HardwareDecoding, PlaybackSettings};
use openzap::proxy::{Protocol, ProxyUrl};

use crate::filepick::PickTarget;
use crate::icons;

/// A provider as edited in the dialog.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ProviderDraft {
    pub name: String,
    pub playlist: String,
    pub epg: String,
    /// Its index in `Config::providers`; `None`: added in the dialog.
    pub from: Option<usize>,
}

impl ProviderDraft {
    fn label(&self) -> String {
        Profile {
            name: self.name.clone(),
            playlist: Some(self.playlist.trim().to_string()).filter(|p| !p.is_empty()),
            ..Profile::default()
        }
        .label()
    }
}

/// Everything the dialog can change, copied from the current state.
#[derive(Debug, Clone, PartialEq)]
pub struct SettingsDraft {
    /// The provider being edited: its name and sources. The others wait
    /// in `providers`, whose entry at `editing` is out of date meanwhile.
    pub name: String,
    pub playlist: String,
    pub epg: String,
    pub providers: Vec<ProviderDraft>,
    pub editing: usize,
    pub resume_last: bool,
    pub archive: bool,
    pub playback: PlaybackSettings,
    pub theme: Theme,
    /// Interface scale, percent.
    pub scale_percent: u32,
    pub playlist_update: UpdatePolicy,
    pub epg_update: UpdatePolicy,
    /// Proxy server as typed (empty: none).
    pub proxy: String,
    /// Size of the cache folder (`None`: no cache on disk).
    pub cache_size: Option<u64>,
    /// "Clear" was clicked; the app clears the cache right away.
    pub clear_cache: bool,
    /// A "browse" button was clicked; the app opens the file dialog.
    pub pick_request: Option<PickTarget>,
    /// A file dialog is open (the browse buttons are disabled meanwhile).
    pub picking: bool,
    /// Parental control as it will be saved (the PIN apart).
    pub parental: Parental,
    /// Groups to offer for locking: the playlist's and those locked.
    pub groups: Vec<String>,
    /// The PIN was entered, so parental control can be changed.
    pub parental_unlocked: bool,
    /// A new PIN, typed twice (empty: keep the current one).
    pub new_pin: String,
    pub repeat_pin: String,
    /// Forget the PIN: parental control off.
    pub turn_off: bool,
    /// "Unlock" was clicked; the app asks for the PIN.
    pub unlock_request: bool,
}

impl SettingsDraft {
    /// `playlist` and `epg` are the sources in use (they may come from the
    /// command line rather than the config).
    pub fn new(playlist: &str, epg: &str, config: &Config) -> Self {
        let providers: Vec<ProviderDraft> = config
            .profiles()
            .into_iter()
            .enumerate()
            .map(|(i, p)| ProviderDraft {
                name: p.name,
                playlist: p.playlist.unwrap_or_default(),
                epg: p.epg.unwrap_or_default(),
                from: Some(i),
            })
            .collect();
        SettingsDraft {
            name: providers
                .get(config.active)
                .map(|p| p.name.clone())
                .unwrap_or_default(),
            playlist: playlist.to_string(),
            epg: epg.to_string(),
            providers,
            editing: config.active,
            resume_last: config.resume_last,
            archive: config.archive,
            playback: config.playback.clone(),
            theme: config.view.theme,
            scale_percent: config.view.scale_percent,
            playlist_update: config.playlist_update,
            epg_update: config.epg_update,
            proxy: config.proxy.clone().unwrap_or_default(),
            cache_size: None,
            clear_cache: false,
            pick_request: None,
            picking: false,
            parental: config.parental.clone(),
            groups: config.parental.locked_groups.iter().cloned().collect(),
            parental_unlocked: false,
            new_pin: String::new(),
            repeat_pin: String::new(),
            turn_off: false,
            unlock_request: false,
        }
    }

    /// Puts the edited fields back into `providers`.
    fn store_editing(&mut self) {
        if let Some(p) = self.providers.get_mut(self.editing) {
            p.name = self.name.clone();
            p.playlist = self.playlist.clone();
            p.epg = self.epg.clone();
        }
    }

    /// Edits another provider.
    pub fn edit_provider(&mut self, idx: usize) {
        if idx >= self.providers.len() || idx == self.editing {
            return;
        }
        self.store_editing();
        self.editing = idx;
        let p = &self.providers[idx];
        self.name = p.name.clone();
        self.playlist = p.playlist.clone();
        self.epg = p.epg.clone();
    }

    /// Adds an empty provider and edits it.
    pub fn add_provider(&mut self) {
        self.store_editing();
        self.providers.push(ProviderDraft::default());
        self.editing = self.providers.len() - 1;
        self.name.clear();
        self.playlist.clear();
        self.epg.clear();
    }

    /// Removes the provider being edited (never the last one).
    pub fn remove_provider(&mut self) {
        if self.providers.len() < 2 {
            return;
        }
        self.providers.remove(self.editing);
        let next = self.editing.min(self.providers.len() - 1);
        // Load it without storing the removed one's fields over it.
        self.editing = usize::MAX;
        self.edit_provider(next);
    }

    /// The providers as saved, and which one is used afterwards: the one
    /// edited last.
    pub fn providers_result(&self) -> (Vec<ProviderDraft>, usize) {
        let mut copy = self.clone();
        copy.store_editing();
        let trimmed = copy
            .providers
            .into_iter()
            .map(|p| ProviderDraft {
                name: p.name.trim().to_string(),
                playlist: p.playlist.trim().to_string(),
                epg: p.epg.trim().to_string(),
                from: p.from,
            })
            .collect();
        (trimmed, copy.editing)
    }

    /// Offers the playlist's groups for locking too.
    pub fn add_groups(&mut self, groups: &[String]) {
        self.groups.extend(groups.iter().cloned());
        self.groups.sort();
        self.groups.dedup();
    }

    /// Parental control can be edited: no PIN yet, or it was entered.
    pub fn parental_editable(&self) -> bool {
        !self.parental.is_on() || self.parental_unlocked
    }

    /// Parental control as it is to be saved, with the new PIN.
    pub fn parental_result(&self) -> Parental {
        let mut result = self.parental.clone();
        if self.turn_off {
            result.pin_hash = None;
        } else if parental::is_valid_pin(&self.new_pin) && self.new_pin == self.repeat_pin {
            result.pin_hash = Some(parental::hash_pin(&self.new_pin));
        }
        result
    }
}

impl SettingsDraft {
    /// Why the proxy address cannot be used, if it cannot.
    pub fn proxy_error(&self) -> Option<String> {
        ProxyUrl::parse(&self.proxy).err().map(|e| e.to_string())
    }

    /// Why a language list cannot be used, if one cannot.
    pub fn lang_error(&self) -> Option<String> {
        [&self.playback.audio_lang, &self.playback.sub_lang]
            .into_iter()
            .find_map(|text| lang::parse(text).err())
            .map(|e| e.to_string())
    }

    /// Why the new PIN cannot be used, if it cannot.
    pub fn pin_error(&self) -> Option<&'static str> {
        if self.turn_off || (self.new_pin.is_empty() && self.repeat_pin.is_empty()) {
            None
        } else if !parental::is_valid_pin(&self.new_pin) {
            Some("The PIN needs 4 to 8 digits")
        } else if self.new_pin != self.repeat_pin {
            Some("The two PINs differ")
        } else {
            None
        }
    }

    /// Everything can be saved.
    pub fn is_valid(&self) -> bool {
        self.proxy_error().is_none() && self.lang_error().is_none() && self.pin_error().is_none()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Save,
    Cancel,
}

/// Draws the dialog over the window; returns the user's decision once made.
/// Esc or a click outside counts as Cancel.
pub fn show(ctx: &egui::Context, draft: &mut SettingsDraft) -> Option<Outcome> {
    let response = show_modal(ctx, draft);
    response
        .inner
        .or_else(|| response.should_close().then_some(Outcome::Cancel))
}

/// Preferred width of the dialog, in points.
const DIALOG_WIDTH: f32 = 520.0;
/// Space kept free around the dialog on small windows.
const DIALOG_MARGIN: f32 = 24.0;
/// Height of everything but the scrolling part: title, button row and
/// the dialog's frame.
const DIALOG_CHROME_HEIGHT: f32 = 110.0;
/// The scrolling part never gets smaller than this.
const MIN_BODY_HEIGHT: f32 = 80.0;

/// Dialog width and the largest height of its scrolling part for a
/// window of the given size, so that the dialog (and its Save button)
/// always fits, e.g. on a 1280×800 Steam Deck.
fn dialog_size(window: egui::Vec2) -> (f32, f32) {
    let width = DIALOG_WIDTH.min(window.x - 2.0 * DIALOG_MARGIN).max(0.0);
    let body = (window.y - 2.0 * DIALOG_MARGIN - DIALOG_CHROME_HEIGHT).max(MIN_BODY_HEIGHT);
    (width, body)
}

fn show_modal(
    ctx: &egui::Context,
    draft: &mut SettingsDraft,
) -> egui::ModalResponse<Option<Outcome>> {
    let (width, body_height) = dialog_size(ctx.content_rect().size());
    egui::Modal::new(egui::Id::unique("settings")).show(ctx, |ui| {
        ui.set_width(width);
        ui.heading("Settings");
        ui.add_space(8.0);

        // The settings scroll when the window is too low for them; the
        // title and the buttons stay in view.
        egui::ScrollArea::vertical()
            .max_height(body_height)
            .show(ui, |ui| body(ui, draft));

        ui.add_space(12.0);
        ui.separator();
        let mut outcome = None;
        ui.horizontal(|ui| {
            ui.weak(version_label());
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                // Nothing invalid can be saved; the field says why.
                let valid = draft.is_valid();
                if ui.add_enabled(valid, egui::Button::new("Save")).clicked() {
                    outcome = Some(Outcome::Save);
                }
                if ui.button("Cancel").clicked() {
                    outcome = Some(Outcome::Cancel);
                }
            });
        });
        outcome
    })
}

/// The settings themselves (the scrolling part of the dialog).
fn body(ui: &mut egui::Ui, draft: &mut SettingsDraft) {
    section(ui, "Sources");
    egui::Grid::new("settings-sources")
        .num_columns(2)
        .spacing([12.0, 8.0])
        .show(ui, |ui| {
            ui.label("Provider");
            provider_row(ui, draft);
            ui.end_row();
            ui.label("Name");
            ui.add(
                egui::TextEdit::singleline(&mut draft.name)
                    .hint_text("optional")
                    .desired_width(f32::INFINITY),
            );
            ui.end_row();
            ui.label("Playlist");
            source_field(
                ui,
                &mut draft.playlist,
                "file path or URL (.m3u, .m3u8)",
                PickTarget::Playlist,
                &mut draft.pick_request,
                draft.picking,
            );
            ui.end_row();
            ui.label("Programme guide");
            source_field(
                ui,
                &mut draft.epg,
                "optional: file path or URL (.xml, .xml.gz)",
                PickTarget::Epg,
                &mut draft.pick_request,
                draft.picking,
            );
            ui.end_row();
        });

    if draft.providers.len() > 1 {
        ui.small(
            "Save shows the provider chosen here; switch between them above the channel \
             list. Favorites, locked channels and groups and channel settings are kept \
             per provider.",
        );
    }

    section(ui, "Updates");
    egui::Grid::new("settings-updates")
        .num_columns(2)
        .spacing([12.0, 8.0])
        .show(ui, |ui| {
            ui.label("Update the playlist");
            policy_combo(ui, "playlist-update", &mut draft.playlist_update);
            ui.end_row();
            ui.label("Update the guide");
            policy_combo(ui, "epg-update", &mut draft.epg_update);
            ui.end_row();
        });
    ui.small(
        "For sources from the internet: in between, the copy saved last time is used \
         (also when the server cannot be reached). Local files are read on every start. \
         The reload button in the channel list always downloads.",
    );

    section(ui, "Network");
    egui::Grid::new("settings-network")
        .num_columns(2)
        .spacing([12.0, 8.0])
        .show(ui, |ui| {
            ui.label("Proxy");
            ui.add(
                egui::TextEdit::singleline(&mut draft.proxy)
                    .hint_text("optional: host:port, http://… or socks5://…")
                    .desired_width(f32::INFINITY),
            );
            ui.end_row();
        });
    match (draft.proxy_error(), ProxyUrl::parse(&draft.proxy)) {
        (Some(error), _) => {
            ui.colored_label(ui.visuals().error_fg_color, error);
        }
        (None, Ok(Some(p))) if p.protocol() != Protocol::Http => {
            ui.small(
                "A SOCKS proxy is used for playlists, guides and logos only: streams \
                 cannot go through it and are opened directly. Use an HTTP proxy to \
                 send streams through it too.",
            );
        }
        _ => {
            ui.small(
                "For playlists, guides, logos and streams. A user name and password \
                 go before the host: http://user:password@host:port.",
            );
        }
    }

    section(ui, "Playback");
    egui::Grid::new("settings-playback")
        .num_columns(2)
        .spacing([12.0, 8.0])
        .show(ui, |ui| {
            ui.label("Hardware decoding");
            egui::ComboBox::from_id_salt("hwdec")
                .selected_text(hwdec_label(draft.playback.hwdec))
                .show_ui(ui, |ui| {
                    for mode in [HardwareDecoding::Off, HardwareDecoding::Auto] {
                        ui.selectable_value(&mut draft.playback.hwdec, mode, hwdec_label(mode));
                    }
                });
            ui.end_row();
            ui.label("Deinterlacing");
            egui::ComboBox::from_id_salt("deinterlace")
                .selected_text(deinterlace_label(draft.playback.deinterlace))
                .show_ui(ui, |ui| {
                    for mode in Deinterlace::ALL {
                        let label = deinterlace_label(mode);
                        ui.selectable_value(&mut draft.playback.deinterlace, mode, label);
                    }
                });
            ui.end_row();
            ui.label("Network buffer");
            ui.add(
                egui::Slider::new(
                    &mut draft.playback.buffer_secs,
                    PlaybackSettings::MIN_BUFFER_SECS..=PlaybackSettings::MAX_BUFFER_SECS,
                )
                .suffix(" s"),
            );
            ui.end_row();
            ui.label("Audio language");
            ui.add(
                egui::TextEdit::singleline(&mut draft.playback.audio_lang)
                    .hint_text("optional: e.g. ru, en")
                    .desired_width(f32::INFINITY),
            );
            ui.end_row();
            ui.label("Subtitle language");
            ui.add(
                egui::TextEdit::singleline(&mut draft.playback.sub_lang)
                    .hint_text("optional: e.g. en")
                    .desired_width(f32::INFINITY),
            );
            ui.end_row();
        });
    if let Some(error) = draft.lang_error() {
        ui.colored_label(ui.visuals().error_fg_color, error);
    }
    ui.small(
        "A larger buffer helps with unstable connections; switching channels may take longer. \
         Languages: the first one a channel has is chosen when it starts (ru also finds rus); \
         subtitles in those languages are shown. A and S still switch. \
         Deinterlacing removes the comb lines of interlaced TV; D changes it for one channel.",
    );

    section(ui, "Archive");
    ui.checkbox(
        &mut draft.archive,
        "Show past programmes the provider keeps",
    );
    ui.small(
        "For playlists with an archive (catch-up). Recordings stay on the provider's \
         server; nothing is saved on this computer. Off: the guide keeps only a few \
         hours of the past, which uses less memory.",
    );

    parental_section(ui, draft);

    section(ui, "Interface");
    egui::Grid::new("settings-interface")
        .num_columns(2)
        .spacing([12.0, 8.0])
        .show(ui, |ui| {
            ui.label("Theme");
            egui::ComboBox::from_id_salt("theme")
                .selected_text(draft.theme.label())
                .show_ui(ui, |ui| {
                    for theme in Theme::ALL {
                        ui.selectable_value(&mut draft.theme, theme, theme.label());
                    }
                });
            ui.end_row();
            ui.label("Size of text and controls");
            egui::ComboBox::from_id_salt("scale")
                .selected_text(scale_label(draft.scale_percent))
                .show_ui(ui, |ui| {
                    for percent in SCALES {
                        ui.selectable_value(
                            &mut draft.scale_percent,
                            percent,
                            scale_label(percent),
                        );
                    }
                });
            ui.end_row();
        });
    ui.small("Larger for small screens or watching from the couch. Also: Ctrl with + or −.");

    if let Some(size) = draft.cache_size {
        section(ui, "Cache");
        ui.horizontal(|ui| {
            ui.label(format!(
                "Logos and saved playlists and guides: {}",
                cache::format_size(size)
            ));
            let clear = ui
                .add_enabled(size > 0, egui::Button::new("Clear"))
                .on_hover_text("Deletes them now; they are downloaded again when needed");
            if clear.clicked() {
                draft.clear_cache = true;
            }
        });
    }

    section(ui, "Startup");
    ui.checkbox(&mut draft.resume_last, "Resume the last channel on start");
}

/// A text field for a path or URL with a "browse" button after it.
/// Which provider is edited, and buttons to add or remove one.
fn provider_row(ui: &mut egui::Ui, draft: &mut SettingsDraft) {
    ui.horizontal(|ui| {
        let buttons = 2.0 * (ui.spacing().interact_size.y + 8.0 + ui.spacing().item_spacing.x);
        let mut labels: Vec<String> = draft.providers.iter().map(ProviderDraft::label).collect();
        let current = ProviderDraft {
            name: draft.name.clone(),
            playlist: draft.playlist.clone(),
            ..ProviderDraft::default()
        };
        labels[draft.editing] = current.label();
        let mut chosen = None;
        egui::ComboBox::from_id_salt("settings-provider")
            .selected_text(labels[draft.editing].as_str())
            .width((ui.available_width() - buttons).max(40.0))
            .truncate()
            .show_ui(ui, |ui| {
                for (i, label) in labels.iter().enumerate() {
                    if ui.selectable_label(i == draft.editing, label).clicked() {
                        chosen = Some(i);
                    }
                }
            });
        if let Some(i) = chosen {
            draft.edit_provider(i);
        }
        if ui
            .add(icons::button(icons::PLUS))
            .on_hover_text("Add a provider: another playlist with its guide")
            .clicked()
        {
            draft.add_provider();
        }
        if ui
            .add_enabled(draft.providers.len() > 1, icons::button(icons::TRASH))
            .on_hover_text("Remove this provider with its favorites")
            .clicked()
        {
            draft.remove_provider();
        }
    });
}

fn source_field(
    ui: &mut egui::Ui,
    value: &mut String,
    hint: &str,
    target: PickTarget,
    request: &mut Option<PickTarget>,
    picking: bool,
) {
    ui.horizontal(|ui| {
        let button_width = 72.0;
        ui.add(
            egui::TextEdit::singleline(value)
                .hint_text(hint)
                .desired_width(ui.available_width() - button_width - ui.spacing().item_spacing.x),
        );
        let browse = ui
            .add_enabled(
                !picking,
                egui::Button::new("Browse…").min_size(egui::vec2(button_width, 0.0)),
            )
            .on_hover_text("Choose a file");
        if browse.clicked() {
            *request = Some(target);
        }
    });
}

/// "OpenZap 0.4.1", shown at the bottom of the dialog.
fn version_label() -> &'static str {
    concat!("OpenZap ", env!("CARGO_PKG_VERSION"))
}

fn policy_combo(ui: &mut egui::Ui, id: &str, policy: &mut UpdatePolicy) {
    egui::ComboBox::from_id_salt(id)
        .selected_text(policy.label())
        .width(220.0)
        .show_ui(ui, |ui| {
            for p in UpdatePolicy::ALL {
                ui.selectable_value(policy, p, p.label());
            }
        });
}

fn section(ui: &mut egui::Ui, title: &str) {
    ui.add_space(6.0);
    ui.strong(title);
    ui.add_space(2.0);
}

fn parental_section(ui: &mut egui::Ui, draft: &mut SettingsDraft) {
    section(ui, "Parental control");
    if !draft.parental_editable() {
        ui.horizontal(|ui| {
            ui.label("Locked groups and channels need the PIN.");
            if ui.button("Unlock to change…").clicked() {
                draft.unlock_request = true;
            }
        });
        return;
    }
    let on = draft.parental.is_on();
    egui::Grid::new("settings-parental")
        .num_columns(2)
        .spacing([12.0, 8.0])
        .show(ui, |ui| {
            ui.label(if on { "New PIN" } else { "PIN" });
            ui.add_enabled(
                !draft.turn_off,
                pin_field(
                    &mut draft.new_pin,
                    if on { "empty: keep" } else { "4–8 digits" },
                ),
            );
            ui.end_row();
            ui.label("Repeat the PIN");
            ui.add_enabled(!draft.turn_off, pin_field(&mut draft.repeat_pin, ""));
            ui.end_row();
        });
    for pin in [&mut draft.new_pin, &mut draft.repeat_pin] {
        pin.retain(|c| c.is_ascii_digit());
    }
    if let Some(error) = draft.pin_error() {
        ui.colored_label(ui.visuals().error_fg_color, error);
    }
    if on {
        ui.checkbox(
            &mut draft.turn_off,
            "Turn parental control off (forget the PIN)",
        );
    }
    if !draft.groups.is_empty() {
        ui.add_space(4.0);
        ui.label("Locked groups");
        egui::ScrollArea::vertical()
            .id_salt("locked-groups")
            .max_height(160.0)
            .show(ui, |ui| {
                for group in &draft.groups {
                    let mut locked = draft.parental.locked_groups.contains(group);
                    if ui.checkbox(&mut locked, group.as_str()).changed() {
                        if locked {
                            draft.parental.locked_groups.insert(group.clone());
                        } else {
                            draft.parental.locked_groups.remove(group);
                        }
                    }
                }
            });
    }
    ui.small(
        "Locked channels keep a lock in the list, are skipped when switching channels \
         and play only after the PIN is entered; then all of them stay open until \
         OpenZap is closed or the lock button above the list is clicked. Single \
         channels: right-click one in the list. The PIN keeps children out; it is \
         no protection against someone who can edit the settings file.",
    );
}

fn pin_field<'a>(pin: &'a mut String, hint: &'a str) -> egui::TextEdit<'a> {
    egui::TextEdit::singleline(pin)
        .password(true)
        .char_limit(parental::MAX_PIN_LEN)
        .hint_text(hint)
        .desired_width(120.0)
}

fn scale_label(percent: u32) -> String {
    format!("{percent} %")
}

fn deinterlace_label(mode: Deinterlace) -> &'static str {
    match mode {
        Deinterlace::Auto => "Auto (interlaced video)",
        Deinterlace::On => "On (all video)",
        Deinterlace::Off => "Off",
    }
}

fn hwdec_label(mode: HardwareDecoding) -> &'static str {
    match mode {
        HardwareDecoding::Off => "Off (CPU)",
        HardwareDecoding::Auto => "Auto (GPU when possible)",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn providers_are_added_edited_and_removed() {
        let config = Config::parse("playlist=/tv/a.m3u\nepg=/tv/a.xml\n");
        let mut d = SettingsDraft::new("/tv/a.m3u", "/tv/a.xml", &config);
        assert_eq!((d.providers.len(), d.editing), (1, 0));

        d.add_provider();
        assert_eq!(d.editing, 1);
        assert!(d.playlist.is_empty() && d.epg.is_empty());
        d.name = " Home ".into();
        d.playlist = "/tv/home.m3u ".into();

        d.edit_provider(0);
        assert_eq!(d.playlist, "/tv/a.m3u", "the first one's fields are back");
        d.epg.clear();
        d.edit_provider(1);
        assert_eq!(d.name, " Home ");

        let (providers, active) = d.providers_result();
        assert_eq!(active, 1, "the one edited last is used");
        assert_eq!(providers[0].epg, "", "edits of the other one are kept");
        assert_eq!(
            (providers[1].name.as_str(), providers[1].playlist.as_str()),
            ("Home", "/tv/home.m3u")
        );
        assert_eq!((providers[0].from, providers[1].from), (Some(0), None));

        d.remove_provider();
        assert_eq!((d.providers.len(), d.editing), (1, 0));
        assert_eq!(d.playlist, "/tv/a.m3u");
        d.remove_provider();
        assert_eq!(d.providers.len(), 1, "the last one stays");
    }

    #[test]
    fn dialog_size_follows_the_window() {
        // Roomy window: preferred width, plenty of height.
        let (w, h) = dialog_size(egui::vec2(2560.0, 1440.0));
        assert_eq!(w, DIALOG_WIDTH);
        assert!(h > 1000.0);
        // Steam Deck: the whole dialog stays within 800 points.
        let (w, h) = dialog_size(egui::vec2(1280.0, 800.0));
        assert_eq!(w, DIALOG_WIDTH);
        assert!(h + DIALOG_CHROME_HEIGHT + 2.0 * DIALOG_MARGIN <= 800.0);
        // Narrow and low: shrinks, but never below the minimum.
        let (w, h) = dialog_size(egui::vec2(400.0, 100.0));
        assert_eq!(w, 400.0 - 2.0 * DIALOG_MARGIN);
        assert_eq!(h, MIN_BODY_HEIGHT);
        assert_eq!(dialog_size(egui::Vec2::ZERO).0, 0.0);
    }

    /// Lays the dialog out in a window of `size`; returns its rectangle.
    fn dialog_rect(size: egui::Vec2) -> egui::Rect {
        let ctx = egui::Context::default();
        let mut draft = SettingsDraft::new("", "", &Config::default());
        draft.cache_size = Some(1024); // the "Cache" section is shown too
        let mut rect = egui::Rect::NOTHING;
        // The first frames only measure; the layout settles after that.
        for _ in 0..4 {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| {
                rect = show_modal(ui.ctx(), &mut draft).response.rect;
            });
            output.textures_delta.clear(); // nothing renders them here
        }
        rect
    }

    #[test]
    fn dialog_fits_small_windows() {
        for size in [
            egui::vec2(1280.0, 800.0), // Steam Deck
            egui::vec2(1280.0, 720.0),
            egui::vec2(720.0, 480.0), // the smallest window allowed
            egui::vec2(640.0, 400.0), // Steam Deck at 200 %
            egui::vec2(360.0, 240.0), // the smallest window at 200 %
        ] {
            let window = egui::Rect::from_min_size(egui::Pos2::ZERO, size);
            let rect = dialog_rect(size);
            assert!(rect.is_positive(), "{size:?}: {rect:?}");
            assert!(window.contains_rect(rect), "{size:?}: {rect:?}");
        }
    }

    #[test]
    fn dialog_scrolls_only_when_the_window_is_low() {
        // With enough room the dialog is as tall as its contents.
        let tall = dialog_rect(egui::vec2(1920.0, 2000.0));
        let roomy = dialog_rect(egui::vec2(1920.0, 1200.0));
        assert_eq!(tall.height(), roomy.height());
        // The contents do not fit the smallest window: there they scroll.
        let low = dialog_rect(egui::vec2(720.0, 480.0));
        assert!(low.height() < tall.height());
    }

    #[test]
    fn a_new_pin_is_checked_and_hashed() {
        let mut draft = SettingsDraft::new("", "", &Config::default());
        assert!(draft.parental_editable(), "no PIN yet");
        draft.new_pin = "12".into();
        assert_eq!(draft.pin_error(), Some("The PIN needs 4 to 8 digits"));
        draft.new_pin = "1234".into();
        draft.repeat_pin = "1243".into();
        assert_eq!(draft.pin_error(), Some("The two PINs differ"));
        assert!(!draft.is_valid());
        draft.repeat_pin = "1234".into();
        assert!(draft.is_valid());
        assert!(draft.parental_result().pin_matches("1234"));
    }

    #[test]
    fn parental_control_is_read_only_until_unlocked() {
        let mut config = Config::default();
        config.parental.pin_hash = Some(parental::hash_pin("1234"));
        config.parental.locked_groups.insert("Adult".into());
        let mut draft = SettingsDraft::new("", "", &config);
        draft.add_groups(&["News".into(), "Adult".into()]);
        assert_eq!(draft.groups, ["Adult", "News"]);
        assert!(!draft.parental_editable());
        draft.parental_unlocked = true;
        assert!(draft.parental_editable());
        // An empty new PIN keeps the old one; turning off forgets it.
        assert!(draft.parental_result().pin_matches("1234"));
        draft.new_pin = "x".into();
        draft.turn_off = true;
        assert!(draft.is_valid());
        assert!(!draft.parental_result().is_on());
    }

    #[test]
    fn language_lists_are_checked() {
        let mut draft = SettingsDraft::new("", "", &Config::default());
        assert!(draft.is_valid());
        draft.playback.audio_lang = "ru, en".into();
        draft.playback.sub_lang = "uk".into();
        assert!(draft.is_valid());
        draft.playback.sub_lang = "ukrainian!".into();
        assert!(draft.lang_error().unwrap().contains("ukrainian!"));
        assert!(!draft.is_valid());
    }

    #[test]
    fn proxy_address_is_checked() {
        let mut draft = SettingsDraft::new("", "", &Config::default());
        assert_eq!(draft.proxy, "");
        assert_eq!(draft.proxy_error(), None, "no proxy is fine");
        draft.proxy = "socks5://127.0.0.1:1080".into();
        assert_eq!(draft.proxy_error(), None);
        draft.proxy = "proxy.example.com:port".into();
        assert!(draft.proxy_error().unwrap().contains("port"));
        let config = Config {
            proxy: Some("http://proxy.example.com:3128".into()),
            ..Config::default()
        };
        assert_eq!(
            SettingsDraft::new("", "", &config).proxy,
            "http://proxy.example.com:3128"
        );
    }

    #[test]
    fn version_label_names_the_build() {
        assert_eq!(
            version_label(),
            format!("OpenZap {}", env!("CARGO_PKG_VERSION"))
        );
    }
}
