//! Persistent user settings in a tiny `key=value` text file.
//!
//! The file may contain URLs with access keys, so it is created readable
//! by the owner only (on Unix) and its content is never logged.

use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::path::{Path, PathBuf};

use crate::parental::Parental;
use crate::player::{AspectMode, Deinterlace, HardwareDecoding, PlaybackSettings};

/// Which side of the window the channel list is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Side {
    #[default]
    Left,
    Right,
}

/// Colour theme of the interface.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Theme {
    /// Follow the operating system (Dark Modern or Light).
    #[default]
    System,
    /// Dark Modern, VS Code's default dark grey.
    Dark,
    /// Dark grey with a cool tint.
    Graphite,
    /// Dark, nearly without colour.
    Mono,
    Light,
}

impl Theme {
    pub const ALL: [Theme; 5] = [
        Theme::System,
        Theme::Dark,
        Theme::Graphite,
        Theme::Mono,
        Theme::Light,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Theme::System => "System",
            Theme::Dark => "Dark Modern",
            Theme::Graphite => "Graphite",
            Theme::Mono => "Mono",
            Theme::Light => "Light",
        }
    }

    fn key(self) -> &'static str {
        match self {
            Theme::System => "system",
            Theme::Dark => "dark",
            Theme::Graphite => "graphite",
            Theme::Mono => "mono",
            Theme::Light => "light",
        }
    }
}

/// When a playlist or guide from the internet is downloaded again; until
/// then the copy saved last time is used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpdatePolicy {
    OnStart,
    Daily,
    /// Only with the reload button (or when there is no saved copy).
    Never,
}

impl UpdatePolicy {
    pub const ALL: [UpdatePolicy; 3] = [
        UpdatePolicy::OnStart,
        UpdatePolicy::Daily,
        UpdatePolicy::Never,
    ];

    pub fn label(self) -> &'static str {
        match self {
            UpdatePolicy::OnStart => "On every start",
            UpdatePolicy::Daily => "Once a day",
            UpdatePolicy::Never => "Never (reload button only)",
        }
    }

    fn key(self) -> &'static str {
        match self {
            UpdatePolicy::OnStart => "start",
            UpdatePolicy::Daily => "daily",
            UpdatePolicy::Never => "never",
        }
    }

    fn parse(value: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|p| p.key() == value)
    }
}

/// Interface scales offered in the settings and stepped through with
/// `Ctrl` + `+` / `-`, in percent.
pub const SCALES: [u32; 6] = [75, 100, 125, 150, 175, 200];

/// Limits a scale (percent) to the supported range.
pub fn clamp_scale(percent: u32) -> u32 {
    percent.clamp(SCALES[0], SCALES[SCALES.len() - 1])
}

/// The next offered scale above (`up`) or below `percent`; stays at the
/// ends of the range.
pub fn step_scale(percent: u32, up: bool) -> u32 {
    let next = if up {
        SCALES.iter().find(|&&s| s > percent)
    } else {
        SCALES.iter().rev().find(|&&s| s < percent)
    };
    next.copied().unwrap_or_else(|| clamp_scale(percent))
}

/// Window layout preferences.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ViewSettings {
    pub list_side: Side,
    pub list_visible: bool,
    pub always_on_top: bool,
    pub theme: Theme,
    /// Size of text and controls in percent of the system's size
    /// (larger for small screens or watching from a distance).
    pub scale_percent: u32,
}

impl Default for ViewSettings {
    fn default() -> Self {
        ViewSettings {
            list_side: Side::Left,
            list_visible: true,
            always_on_top: false,
            theme: Theme::System,
            scale_percent: 100,
        }
    }
}

fn aspect_key(mode: AspectMode) -> &'static str {
    match mode {
        AspectMode::Auto => "auto",
        AspectMode::Ratio16x9 => "16:9",
        AspectMode::Ratio4x3 => "4:3",
        AspectMode::Fill => "fill",
        AspectMode::Stretch => "stretch",
    }
}

fn yes_no(v: bool) -> &'static str {
    if v { "yes" } else { "no" }
}

fn parse_bool(v: &str) -> Option<bool> {
    match v {
        "yes" | "true" | "1" => Some(true),
        "no" | "false" | "0" => Some(false),
        _ => None,
    }
}

/// Largest guide time shift for a channel, minutes.
pub const MAX_SHIFT_MIN: i64 = 24 * 60;

/// One provider (a playlist with its guide) and what belongs to it.
/// The active provider's data lives in `Config`'s own fields, where the
/// rest of the app reads it; the others are kept here until switched to.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Profile {
    /// As the user named it (empty: named after the playlist).
    pub name: String,
    pub playlist: Option<String>,
    pub epg: Option<String>,
    pub favorites: BTreeSet<String>,
    pub last_channel: Option<String>,
    pub channel_aspect: BTreeMap<String, AspectMode>,
    pub channel_deinterlace: BTreeMap<String, Deinterlace>,
    pub channel_shift: BTreeMap<String, i64>,
    pub locked_groups: BTreeSet<String>,
    pub locked_channels: BTreeSet<String>,
}

impl Profile {
    /// The name shown for it: its own, else the playlist's file or host name.
    pub fn label(&self) -> String {
        if !self.name.trim().is_empty() {
            return self.name.trim().to_string();
        }
        self.playlist
            .as_deref()
            .map(source_label)
            .unwrap_or_else(|| "No playlist".to_string())
    }
}

/// A short name for a playlist source: the host of a URL (never its path,
/// which may hold an access key), else the file name.
pub fn source_label(source: &str) -> String {
    let source = source.trim();
    if let Some((_, rest)) = source.split_once("://") {
        let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
        // Drop "user:password@".
        let host = authority.rsplit('@').next().unwrap_or_default();
        return if host.is_empty() {
            "Playlist".into()
        } else {
            host.to_string()
        };
    }
    Path::new(source)
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| source.to_string())
}

#[derive(Debug, Clone, PartialEq)]
pub struct Config {
    /// Playlist path or URL used last time.
    pub playlist: Option<String>,
    /// EPG path or URL used last time.
    pub epg: Option<String>,
    /// Volume in percent, 0–100.
    pub volume: f64,
    /// Keys (`Channel::key`) of favorite channels. A `BTreeSet` keeps the
    /// file sorted and free of duplicates.
    pub favorites: BTreeSet<String>,
    /// Key of the channel played last.
    pub last_channel: Option<String>,
    /// Start playing `last_channel` when the app starts.
    pub resume_last: bool,
    /// Offer the provider's archive (past programmes) in the guide.
    pub archive: bool,
    pub playback: PlaybackSettings,
    pub view: ViewSettings,
    pub playlist_update: UpdatePolicy,
    pub epg_update: UpdatePolicy,
    /// Picture size chosen for a channel (by `Channel::key`); channels not
    /// listed use `AspectMode::Auto`.
    pub channel_aspect: BTreeMap<String, AspectMode>,
    /// Deinterlacing chosen for a channel (by `Channel::key`); channels not
    /// listed use `playback.deinterlace`.
    pub channel_deinterlace: BTreeMap<String, Deinterlace>,
    /// Guide time shift chosen for a channel (by `Channel::key`), minutes.
    pub channel_shift: BTreeMap<String, i64>,
    pub parental: Parental,
    /// Proxy server as typed in the settings (see `proxy::ProxyUrl`);
    /// may contain a password.
    pub proxy: Option<String>,
    /// All providers, in the order shown. The entry at `active` only keeps
    /// its name: its data is in the fields above (`playlist`, `favorites`,
    /// `channel_*`, the parental locks …).
    pub providers: Vec<Profile>,
    pub active: usize,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            playlist: None,
            epg: None,
            volume: 80.0,
            favorites: BTreeSet::new(),
            last_channel: None,
            resume_last: false,
            archive: true,
            playback: PlaybackSettings::default(),
            view: ViewSettings::default(),
            // Playlists are small and their links may change; guides are
            // big and published once a day.
            playlist_update: UpdatePolicy::OnStart,
            epg_update: UpdatePolicy::Daily,
            channel_aspect: BTreeMap::new(),
            channel_deinterlace: BTreeMap::new(),
            channel_shift: BTreeMap::new(),
            parental: Parental::default(),
            proxy: None,
            providers: vec![Profile::default()],
            active: 0,
        }
    }
}

impl Config {
    /// The active provider's data, taken from the fields.
    fn active_profile(&self) -> Profile {
        Profile {
            name: self
                .providers
                .get(self.active)
                .map(|p| p.name.clone())
                .unwrap_or_default(),
            playlist: self.playlist.clone(),
            epg: self.epg.clone(),
            favorites: self.favorites.clone(),
            last_channel: self.last_channel.clone(),
            channel_aspect: self.channel_aspect.clone(),
            channel_deinterlace: self.channel_deinterlace.clone(),
            channel_shift: self.channel_shift.clone(),
            locked_groups: self.parental.locked_groups.clone(),
            locked_channels: self.parental.locked_channels.clone(),
        }
    }

    /// Moves a provider's data into the fields; its entry keeps the name.
    fn load_profile(&mut self, profile: Profile) {
        self.playlist = profile.playlist;
        self.epg = profile.epg;
        self.favorites = profile.favorites;
        self.last_channel = profile.last_channel;
        self.channel_aspect = profile.channel_aspect;
        self.channel_deinterlace = profile.channel_deinterlace;
        self.channel_shift = profile.channel_shift;
        self.parental.locked_groups = profile.locked_groups;
        self.parental.locked_channels = profile.locked_channels;
    }

    /// Every provider with its data, the active one included.
    pub fn profiles(&self) -> Vec<Profile> {
        (0..self.providers.len())
            .map(|i| {
                if i == self.active {
                    self.active_profile()
                } else {
                    self.providers[i].clone()
                }
            })
            .collect()
    }

    /// Replaces all providers and makes `active` the one in use. An empty
    /// list leaves one provider without a playlist.
    pub fn set_profiles(&mut self, mut profiles: Vec<Profile>, active: usize) {
        if profiles.is_empty() {
            profiles.push(Profile::default());
        }
        let active = active.min(profiles.len() - 1);
        let data = std::mem::take(&mut profiles[active]);
        profiles[active].name = data.name.clone();
        self.providers = profiles;
        self.active = active;
        self.load_profile(data);
    }

    /// Switches to another provider; false if there is no such one or it
    /// is the active one already.
    pub fn switch_provider(&mut self, idx: usize) -> bool {
        if idx == self.active || idx >= self.providers.len() {
            return false;
        }
        let profiles = self.profiles();
        self.set_profiles(profiles, idx);
        true
    }

    /// Names to show for the providers, in order.
    pub fn provider_labels(&self) -> Vec<String> {
        self.profiles().iter().map(Profile::label).collect()
    }

    /// The playlists and guides of all providers, so that their saved
    /// copies are kept.
    pub fn all_sources(&self) -> Vec<String> {
        self.profiles()
            .into_iter()
            .flat_map(|p| [p.playlist, p.epg])
            .flatten()
            .collect()
    }

    /// The picture size for the channel with this key.
    pub fn aspect_for(&self, channel_key: &str) -> AspectMode {
        self.channel_aspect
            .get(channel_key)
            .copied()
            .unwrap_or(AspectMode::Auto)
    }

    /// Remembers the picture size for a channel (`Auto` forgets it).
    pub fn set_aspect_for(&mut self, channel_key: &str, mode: AspectMode) {
        if mode == AspectMode::Auto {
            self.channel_aspect.remove(channel_key);
        } else {
            self.channel_aspect.insert(channel_key.to_string(), mode);
        }
    }

    /// Deinterlacing for the channel with this key.
    pub fn deinterlace_for(&self, channel_key: &str) -> Deinterlace {
        self.channel_deinterlace
            .get(channel_key)
            .copied()
            .unwrap_or(self.playback.deinterlace)
    }

    /// Remembers deinterlacing for a channel (the default forgets it).
    pub fn set_deinterlace_for(&mut self, channel_key: &str, mode: Deinterlace) {
        if mode == self.playback.deinterlace {
            self.channel_deinterlace.remove(channel_key);
        } else {
            self.channel_deinterlace
                .insert(channel_key.to_string(), mode);
        }
    }

    /// Lenient: unknown keys, comments and malformed lines are ignored.
    pub fn parse(text: &str) -> Self {
        let mut cfg = Config::default();
        // Provider keys go to the provider of the last `provider=` line; a
        // file without one (older versions) has a single provider.
        let mut profiles = vec![Profile::default()];
        let mut named = false;
        let mut active = 0;
        // Notepad and PowerShell may save UTF-8 with a byte-order mark.
        let text = text.strip_prefix('\u{feff}').unwrap_or(text);
        for line in text.lines() {
            let line = line.trim();
            if line.starts_with('#') {
                continue;
            }
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            let value = value.trim();
            match key.trim() {
                "provider" => {
                    let fresh = Profile {
                        name: value.to_string(),
                        ..Profile::default()
                    };
                    if !named && profiles == [Profile::default()] {
                        profiles[0] = fresh;
                    } else {
                        profiles.push(fresh);
                    }
                    named = true;
                }
                "active_provider" => {
                    if let Ok(i) = value.parse() {
                        active = i;
                    }
                }
                "playlist" if !value.is_empty() => {
                    last(&mut profiles).playlist = Some(value.to_string());
                }
                "epg" if !value.is_empty() => last(&mut profiles).epg = Some(value.to_string()),
                "proxy" if !value.is_empty() => cfg.proxy = Some(value.to_string()),
                "favorite" if !value.is_empty() => {
                    last(&mut profiles).favorites.insert(value.to_string());
                }
                "last_channel" if !value.is_empty() => {
                    last(&mut profiles).last_channel = Some(value.to_string());
                }
                "resume_last" => cfg.resume_last = matches!(value, "yes" | "true" | "1"),
                "archive" => {
                    if let Some(v) = parse_bool(value) {
                        cfg.archive = v;
                    }
                }
                "hwdec" => {
                    // Unknown values keep the default.
                    match value {
                        "auto" => cfg.playback.hwdec = HardwareDecoding::Auto,
                        "off" => cfg.playback.hwdec = HardwareDecoding::Off,
                        _ => {}
                    }
                }
                "buffer_secs" => {
                    if let Ok(secs) = value.parse::<u32>() {
                        cfg.playback.buffer_secs = secs.clamp(
                            PlaybackSettings::MIN_BUFFER_SECS,
                            PlaybackSettings::MAX_BUFFER_SECS,
                        );
                    }
                }
                // Kept as typed; an invalid list is ignored when applied.
                "audio_lang" => cfg.playback.audio_lang = value.to_string(),
                "sub_lang" => cfg.playback.sub_lang = value.to_string(),
                "deinterlace" => {
                    if let Some(mode) = Deinterlace::from_key(value) {
                        cfg.playback.deinterlace = mode;
                    }
                }
                "list_side" => match value {
                    "left" => cfg.view.list_side = Side::Left,
                    "right" => cfg.view.list_side = Side::Right,
                    _ => {}
                },
                "list_visible" => {
                    if let Some(v) = parse_bool(value) {
                        cfg.view.list_visible = v;
                    }
                }
                "always_on_top" => {
                    if let Some(v) = parse_bool(value) {
                        cfg.view.always_on_top = v;
                    }
                }
                // "<mode> <channel key>": the key may contain anything.
                "channel_aspect" => {
                    if let Some((mode, key)) = value.split_once(' ')
                        && let Some(&mode) =
                            AspectMode::ALL.iter().find(|&&m| aspect_key(m) == mode)
                        && mode != AspectMode::Auto
                        && !key.trim().is_empty()
                    {
                        last(&mut profiles)
                            .channel_aspect
                            .insert(key.trim().to_string(), mode);
                    }
                }
                // Inserted directly: `deinterlace` may come later in the file.
                "channel_deinterlace" => {
                    if let Some((mode, key)) = value.split_once(' ')
                        && let Some(mode) = Deinterlace::from_key(mode)
                        && !key.trim().is_empty()
                    {
                        last(&mut profiles)
                            .channel_deinterlace
                            .insert(key.trim().to_string(), mode);
                    }
                }
                // "<minutes> <channel key>", like `channel_aspect`.
                "channel_shift" => {
                    if let Some((minutes, key)) = value.split_once(' ')
                        && let Ok(minutes) = minutes.parse::<i64>()
                        && !key.trim().is_empty()
                    {
                        last(&mut profiles).channel_shift.insert(
                            key.trim().to_string(),
                            minutes.clamp(-MAX_SHIFT_MIN, MAX_SHIFT_MIN),
                        );
                    }
                }
                "pin_hash" if !value.is_empty() => cfg.parental.pin_hash = Some(value.to_string()),
                "locked_group" if !value.is_empty() => {
                    last(&mut profiles).locked_groups.insert(value.to_string());
                }
                "locked_channel" if !value.is_empty() => {
                    last(&mut profiles)
                        .locked_channels
                        .insert(value.to_string());
                }
                "theme" => {
                    if let Some(&t) = Theme::ALL.iter().find(|t| t.key() == value) {
                        cfg.view.theme = t;
                    }
                }
                "scale" => {
                    if let Ok(percent) = value.parse::<u32>() {
                        cfg.view.scale_percent = clamp_scale(percent);
                    }
                }
                "playlist_update" => {
                    if let Some(p) = UpdatePolicy::parse(value) {
                        cfg.playlist_update = p;
                    }
                }
                "epg_update" => {
                    if let Some(p) = UpdatePolicy::parse(value) {
                        cfg.epg_update = p;
                    }
                }
                "volume" => {
                    if let Ok(v) = value.parse::<f64>()
                        && v.is_finite()
                    {
                        cfg.volume = v.clamp(0.0, 100.0);
                    }
                }
                _ => {}
            }
        }
        cfg.set_profiles(profiles, active);
        cfg
    }

    pub fn serialize(&self) -> String {
        let mut out = String::from("# OpenZap settings\n");
        // Values are single-line by construction; strip newlines defensively.
        let one_line = |s: &str| s.replace(['\r', '\n'], "");
        if let Some(p) = &self.proxy {
            out.push_str(&format!("proxy={}\n", one_line(p)));
        }
        out.push_str(&format!("volume={}\n", self.volume));
        out.push_str(&format!("resume_last={}\n", yes_no(self.resume_last)));
        out.push_str(&format!("archive={}\n", yes_no(self.archive)));
        out.push_str(&format!("playlist_update={}\n", self.playlist_update.key()));
        out.push_str(&format!("epg_update={}\n", self.epg_update.key()));
        let hwdec = match self.playback.hwdec {
            HardwareDecoding::Off => "off",
            HardwareDecoding::Auto => "auto",
        };
        out.push_str(&format!("hwdec={hwdec}\n"));
        out.push_str(&format!("buffer_secs={}\n", self.playback.buffer_secs));
        if !self.playback.audio_lang.is_empty() {
            let lang = one_line(&self.playback.audio_lang);
            out.push_str(&format!("audio_lang={lang}\n"));
        }
        if !self.playback.sub_lang.is_empty() {
            let lang = one_line(&self.playback.sub_lang);
            out.push_str(&format!("sub_lang={lang}\n"));
        }
        out.push_str(&format!(
            "deinterlace={}\n",
            self.playback.deinterlace.key()
        ));
        let side = match self.view.list_side {
            Side::Left => "left",
            Side::Right => "right",
        };
        out.push_str(&format!("list_side={side}\n"));
        out.push_str(&format!(
            "list_visible={}\n",
            yes_no(self.view.list_visible)
        ));
        out.push_str(&format!(
            "always_on_top={}\n",
            yes_no(self.view.always_on_top)
        ));
        out.push_str(&format!("theme={}\n", self.view.theme.key()));
        out.push_str(&format!("scale={}\n", self.view.scale_percent));
        if let Some(hash) = &self.parental.pin_hash {
            out.push_str(&format!("pin_hash={}\n", one_line(hash)));
        }
        let profiles = self.profiles();
        // A single unnamed provider is written as older versions did.
        let blocks = profiles.len() > 1 || !profiles[0].name.is_empty();
        if blocks {
            out.push_str(&format!("active_provider={}\n", self.active));
        }
        for profile in &profiles {
            if blocks {
                out.push_str(&format!("\nprovider={}\n", one_line(&profile.name)));
            }
            write_profile(&mut out, profile);
        }
        out
    }

    /// Reads settings; a missing or unreadable file gives the defaults.
    pub fn load_from(path: &Path) -> Self {
        std::fs::read_to_string(path)
            .map(|t| Config::parse(&t))
            .unwrap_or_default()
    }

    pub fn save_to(&self, path: &Path) -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        crate::cache::create_private(path)?.write_all(self.serialize().as_bytes())
    }
}

/// The provider whose lines are being read.
fn last(profiles: &mut [Profile]) -> &mut Profile {
    profiles.last_mut().expect("there is always a provider")
}

/// A provider's lines (without its `provider=` line).
fn write_profile(out: &mut String, profile: &Profile) {
    let one_line = |s: &str| s.replace(['\r', '\n'], "");
    if let Some(p) = &profile.playlist {
        out.push_str(&format!("playlist={}\n", one_line(p)));
    }
    if let Some(e) = &profile.epg {
        out.push_str(&format!("epg={}\n", one_line(e)));
    }
    if let Some(c) = &profile.last_channel {
        out.push_str(&format!("last_channel={}\n", one_line(c)));
    }
    for key in &profile.favorites {
        out.push_str(&format!("favorite={}\n", one_line(key)));
    }
    for (key, minutes) in &profile.channel_shift {
        out.push_str(&format!("channel_shift={minutes} {}\n", one_line(key)));
    }
    for group in &profile.locked_groups {
        out.push_str(&format!("locked_group={}\n", one_line(group)));
    }
    for key in &profile.locked_channels {
        out.push_str(&format!("locked_channel={}\n", one_line(key)));
    }
    for (key, mode) in &profile.channel_deinterlace {
        out.push_str(&format!(
            "channel_deinterlace={} {}\n",
            mode.key(),
            one_line(key)
        ));
    }
    for (key, mode) in &profile.channel_aspect {
        out.push_str(&format!(
            "channel_aspect={} {}\n",
            aspect_key(*mode),
            one_line(key)
        ));
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Platform {
    Windows,
    MacOs,
    Unix,
}

impl Platform {
    pub fn current() -> Self {
        if cfg!(windows) {
            Platform::Windows
        } else if cfg!(target_os = "macos") {
            Platform::MacOs
        } else {
            Platform::Unix
        }
    }
}

/// Location of the settings file, given an environment lookup function.
///
/// Taking the lookup as a parameter keeps this testable without touching
/// the real environment.
pub fn config_path(platform: Platform, env: impl Fn(&str) -> Option<String>) -> Option<PathBuf> {
    let non_empty = |name: &str| env(name).filter(|v| !v.is_empty());
    let base = match platform {
        Platform::Windows => PathBuf::from(non_empty("APPDATA")?).join("OpenZap"),
        Platform::MacOs => PathBuf::from(non_empty("HOME")?)
            .join("Library")
            .join("Application Support")
            .join("OpenZap"),
        Platform::Unix => match non_empty("XDG_CONFIG_HOME") {
            Some(dir) => PathBuf::from(dir).join("openzap"),
            None => PathBuf::from(non_empty("HOME")?)
                .join(".config")
                .join("openzap"),
        },
    };
    Some(base.join("config.txt"))
}

/// Where the window size and position are kept: `window.ron` next to the
/// settings file. eframe treats this as a file path and creates its folder.
pub fn window_state_path(config: &Path) -> PathBuf {
    config.with_file_name("window.ron")
}

/// Settings file location for the current platform and environment.
pub fn default_path() -> Option<PathBuf> {
    config_path(Platform::current(), |name| std::env::var(name).ok())
}

/// Inside a Flatpak, settings live in the app's own folder; this is where
/// the plain (tar.gz) build keeps them, to start from on the first run.
/// `None` outside a Flatpak.
pub fn host_config_path(env: impl Fn(&str) -> Option<String>) -> Option<PathBuf> {
    let non_empty = |name: &str| env(name).filter(|v| !v.trim().is_empty());
    non_empty("FLATPAK_ID")?;
    Some(
        PathBuf::from(non_empty("HOME")?)
            .join(".config")
            .join("openzap")
            .join("config.txt"),
    )
}

/// Reads the settings from `path`; if there are none yet, from `fallback`
/// (see [`host_config_path`]). Saving always goes to `path`.
pub fn load_or_import(path: &Path, fallback: Option<&Path>) -> Config {
    match fallback {
        Some(old) if !path.exists() && old.exists() => Config::load_from(old),
        _ => Config::load_from(path),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn env_of(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
        let map: HashMap<String, String> = pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        move |name| map.get(name).cloned()
    }

    #[test]
    fn roundtrip() {
        let cfg = Config {
            playlist: Some("https://example.com/list.m3u?token=fakekey".into()),
            epg: Some("/home/me/epg.xml.gz".into()),
            volume: 42.5,
            favorites: ["news.example".to_string(), "Sport = One".to_string()].into(),
            last_channel: Some("news.example".into()),
            resume_last: true,
            archive: false,
            playback: PlaybackSettings {
                hwdec: HardwareDecoding::Auto,
                buffer_secs: 25,
                audio_lang: "ru, en".into(),
                sub_lang: "uk".into(),
                deinterlace: Deinterlace::Off,
            },
            view: ViewSettings {
                list_side: Side::Right,
                list_visible: false,
                always_on_top: true,
                theme: Theme::Dark,
                scale_percent: 150,
            },
            playlist_update: UpdatePolicy::Never,
            epg_update: UpdatePolicy::OnStart,
            channel_aspect: [
                ("news.example".to_string(), AspectMode::Fill),
                ("Sport = One HD".to_string(), AspectMode::Ratio4x3),
            ]
            .into(),
            channel_deinterlace: [("Sport = One HD".to_string(), Deinterlace::On)].into(),
            parental: Parental {
                pin_hash: Some(crate::parental::hash_pin("1234")),
                locked_groups: ["Adult = 18+".to_string()].into(),
                locked_channels: ["film.example".to_string()].into(),
            },
            channel_shift: [("Sport = One HD".to_string(), -65)].into(),
            proxy: Some("socks5://user:fakepass@proxy.example.com:1080".into()),
            providers: vec![Profile::default()],
            active: 0,
        };
        assert_eq!(Config::parse(&cfg.serialize()), cfg);
    }

    /// Two providers, the second active, with data of their own.
    fn two_providers() -> Config {
        let mut cfg = Config::parse(
            "playlist=http://a.example.com/list.m3u?key=fakekey\n\
             favorite=news.example\nlast_channel=news.example\nvolume=30\n",
        );
        let mut profiles = cfg.profiles();
        profiles[0].name = "Provider A".into();
        profiles.push(Profile {
            name: "Home".into(),
            playlist: Some("/media/home.m3u".into()),
            favorites: ["film.example".to_string()].into(),
            channel_shift: [("film.example".to_string(), 60)].into(),
            locked_groups: ["Adult".to_string()].into(),
            ..Profile::default()
        });
        cfg.set_profiles(profiles, 1);
        cfg
    }

    #[test]
    fn an_old_file_is_one_provider() {
        let cfg = Config::parse("playlist=/data/list.m3u\nfavorite=a\n");
        assert_eq!(cfg.providers.len(), 1);
        assert_eq!(cfg.provider_labels(), ["list.m3u"]);
        // And it is written as before.
        assert!(!cfg.serialize().contains("provider"));
    }

    #[test]
    fn providers_keep_their_own_channels_data() {
        let mut cfg = two_providers();
        assert_eq!(cfg.playlist.as_deref(), Some("/media/home.m3u"));
        assert!(cfg.favorites.contains("film.example"));
        assert!(cfg.parental.locked_groups.contains("Adult"));
        assert_eq!(cfg.provider_labels(), ["Provider A", "Home"]);

        let text = cfg.serialize();
        let back = Config::parse(&text);
        assert_eq!(back, cfg, "{text}");
        assert_eq!(back.volume, 30.0, "global settings stay global");

        cfg.favorites.insert("sport.example".into());
        assert!(cfg.switch_provider(0));
        assert!(!cfg.switch_provider(0), "already active");
        assert!(!cfg.switch_provider(7));
        assert_eq!(
            cfg.playlist.as_deref(),
            Some("http://a.example.com/list.m3u?key=fakekey")
        );
        assert_eq!(cfg.last_channel.as_deref(), Some("news.example"));
        assert_eq!(cfg.favorites, ["news.example".to_string()].into());
        assert!(cfg.parental.locked_groups.is_empty());
        assert!(cfg.channel_shift.is_empty());

        cfg.switch_provider(1);
        assert_eq!(cfg.favorites.len(), 2, "changes made while active are kept");
        assert_eq!(cfg.channel_shift.get("film.example"), Some(&60));
        assert_eq!(cfg.all_sources().len(), 2);
    }

    #[test]
    fn provider_lines_are_read_leniently() {
        // An out-of-range active provider falls back to the last one; a
        // name may be empty.
        let cfg = Config::parse(
            "active_provider=9\nprovider=One\nplaylist=/a.m3u\nprovider=\nplaylist=/b.m3u\n",
        );
        assert_eq!(cfg.active, 1);
        assert_eq!(cfg.playlist.as_deref(), Some("/b.m3u"));
        assert_eq!(cfg.provider_labels(), ["One", "b.m3u"]);
        let mut empty = Config::default();
        empty.set_profiles(vec![], 3);
        assert_eq!((empty.providers.len(), empty.active), (1, 0));
    }

    #[test]
    fn source_labels_never_show_a_key() {
        assert_eq!(
            source_label("http://user:fakepass@tv.example.com:8080/get.php?key=fakekey"),
            "tv.example.com:8080"
        );
        assert_eq!(source_label("/home/me/TV/list.m3u"), "list.m3u");
        assert!(source_label("C:\\TV\\list.m3u").ends_with("list.m3u"));
        assert_eq!(Profile::default().label(), "No playlist");
    }

    #[test]
    fn archive_is_on_unless_turned_off() {
        assert!(Config::default().archive);
        assert!(Config::parse("archive=maybe").archive);
        assert!(!Config::parse("archive=no").archive);
    }

    #[test]
    fn update_policies_parse_leniently() {
        for p in UpdatePolicy::ALL {
            let cfg = Config::parse(&format!("playlist_update={0}\nepg_update={0}\n", p.key()));
            assert_eq!((cfg.playlist_update, cfg.epg_update), (p, p));
        }
        let cfg = Config::parse("playlist_update=hourly\nepg_update=\n");
        assert_eq!(cfg.playlist_update, UpdatePolicy::OnStart);
        assert_eq!(cfg.epg_update, UpdatePolicy::Daily);
    }

    #[test]
    fn resume_last_accepts_common_spellings() {
        for yes in ["yes", "true", "1"] {
            assert!(Config::parse(&format!("resume_last={yes}")).resume_last);
        }
        for no in ["no", "false", "0", "maybe"] {
            assert!(!Config::parse(&format!("resume_last={no}")).resume_last);
        }
    }

    #[test]
    fn playback_settings_parse_leniently() {
        let cfg = Config::parse("hwdec=off\nbuffer_secs=0\n");
        assert_eq!(cfg.playback.hwdec, HardwareDecoding::Off);
        assert_eq!(cfg.playback.buffer_secs, PlaybackSettings::MIN_BUFFER_SECS);
        let cfg = Config::parse("hwdec=bogus\nbuffer_secs=lots\n");
        assert_eq!(cfg.playback, PlaybackSettings::default());
        assert_eq!(PlaybackSettings::default().hwdec, HardwareDecoding::Auto);
    }

    #[test]
    fn view_settings_parse_leniently() {
        assert_eq!(Config::parse("").view, ViewSettings::default());
        for theme in Theme::ALL {
            let text = format!("theme={}\n", theme.key());
            assert_eq!(Config::parse(&text).view.theme, theme);
        }
        let cfg = Config::parse("list_side=top\nlist_visible=maybe\naspect=21:9\ntheme=pink\n");
        assert_eq!(cfg.view, ViewSettings::default());
    }

    #[test]
    fn interface_scale_is_clamped_and_stepped() {
        assert_eq!(Config::parse("").view.scale_percent, 100);
        assert_eq!(Config::parse("scale=150").view.scale_percent, 150);
        // Values typed by hand may lie between the offered steps.
        assert_eq!(Config::parse("scale=110").view.scale_percent, 110);
        assert_eq!(Config::parse("scale=10").view.scale_percent, 75);
        assert_eq!(Config::parse("scale=900").view.scale_percent, 200);
        assert_eq!(Config::parse("scale=big").view.scale_percent, 100);

        assert_eq!(step_scale(100, true), 125);
        assert_eq!(step_scale(100, false), 75);
        assert_eq!(step_scale(110, true), 125);
        assert_eq!(step_scale(110, false), 100);
        assert_eq!(step_scale(200, true), 200);
        assert_eq!(step_scale(75, false), 75);
    }

    #[test]
    fn deinterlacing_has_a_default_and_per_channel_choices() {
        assert_eq!(Config::parse("").playback.deinterlace, Deinterlace::Auto);
        assert_eq!(
            Config::parse("deinterlace=bogus").playback.deinterlace,
            Deinterlace::Auto
        );
        let mut cfg = Config::default();
        for mode in Deinterlace::ALL {
            cfg.set_deinterlace_for("a", mode);
            assert_eq!(Config::parse(&cfg.serialize()).deinterlace_for("a"), mode);
        }
        cfg.set_deinterlace_for("a", Deinterlace::Auto);
        assert!(
            cfg.channel_deinterlace.is_empty(),
            "the default is not stored"
        );
        // Channels without a choice follow the default.
        cfg.set_deinterlace_for("a", Deinterlace::Off);
        cfg.playback.deinterlace = Deinterlace::On;
        assert_eq!(cfg.deinterlace_for("b"), Deinterlace::On);
        assert_eq!(cfg.deinterlace_for("a"), Deinterlace::Off);
        // A channel line before the default keeps its choice.
        let cfg =
            Config::parse("channel_deinterlace=auto x\ndeinterlace=off\nchannel_deinterlace=on\n");
        assert_eq!(cfg.deinterlace_for("x"), Deinterlace::Auto);
        assert_eq!(cfg.deinterlace_for("y"), Deinterlace::Off);
        assert_eq!(cfg.channel_deinterlace.len(), 1);
    }

    #[test]
    fn picture_size_is_kept_per_channel() {
        let mut cfg = Config::default();
        for mode in AspectMode::ALL {
            cfg.set_aspect_for("a", mode);
            assert_eq!(Config::parse(&cfg.serialize()).aspect_for("a"), mode);
        }
        cfg.set_aspect_for("a", AspectMode::Auto);
        assert!(cfg.channel_aspect.is_empty(), "Auto is not stored");
        assert_eq!(cfg.aspect_for("unknown"), AspectMode::Auto);
        // Broken lines and the old global setting are ignored.
        let cfg = Config::parse("channel_aspect=fill\nchannel_aspect=huge x\naspect=fill\n");
        assert!(cfg.channel_aspect.is_empty());
    }

    #[test]
    fn duplicate_favorites_collapse() {
        let cfg = Config::parse("favorite=a\nfavorite=b\nfavorite=a\nfavorite=\n");
        assert_eq!(cfg.favorites.len(), 2);
    }

    #[test]
    fn byte_order_mark_is_ignored() {
        let cfg = Config::parse("\u{feff}playlist=/data/list.m3u\r\nvolume=10\r\n");
        assert_eq!(cfg.playlist.as_deref(), Some("/data/list.m3u"));
        assert_eq!(cfg.volume, 10.0);
    }

    #[test]
    fn defaults_when_empty() {
        assert_eq!(Config::parse(""), Config::default());
    }

    #[test]
    fn value_may_contain_equals_signs() {
        let cfg = Config::parse("playlist=http://example.com/a?x=1&y=2\n");
        assert_eq!(
            cfg.playlist.as_deref(),
            Some("http://example.com/a?x=1&y=2")
        );
    }

    #[test]
    fn ignores_junk_and_clamps_volume() {
        let cfg = Config::parse("# c\nnonsense\nunknown=1\nvolume=250\nplaylist=\n");
        assert_eq!(cfg.volume, 100.0);
        assert_eq!(cfg.playlist, None);
        assert_eq!(Config::parse("volume=NaN").volume, 80.0);
        assert_eq!(Config::parse("volume=abc").volume, 80.0);
    }

    #[test]
    fn newlines_cannot_inject_keys() {
        let cfg = Config {
            playlist: Some("a\nepg=evil".into()),
            ..Config::default()
        };
        assert_eq!(Config::parse(&cfg.serialize()).epg, None);
    }

    #[test]
    fn paths_per_platform() {
        let unix = env_of(&[("HOME", "/home/me")]);
        assert_eq!(
            config_path(Platform::Unix, unix),
            Some(PathBuf::from("/home/me/.config/openzap/config.txt"))
        );
        let xdg = env_of(&[("HOME", "/home/me"), ("XDG_CONFIG_HOME", "/cfg")]);
        assert_eq!(
            config_path(Platform::Unix, xdg),
            Some(PathBuf::from("/cfg/openzap/config.txt"))
        );
        let mac = env_of(&[("HOME", "/Users/me")]);
        assert_eq!(
            config_path(Platform::MacOs, mac),
            Some(PathBuf::from(
                "/Users/me/Library/Application Support/OpenZap/config.txt"
            ))
        );
        let win = env_of(&[("APPDATA", "C:\\Users\\me\\AppData\\Roaming")]);
        assert_eq!(
            config_path(Platform::Windows, win),
            Some(PathBuf::from("C:\\Users\\me\\AppData\\Roaming").join("OpenZap/config.txt"))
        );
    }

    #[test]
    fn window_state_lives_next_to_the_settings() {
        assert_eq!(
            window_state_path(Path::new("/home/me/.config/openzap/config.txt")),
            PathBuf::from("/home/me/.config/openzap/window.ron")
        );
    }

    #[test]
    fn flatpak_starts_from_the_plain_builds_settings() {
        let env = env_of(&[("HOME", "/home/me"), ("FLATPAK_ID", "io.example.App")]);
        assert_eq!(
            host_config_path(env),
            Some(PathBuf::from("/home/me/.config/openzap/config.txt"))
        );
        assert_eq!(host_config_path(env_of(&[("HOME", "/home/me")])), None);

        let dir = std::env::temp_dir().join(format!("openzap-import-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (own, old) = (dir.join("own.txt"), dir.join("old.txt"));
        std::fs::write(&old, "volume=11\n").unwrap();
        assert_eq!(load_or_import(&own, Some(&old)).volume, 11.0, "first run");
        std::fs::write(&own, "volume=22\n").unwrap();
        assert_eq!(
            load_or_import(&own, Some(&old)).volume,
            22.0,
            "own settings win"
        );
        assert_eq!(load_or_import(&own, None).volume, 22.0);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn no_path_without_home() {
        assert_eq!(config_path(Platform::Unix, env_of(&[])), None);
        assert_eq!(
            config_path(Platform::Windows, env_of(&[("APPDATA", "")])),
            None
        );
    }

    #[test]
    fn save_and_load_file() {
        let dir = std::env::temp_dir().join(format!("openzap-cfg-{}", std::process::id()));
        let path = dir.join("nested").join("config.txt");
        let cfg = Config {
            playlist: Some("http://example.com/x".into()),
            epg: None,
            volume: 10.0,
            ..Config::default()
        };
        cfg.save_to(&path).unwrap();
        assert_eq!(Config::load_from(&path), cfg);
        assert_eq!(
            Config::load_from(&dir.join("missing.txt")),
            Config::default()
        );

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&path).unwrap().permissions().mode();
            assert_eq!(mode & 0o077, 0, "config must not be group/world readable");
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
