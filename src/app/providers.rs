//! Several providers (playlists with their guides): switching between them.

use eframe::egui;
use openzap::config::UpdatePolicy;
use openzap::epg::Epg;
use openzap::loader::Fetch;
use openzap::m3u::Playlist;

use super::App;
use crate::settings::SettingsDraft;

/// How a playlist is loaded when switching to its provider: "on every
/// start" means the start of OpenZap, so a copy from today is fine then.
fn switch_policy(policy: UpdatePolicy) -> UpdatePolicy {
    match policy {
        UpdatePolicy::OnStart => UpdatePolicy::Daily,
        other => other,
    }
}

impl App {
    /// Switches to another provider: its playlist and guide (the saved
    /// copies, if recent), favorites, last channel and channel settings.
    pub(super) fn switch_provider(&mut self, ctx: &egui::Context, idx: usize) {
        if !self.config.switch_provider(idx) {
            return;
        }
        self.dlog(&format!("provider: #{idx}"));
        self.show_active_provider();
        self.pending_save = true;
        if self.playlist_input.is_empty() {
            return;
        }
        let playlist = Fetch::Policy(switch_policy(self.config.playlist_update));
        let epg = Fetch::Policy(self.config.epg_update);
        self.start_load(ctx, playlist, epg);
    }

    /// The previous (`step` -1) or next (1) provider, wrapping around;
    /// tells which one it is now.
    pub(super) fn cycle_provider(&mut self, ctx: &egui::Context, step: isize, time: f64) {
        let n = self.config.providers.len();
        if n < 2 {
            self.show_osd("One provider only: add more in Settings → Sources", time);
            return;
        }
        let next = (self.config.active as isize + step).rem_euclid(n as isize) as usize;
        self.switch_provider(ctx, next);
        let label = self.config.provider_labels()[next].clone();
        self.show_osd(format!("Provider: {label}"), time);
    }

    /// Empties the list and takes the sources of the provider that has
    /// just become active; loading them is up to the caller.
    pub(super) fn show_active_provider(&mut self) {
        self.stop();
        self.loading = None;
        // Channels of the old list must not be looked up in the new one.
        self.selected = None;
        self.current = None;
        self.previous = None;
        self.zap = None;
        self.group = None;
        self.query.clear();
        self.epg = Epg::default();
        self.set_playlist(Playlist::default());
        self.rebuild_guide();
        self.playlist_downloaded_at = None;
        self.epg_downloaded_at = None;
        self.playlist_input = self.config.playlist.clone().unwrap_or_default();
        self.epg_input = self.config.epg.clone().unwrap_or_default();
        self.resume_on_load = self.config.resume_last;
    }

    /// Takes over the providers from the settings dialog; the one edited
    /// last becomes the active one. Returns true if that is another one.
    pub(super) fn apply_providers(&mut self, draft: &SettingsDraft) -> bool {
        let (drafts, editing) = draft.providers_result();
        let old = self.config.profiles();
        let switched = drafts.get(editing).and_then(|d| d.from) != Some(self.config.active);
        let profiles = drafts
            .into_iter()
            .map(|d| {
                let mut p = d.from.and_then(|i| old.get(i).cloned()).unwrap_or_default();
                p.name = d.name;
                p.playlist = Some(d.playlist).filter(|s| !s.is_empty());
                p.epg = Some(d.epg).filter(|s| !s.is_empty());
                p
            })
            .collect();
        self.config.set_profiles(profiles, editing);
        if switched {
            self.dlog(&format!("provider: #{} (settings)", self.config.active));
            self.show_active_provider();
        }
        switched
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::demo_data;
    use openzap::config::Profile;

    /// The demo app with a second provider ("Home"), the first active.
    fn two_providers() -> App {
        let (playlist, epg) = demo_data(0);
        let mut app = App::new(playlist, epg, vec![]);
        let mut profiles = app.config.profiles();
        profiles[0].playlist = Some("/tv/a.m3u".into());
        profiles[0].favorites.insert("news.example".into());
        profiles.push(Profile {
            name: "Home".into(),
            playlist: Some("/tv/home.m3u".into()),
            epg: Some("/tv/home.xml".into()),
            ..Profile::default()
        });
        app.config.set_profiles(profiles, 0);
        app.playlist_input = "/tv/a.m3u".into();
        app
    }

    #[test]
    fn switching_loads_the_other_providers_sources() {
        let mut app = two_providers();
        let ctx = egui::Context::default();
        app.selected = Some(1);
        app.playing = Some(1);
        app.query = "film".into();
        app.switch_provider(&ctx, 1);

        assert_eq!(app.config.active, 1);
        assert_eq!(app.playlist_input, "/tv/home.m3u");
        assert_eq!(app.epg_input, "/tv/home.xml");
        assert!(app.playlist.channels.is_empty(), "the old list is gone");
        assert_eq!((app.selected, app.playing), (None, None));
        assert!(app.query.is_empty());
        assert!(app.config.favorites.is_empty(), "Home's favorites");
        assert!(app.loading.is_some() && app.pending_save);

        app.switch_provider(&ctx, 0);
        assert!(app.config.favorites.contains("news.example"));
        assert_eq!(app.playlist_input, "/tv/a.m3u");
    }

    #[test]
    fn switching_to_the_active_provider_changes_nothing() {
        let mut app = two_providers();
        app.playing = Some(1);
        app.switch_provider(&egui::Context::default(), 0);
        assert_eq!(app.playing, Some(1));
        assert!(app.loading.is_none());
    }

    #[test]
    fn settings_add_a_provider_and_switch_to_it() {
        let mut app = two_providers();
        app.config.favorites.insert("film.example".into());
        let mut draft = SettingsDraft::new(&app.playlist_input, "", &app.config);
        draft.add_provider();
        draft.name = "Third".into();
        draft.playlist = "http://tv.example.com/list.m3u?key=fakekey".into();
        app.playing = Some(0);
        assert!(app.apply_settings(draft), "the new provider is loaded");

        assert_eq!(app.config.providers.len(), 3);
        assert_eq!(app.config.active, 2);
        assert_eq!(
            app.playlist_input,
            "http://tv.example.com/list.m3u?key=fakekey"
        );
        assert_eq!(app.playing, None);
        assert!(app.config.favorites.is_empty());
        app.config.switch_provider(0);
        assert!(
            app.config.favorites.contains("film.example"),
            "the first provider's favorites made before saving are kept"
        );
    }

    #[test]
    fn settings_without_provider_changes_keep_the_list() {
        let mut app = two_providers();
        app.playing = Some(1);
        let draft = SettingsDraft::new(&app.playlist_input, "", &app.config);
        assert!(!app.apply_settings(draft));
        assert_eq!(app.playing, Some(1));
        assert_eq!(app.config.provider_labels(), ["a.m3u", "Home"]);
    }

    #[test]
    fn removing_the_active_provider_shows_another_one() {
        let mut app = two_providers();
        let mut draft = SettingsDraft::new(&app.playlist_input, "", &app.config);
        draft.remove_provider();
        assert!(app.apply_settings(draft));
        assert_eq!(app.config.providers.len(), 1);
        assert_eq!(app.playlist_input, "/tv/home.m3u");
        assert_eq!(app.config.epg.as_deref(), Some("/tv/home.xml"));
    }

    #[test]
    fn providers_are_cycled_with_wrap_around() {
        let mut app = two_providers();
        let ctx = egui::Context::default();
        app.cycle_provider(&ctx, 1, 0.0);
        assert_eq!(app.config.active, 1);
        assert_eq!(
            app.osd.as_ref().map(|(t, _)| t.as_str()),
            Some("Provider: Home")
        );
        app.cycle_provider(&ctx, 1, 0.0);
        assert_eq!(app.config.active, 0, "wraps around");
        app.cycle_provider(&ctx, -1, 0.0);
        assert_eq!(app.config.active, 1);
    }

    #[test]
    fn a_saved_playlist_from_today_is_used_when_switching() {
        assert_eq!(switch_policy(UpdatePolicy::OnStart), UpdatePolicy::Daily);
        assert_eq!(switch_policy(UpdatePolicy::Never), UpdatePolicy::Never);
    }
}
