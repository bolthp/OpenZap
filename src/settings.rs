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

/// A page of the dialog.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub enum Tab {
    #[default]
    Sources,
    Playback,
    Interface,
    Network,
    Parental,
}

impl Tab {
    pub const ALL: [Tab; 5] = [
        Tab::Sources,
        Tab::Playback,
        Tab::Interface,
        Tab::Network,
        Tab::Parental,
    ];

    fn label(self) -> &'static str {
        match self {
            Tab::Sources => "Sources",
            Tab::Playback => "Playback",
            Tab::Interface => "Interface",
            Tab::Network => "Network",
            Tab::Parental => "Parental control",
        }
    }

    /// The tab `delta` steps away, wrapping around.
    pub fn step(self, delta: isize) -> Tab {
        let n = Self::ALL.len() as isize;
        let i = Self::ALL.iter().position(|&t| t == self).unwrap_or(0) as isize;
        Self::ALL[(i + delta).rem_euclid(n) as usize]
    }
}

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
    /// The page shown.
    pub tab: Tab,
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
            tab: Tab::default(),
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
        Tab::ALL.into_iter().all(|tab| !self.has_error(tab))
    }

    /// Something on this page keeps Save disabled.
    pub fn has_error(&self, tab: Tab) -> bool {
        match tab {
            Tab::Playback => self.lang_error().is_some(),
            Tab::Network => self.proxy_error().is_some(),
            Tab::Parental => self.pin_error().is_some(),
            Tab::Sources | Tab::Interface => false,
        }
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
/// Height of everything but the scrolling part: title, tabs, button row
/// and the dialog's frame.
const DIALOG_CHROME_HEIGHT: f32 = 150.0;
/// The pages keep this height (if the window allows), so the dialog does
/// not jump when switching between them.
const PAGE_HEIGHT: f32 = 400.0;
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
        tab_keys(ui, draft);
        let start_focus = arrow_pressed(ui) && ui.memory(|m| m.focused().is_none());
        tab_bar(ui, draft);
        ui.separator();

        // A page scrolls when the window is too low for it; the title,
        // the tabs and the buttons stay in view.
        egui::ScrollArea::vertical()
            .id_salt(draft.tab)
            .max_height(body_height)
            .show(ui, |ui| {
                ui.set_min_height(PAGE_HEIGHT.min(body_height));
                ui.set_width(ui.available_width());
                if start_focus {
                    // The next widget asking for focus, the page's first.
                    ui.memory_mut(|m| m.move_focus(egui::FocusDirection::Next));
                }
                page(ui, draft);
            });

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

/// An arrow key (a gamepad's D-pad or stick) was pressed. egui moves the
/// focus with arrows only from a focused widget, and on opening or after
/// a page switch none is: then the first arrow focuses the page's first.
fn arrow_pressed(ui: &egui::Ui) -> bool {
    use egui::Key;
    ui.input(|i| {
        i.events.iter().any(|e| {
            matches!(e, egui::Event::Key {
                key: Key::ArrowUp | Key::ArrowDown | Key::ArrowLeft | Key::ArrowRight,
                pressed: true,
                modifiers,
                ..
            } if !modifiers.any())
        })
    })
}

/// PageUp / PageDown (a gamepad's LB / RB) and Ctrl + (Shift +) Tab
/// switch pages.
fn tab_keys(ui: &egui::Ui, draft: &mut SettingsDraft) {
    use egui::{Key, Modifiers};
    // With Shift first: Ctrl alone would match Ctrl + Shift too.
    let step = ui.input_mut(|i| {
        if i.consume_key(Modifiers::NONE, Key::PageUp)
            || i.consume_key(Modifiers::CTRL | Modifiers::SHIFT, Key::Tab)
        {
            -1
        } else if i.consume_key(Modifiers::NONE, Key::PageDown)
            || i.consume_key(Modifiers::CTRL, Key::Tab)
        {
            1
        } else {
            0
        }
    });
    if step != 0 {
        draft.tab = draft.tab.step(step);
    }
}

/// The page buttons; a page with something to fix is marked.
fn tab_bar(ui: &mut egui::Ui, draft: &mut SettingsDraft) {
    ui.horizontal_wrapped(|ui| {
        for tab in Tab::ALL {
            let mut text = egui::RichText::new(tab.label());
            if draft.has_error(tab) {
                text = text.color(ui.visuals().error_fg_color);
            }
            let button = egui::Button::selectable(draft.tab == tab, text)
                .min_size(egui::vec2(0.0, ui.spacing().interact_size.y + 6.0));
            if ui
                .add(button)
                .on_hover_text("Pages: PgUp / PgDn or Ctrl+Tab; gamepad: LB / RB")
                .clicked()
            {
                draft.tab = tab;
            }
        }
    });
}

/// The settings on the page shown.
fn page(ui: &mut egui::Ui, draft: &mut SettingsDraft) {
    match draft.tab {
        Tab::Sources => sources_page(ui, draft),
        Tab::Playback => playback_page(ui, draft),
        Tab::Interface => interface_page(ui, draft),
        Tab::Network => network_page(ui, draft),
        Tab::Parental => parental_section(ui, draft),
    }
}

fn sources_page(ui: &mut egui::Ui, draft: &mut SettingsDraft) {
    ui.add_space(6.0);
    egui::Grid::new("settings-sources")
        .num_columns(2)
        .spacing([12.0, 8.0])
        .show(ui, |ui| {
            ui.label("Provider");
            provider_row(ui, draft);
            ui.end_row();
            ui.label("Name");
            ui.add(
                up_down_leave(egui::TextEdit::singleline(&mut draft.name))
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
            "Save shows the provider chosen here. Switch between them above the channel \
             list, with P / Shift+P or with View + LB / RB on a gamepad. Favorites, locked channels and groups and channel settings are kept \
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
}

fn network_page(ui: &mut egui::Ui, draft: &mut SettingsDraft) {
    section(ui, "Proxy");
    egui::Grid::new("settings-network")
        .num_columns(2)
        .spacing([12.0, 8.0])
        .show(ui, |ui| {
            ui.label("Proxy");
            ui.add(
                up_down_leave(egui::TextEdit::singleline(&mut draft.proxy))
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
    cache_section(ui, draft);
}

fn playback_page(ui: &mut egui::Ui, draft: &mut SettingsDraft) {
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
                up_down_leave(egui::TextEdit::singleline(&mut draft.playback.audio_lang))
                    .hint_text("optional: e.g. ru, en")
                    .desired_width(f32::INFINITY),
            );
            ui.end_row();
            ui.label("Subtitle language");
            ui.add(
                up_down_leave(egui::TextEdit::singleline(&mut draft.playback.sub_lang))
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

    section(ui, "Startup");
    ui.checkbox(&mut draft.resume_last, "Resume the last channel on start");
}

fn interface_page(ui: &mut egui::Ui, draft: &mut SettingsDraft) {
    section(ui, "Appearance");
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
}

fn cache_section(ui: &mut egui::Ui, draft: &mut SettingsDraft) {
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
}

/// Which provider is edited, and buttons to add or remove one.
fn provider_row(ui: &mut egui::Ui, draft: &mut SettingsDraft) {
    // From the right: the buttons, then the list in the room left.
    let width = ui.available_width();
    ui.allocate_ui_with_layout(
        egui::vec2(width, ui.spacing().interact_size.y),
        egui::Layout::right_to_left(egui::Align::Center),
        |ui| {
            if ui
                .add_enabled(draft.providers.len() > 1, icons::button(icons::TRASH))
                .on_hover_text("Remove this provider with its favorites")
                .clicked()
            {
                draft.remove_provider();
            }
            if ui
                .add(icons::button(icons::PLUS))
                .on_hover_text("Add a provider: another playlist with its guide")
                .clicked()
            {
                draft.add_provider();
            }
            // After the buttons, which may have changed the list.
            let mut labels: Vec<String> =
                draft.providers.iter().map(ProviderDraft::label).collect();
            let current = ProviderDraft {
                name: draft.name.clone(),
                playlist: draft.playlist.clone(),
                ..ProviderDraft::default()
            };
            labels[draft.editing] = current.label();
            let mut chosen = None;
            egui::ComboBox::from_id_salt("settings-provider")
                .selected_text(labels[draft.editing].as_str())
                .width(ui.available_width())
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
        },
    );
}

/// A text field for a path or URL with a "browse" button after it.
fn source_field(
    ui: &mut egui::Ui,
    value: &mut String,
    hint: &str,
    target: PickTarget,
    request: &mut Option<PickTarget>,
    picking: bool,
) {
    // The button first (from the right), so the field takes what is left
    // whatever the button's width at this text size.
    let width = ui.available_width();
    ui.allocate_ui_with_layout(
        egui::vec2(width, ui.spacing().interact_size.y),
        egui::Layout::right_to_left(egui::Align::Center),
        |ui| {
            let browse = ui
                .add_enabled(!picking, egui::Button::new("Browse…"))
                .on_hover_text("Choose a file");
            if browse.clicked() {
                *request = Some(target);
            }
            ui.add(
                up_down_leave(egui::TextEdit::singleline(value))
                    .hint_text(hint)
                    .desired_width(ui.available_width()),
            );
        },
    );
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
        ui.label(egui::RichText::new("On: a PIN is set").strong());
        ui.label(locked_summary(&draft.parental));
        if ui.button("Enter the PIN to change…").clicked() {
            draft.unlock_request = true;
        }
        return;
    }
    let on = draft.parental.is_on();
    let fields = egui::Grid::new("settings-parental")
        .num_columns(2)
        .spacing([12.0, 8.0])
        .show(ui, |ui| {
            ui.label(if on { "New PIN" } else { "PIN" });
            let new = ui.add_enabled(
                !draft.turn_off,
                pin_field(
                    &mut draft.new_pin,
                    if on { "empty: keep" } else { "4–8 digits" },
                ),
            );
            ui.end_row();
            ui.label("Repeat the PIN");
            let repeat = ui.add_enabled(!draft.turn_off, pin_field(&mut draft.repeat_pin, ""));
            ui.end_row();
            [new.id, repeat.id]
        });
    for (pin, id) in [&mut draft.new_pin, &mut draft.repeat_pin]
        .into_iter()
        .zip(fields.inner)
    {
        pin.retain(|c| c.is_ascii_digit());
        pin_cursor_to_end(ui.ctx(), id, pin.chars().count());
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
                    let check = ui.checkbox(&mut locked, group.as_str());
                    keep_in_view(&check);
                    if check.changed() {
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
         a channel without a lock is played or the lock button above the list is \
         clicked. Single \
         channels: right-click one in the list. The PIN keeps children out; it is \
         no protection against someone who can edit the settings file.",
    );
}

/// What is locked, for the read-only parental page.
fn locked_summary(parental: &Parental) -> String {
    let groups = &parental.locked_groups;
    let channels = parental.locked_channels.len();
    let mut parts = Vec::new();
    if !groups.is_empty() {
        let names: Vec<&str> = groups.iter().map(String::as_str).collect();
        let noun = if groups.len() == 1 { "group" } else { "groups" };
        parts.push(format!("{noun} {}", names.join(", ")));
    }
    if channels > 0 {
        let noun = if channels == 1 { "channel" } else { "channels" };
        parts.push(format!("{channels} single {noun}"));
    }
    if parts.is_empty() {
        "Nothing is locked yet.".to_string()
    } else {
        format!("Locked: {}.", parts.join("; "))
    }
}

/// Keeps the cursor of a PIN field after the last digit. The digits are
/// hidden, so a cursor elsewhere only confuses, and the keypad and the
/// digit filter change the text behind the field's back.
pub fn pin_cursor_to_end(ctx: &egui::Context, field: egui::Id, len: usize) {
    use egui::text::{CCursor, CCursorRange};
    let Some(mut state) = egui::TextEdit::load_state(ctx, field) else {
        return;
    };
    let end = CCursorRange::one(CCursor::new(len));
    if state.cursor.char_range() != Some(end) {
        state.cursor.set_char_range(Some(end));
        state.store(ctx, field);
    }
}

/// A one-line field that Up / Down leave. egui's text fields keep every
/// arrow key, which traps a gamepad's D-pad in them; Left / Right still
/// move the cursor.
pub fn up_down_leave(field: egui::TextEdit<'_>) -> egui::TextEdit<'_> {
    field.event_filter(egui::EventFilter {
        horizontal_arrows: true,
        ..Default::default()
    })
}

/// A PIN field: every arrow leaves it (its cursor stays at the end anyway).
pub fn arrows_leave(field: egui::TextEdit<'_>) -> egui::TextEdit<'_> {
    field.event_filter(egui::EventFilter::default())
}

/// egui moves the focus with the arrows but does not scroll to it: a
/// widget reached with the D-pad scrolls into view. (`gained_focus` is
/// never true after an arrow, so the last widget scrolled to is kept.)
pub fn keep_in_view(response: &egui::Response) {
    if !response.has_focus() {
        return;
    }
    let key = egui::Id::unique("keep-in-view");
    let last = response.ctx.data(|d| d.get_temp::<egui::Id>(key));
    if last != Some(response.id) {
        response.scroll_to_me(None);
        response.ctx.data_mut(|d| d.insert_temp(key, response.id));
    }
}

fn pin_field<'a>(pin: &'a mut String, hint: &'a str) -> egui::TextEdit<'a> {
    arrows_leave(egui::TextEdit::singleline(pin))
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
        dialog_rect_on(size, Tab::Sources)
    }

    fn dialog_rect_on(size: egui::Vec2, tab: Tab) -> egui::Rect {
        let mut draft = SettingsDraft::new("", "", &Config::default());
        draft.cache_size = Some(1024); // the "Cache" section is shown too
        draft.tab = tab;
        run_frames(&mut draft, size, vec![])
    }

    /// Draws the dialog for a few frames, `events` in the first; returns
    /// where it was.
    fn run_frames(
        draft: &mut SettingsDraft,
        size: egui::Vec2,
        mut events: Vec<egui::Event>,
    ) -> egui::Rect {
        let ctx = egui::Context::default();
        let mut rect = egui::Rect::NOTHING;
        // The first frames only measure; the layout settles after that.
        for _ in 0..4 {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                events: std::mem::take(&mut events),
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| {
                rect = show_modal(ui.ctx(), draft).response.rect;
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
            for tab in Tab::ALL {
                let rect = dialog_rect_on(size, tab);
                assert!(rect.is_positive(), "{size:?} {tab:?}: {rect:?}");
                assert!(window.contains_rect(rect), "{size:?} {tab:?}: {rect:?}");
            }
        }
    }

    #[test]
    fn pages_keep_one_height() {
        for size in [egui::vec2(1920.0, 1200.0), egui::vec2(1067.0, 600.0)] {
            let rects: Vec<egui::Rect> = Tab::ALL
                .into_iter()
                .map(|tab| dialog_rect_on(size, tab))
                .collect();
            let same = |a: f32, b: f32| (a - b).abs() < 1.0;
            assert!(
                rects
                    .iter()
                    .all(|r| same(r.height(), rects[0].height())
                        && same(r.width(), rects[0].width())),
                "{size:?}: {rects:?}"
            );
        }
    }

    #[test]
    fn the_pin_cursor_stays_after_the_last_digit() {
        use egui::text::{CCursor, CCursorRange};
        let ctx = egui::Context::default();
        let id = egui::Id::unique("pin");
        // No field drawn yet: nothing to move.
        pin_cursor_to_end(&ctx, id, 3);
        assert!(egui::TextEdit::load_state(&ctx, id).is_none());

        let mut state = egui::text_edit::TextEditState::default();
        state
            .cursor
            .set_char_range(Some(CCursorRange::one(CCursor::new(0))));
        state.store(&ctx, id);
        pin_cursor_to_end(&ctx, id, 3); // the keypad added "123"
        let state = egui::TextEdit::load_state(&ctx, id).unwrap();
        assert_eq!(
            state.cursor.char_range(),
            Some(CCursorRange::one(CCursor::new(3)))
        );
    }

    #[test]
    fn tabs_cycle_and_wrap() {
        assert_eq!(Tab::Sources.step(1), Tab::Playback);
        assert_eq!(Tab::Sources.step(-1), Tab::Parental);
        assert_eq!(Tab::Parental.step(1), Tab::Sources);
    }

    #[test]
    fn page_keys_switch_tabs() {
        let key = |key, modifiers| egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        };
        let size = egui::vec2(1280.0, 800.0);
        let mut draft = SettingsDraft::new("", "", &Config::default());
        let none = egui::Modifiers::NONE;
        run_frames(&mut draft, size, vec![key(egui::Key::PageDown, none)]);
        assert_eq!(draft.tab, Tab::Playback, "RB on a gamepad");
        run_frames(&mut draft, size, vec![key(egui::Key::PageUp, none)]);
        assert_eq!(draft.tab, Tab::Sources);
        let shift_ctrl = egui::Modifiers::CTRL | egui::Modifiers::SHIFT;
        run_frames(&mut draft, size, vec![key(egui::Key::Tab, shift_ctrl)]);
        assert_eq!(draft.tab, Tab::Parental);
        run_frames(
            &mut draft,
            size,
            vec![key(egui::Key::Tab, egui::Modifiers::CTRL)],
        );
        assert_eq!(draft.tab, Tab::Sources);
    }

    /// Runs one frame with these key presses; returns the focused widget.
    fn key_frame(
        ctx: &egui::Context,
        keys: &[egui::Key],
        mut add: impl FnMut(&mut egui::Ui),
    ) -> Option<egui::Id> {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(800.0, 600.0),
            )),
            events: keys
                .iter()
                .flat_map(|&key| crate::gamepad::key_events(key, false))
                .collect(),
            // Time goes on, so scrolling animations finish.
            time: Some(ctx.input(|i| i.time) + 0.1),
            ..Default::default()
        };
        let mut out = ctx.run_ui(input, |ui| add(ui));
        out.textures_delta.clear();
        ctx.memory(|m| m.focused())
    }

    #[test]
    fn up_and_down_leave_text_fields() {
        let ctx = egui::Context::default();
        let ids = ["name", "pin", "other"].map(egui::Id::unique);
        let (mut name, mut pin, mut other) = (String::new(), String::new(), String::new());
        let mut add = |ui: &mut egui::Ui| {
            ui.add(up_down_leave(egui::TextEdit::singleline(&mut name)).id(ids[0]));
            ui.add(pin_field(&mut pin, "").id(ids[1]));
            ui.add(egui::TextEdit::singleline(&mut other).id(ids[2]));
        };
        key_frame(&ctx, &[], &mut add);
        ctx.memory_mut(|m| m.request_focus(ids[0]));
        key_frame(&ctx, &[], &mut add);
        key_frame(&ctx, &[egui::Key::ArrowDown], &mut add);
        assert_eq!(key_frame(&ctx, &[], &mut add), Some(ids[1]), "to the PIN");
        key_frame(&ctx, &[egui::Key::ArrowDown], &mut add);
        assert_eq!(
            key_frame(&ctx, &[], &mut add),
            Some(ids[2]),
            "out of the PIN"
        );
        // A plain egui field keeps the arrows.
        key_frame(&ctx, &[egui::Key::ArrowUp], &mut add);
        assert_eq!(key_frame(&ctx, &[], &mut add), Some(ids[2]));
    }

    #[test]
    fn the_focus_moved_by_arrows_scrolls_into_view() {
        use std::cell::Cell;
        let ctx = egui::Context::default();
        let first = Cell::new(None);
        // The focused item, its rect and the visible part of the list.
        let seen = Cell::new(None);
        let add = |ui: &mut egui::Ui| {
            let mut focused = None;
            let out = egui::ScrollArea::vertical()
                .max_height(100.0)
                .show(ui, |ui| {
                    for i in 0..30 {
                        let item = ui.selectable_label(false, format!("item {i}"));
                        keep_in_view(&item);
                        if i == 0 {
                            first.set(Some(item.id));
                        }
                        if item.has_focus() {
                            focused = Some((i, item.rect));
                        }
                    }
                });
            seen.set(focused.map(|(i, rect)| (i, rect, out.inner_rect)));
        };
        key_frame(&ctx, &[], add);
        ctx.memory_mut(|m| m.request_focus(first.get().unwrap()));
        for _ in 0..15 {
            key_frame(&ctx, &[egui::Key::ArrowDown], add);
            key_frame(&ctx, &[], add);
        }
        for _ in 0..30 {
            key_frame(&ctx, &[], add); // the scroll animation
        }
        let (i, rect, visible) = seen.get().expect("an item is focused");
        assert!(i >= 10, "moved down: {i}");
        assert!(visible.contains_rect(rect), "{rect:?} in {visible:?}");
    }

    #[test]
    fn arrows_reach_the_page_without_a_focused_widget() {
        let ctx = egui::Context::default();
        let mut draft = SettingsDraft::new("", "", &Config::default());
        draft.tab = Tab::Playback;
        let frame = |draft: &mut SettingsDraft, keys: &[egui::Key]| {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1280.0, 800.0),
                )),
                events: keys
                    .iter()
                    .map(|&key| egui::Event::Key {
                        key,
                        physical_key: None,
                        pressed: true,
                        repeat: false,
                        modifiers: egui::Modifiers::NONE,
                    })
                    .collect(),
                ..Default::default()
            };
            let mut out = ctx.run_ui(input, |ui| {
                show_modal(ui.ctx(), draft);
            });
            out.textures_delta.clear();
            ctx.memory(|m| m.focused())
        };
        for _ in 0..3 {
            assert_eq!(frame(&mut draft, &[]), None, "nothing focused on opening");
        }
        let first = frame(&mut draft, &[egui::Key::ArrowDown]).expect("D-pad focuses");
        frame(&mut draft, &[]);
        let second = frame(&mut draft, &[egui::Key::ArrowDown]).expect("still focused");
        assert_ne!(first, second, "the next arrow moves on");

        // After a page switch the old widget is gone; an arrow starts again.
        frame(&mut draft, &[egui::Key::PageDown]);
        frame(&mut draft, &[]);
        frame(&mut draft, &[]);
        assert_eq!(ctx.memory(|m| m.focused()), None);
        assert!(frame(&mut draft, &[egui::Key::ArrowUp]).is_some());
    }

    #[test]
    fn pages_with_errors_are_marked() {
        let mut draft = SettingsDraft::new("", "", &Config::default());
        assert!(Tab::ALL.into_iter().all(|t| !draft.has_error(t)));
        draft.proxy = "http://".into();
        draft.playback.audio_lang = "1".into();
        assert!(draft.has_error(Tab::Network) && draft.has_error(Tab::Playback));
        assert!(!draft.has_error(Tab::Sources) && !draft.is_valid());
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
        assert_eq!(locked_summary(&draft.parental), "Locked: group Adult.");
        draft.parental.locked_channels.insert("a".into());
        draft.parental.locked_groups.insert("Kids".into());
        assert_eq!(
            locked_summary(&draft.parental),
            "Locked: groups Adult, Kids; 1 single channel."
        );
        draft.parental.locked_channels.clear();
        draft.parental.locked_groups.remove("Kids");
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
