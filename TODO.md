# TODO

Backlog, roughly in priority order. Move items to a commit message when done.

## Playback

- [x] The screen stays on while a stream plays (2026-12-08, user report:
      the monitor went dark in fullscreen on Windows and Linux). Not while
      paused, stopped or failed. Windows: `SetThreadExecutionState`;
      Linux: the desktop portal's Inhibit (idle + suspend), else
      `org.freedesktop.ScreenSaver` (src/awake.rs, the `--debug` log says
      which). Checked in WSL: the portal refuses there (no GNOME session),
      the fallback gets Inhibit / UnInhibit (fake service). Windows works
      (0.8.1 via winget, 2026-12-08): `powercfg /requests` lists openzap.exe
      under DISPLAY and SYSTEM while playing. To check: Ubuntu, the Deck
      (Desktop and Game Mode). macOS: nothing yet. Deck, 0.8.2
      (2026-12-15): not checked; in Game Mode Steam shows its own
      slideshow of screenshots after a while, in games too, so the
      check there depends on that Steam setting. Desktop Mode untested.
- [x] **Hardware decoding** (on by default, `auto-safe`, falls back to the
      CPU) works on Windows + NVIDIA (nvdec, also 4K HDR HEVC 10-bit),
      Windows + AMD integrated graphics (Radeon 610M: `d3d11va-copy`, 4K HDR
      at full frame rate), the Steam Deck (VAAPI: `vaapi-copy`, 4K HEVC
      10-bit) and Ubuntu + NVIDIA on Wayland (Flatpak, 4K).
- [ ] Hardware decoding not yet tried: Windows with Intel graphics (no such
      device at hand, 2026-12-04).
- [x] Zero-copy VAAPI on Linux: mpv now gets the X11 or Wayland display,
      and OpenGL runs on EGL under X11 too (eframe's GLX is left out), so
      `hwdec=auto-safe` can pick `vaapi` instead of `vaapi-copy` (mpv falls
      back to the copy by itself). Checked in WSL: EGL on X11 starts and
      plays (software decoding; WSLg's X server has no DRI3, so GL there is
      llvmpipe now). 0.7.0 on Ubuntu 26.04, laptop with AMD integrated +
      NVIDIA graphics (2026-12-03): the AMD iGPU decodes, the
      info shows `vaapi` (zero-copy), picture clean; the same laptop on
      Windows shows `nvdec`. Steam Deck, 0.7.0 (2026-12-03): `vaapi` too.
- [x] Themes (0.7.0) all checked on Ubuntu (2026-12-03); Graphite is the
      user's choice, the app icon now follows it (graphite, yellow bolt).

## Inspired by OTT-Play

Feature set to aim for (see the OTT-Play player for TVs); roughly by value.

- [ ] Archive: shift (`tvg-rec`) works with a real provider; timeshift is
      only tested against a local server so far. Flussonic and templates are only tested against synthetic
      URLs. Flussonic "watch from the start"
      of a running programme asks for its full length; check the server's
      answer. Timeshift keys (Space, arrows, Home, End) not yet tried on
      Windows. Xtream Codes (`/timeshift/<user>/<pass>/<min>/<Y-m-d:H-M>/<id>`)
      is not supported yet: the server's time zone is unclear.
- [x] Several providers (0.8.0): settings → Sources → Provider (+ / trash,
      name), a picker above the channel list when there are two or more.
      Each provider keeps its sources, favorites, last channel, per-channel
      picture/deinterlacing/guide shift and parental locks (the PIN is
      shared); update policies, proxy and the rest stay global. Switching
      uses a saved playlist from today ("on every start" counts as the
      start of OpenZap). Old config files read as one provider and are
      written as before until a second one or a name is added. Checked in
      WSL (2026-12-03): add and name a provider, save switches to it,
      picker switches back and forth, favorites and last channel per
      provider, config written in blocks.
  - [x] From the keyboard (`P` / `Shift+P`) and gamepad (View + LB / RB,
        View then does not toggle the list), with an OSD naming the
        provider. Checked in WSL: `P` switches. Gamepad not tried yet.
- [x] Parental control (0.8.0): PIN (4–8 digits, stored as a hash) for
      chosen groups (settings) and channels (right-click). Locked channels
      show a lock, are skipped when zapping and ask for the PIN (keypad for
      touch/gamepad); then all stay open until a channel without a lock is
      played or the lock button above the list is clicked. 5 wrong PINs pause it for 30 s.
      Checked in WSL: prompt on start for a locked last channel, wrong and
      right PIN, re-locking stops the channel, unlocking the settings
      section over the settings dialog, locking a channel from its menu.
      Steam Deck, 0.8.1 (2026-12-08): the D-pad worked until the PIN field
      had the focus, then nothing moved it (touch only), also between the
      two PIN fields in the settings: egui's text fields keep every arrow.
      Fixed: Up / Down leave one-line fields (Left / Right still move the
      cursor), every arrow leaves the PIN fields (unit test). Deck, 0.8.2
      (2026-12-15): works: the D-pad moves from the PIN field to the
      keypad and OK, digits and the delete key work, the two PIN fields in
      the settings are reachable.
      Windows (2026-12-03): after saving a new PIN the locks showed but the
      channels played without it until a restart (whoever set the PIN was
      treated as having entered it). Fixed: saving changed parental settings
      locks at once (a locked channel on screen stops); saving without such
      changes keeps channels opened by the PIN.
      Windows retest (2026-12-03): still "not working": one PIN on start
      opened all locked channels for the whole session (log: back from
      open channels to locked ones without a PIN); reopening the settings
      after saving showed a bare "need the PIN" page that looked like
      parental control was off. Changed: playing a channel without a lock
      closes the locked ones again; the settings' PIN opens only the
      settings; after entering or setting the PIN the settings stay open
      for 15 minutes; the locked page says "On: a PIN is set" and what is
      locked. Checked in WSL: settings PIN opened the page but not the
      channels; saving a new locked group locked it at once and reopening
      needed no PIN; PIN for a locked channel, then an open one, then a
      locked one asked again.
      Windows retest (2026-12-03): the PIN typed for a locked channel on
      start also opened the parental settings for 15 minutes, so the PIN
      could be changed without knowing it (log: channel PIN at 3.7 s,
      settings changed at 32.9 s). Fixed: only the PIN entered in the
      settings (or a newly set one) opens them. Checked in WSL: Film opened
      with the PIN, the settings page still asked for it.
      Windows (2026-12-03): works; the settings locked again after a while.
- [-] Picture-in-picture (second player instance): dropped 2026-12-04, the
      user doubts anyone would use it.

## Interface

- [x] Clear button in the search field (2026-12-04): a cross at its right
      end while there is text; it empties the field and shows the whole
      list. Drawn over the field, so the layout does not move. Checked in
      WSL (long text stops before the cross, hover, click); confirmed on
      Ubuntu (AppImage, Wayland, 2026-12-04).
- [x] PIN fields keep the cursor after the last digit (2026-12-04, Windows
      report: the cursor stayed first while digits were added, and
      deleting did not happen at the cursor). The keypad and the digit
      filter changed the text without moving the field's cursor; now the
      prompt and the settings' PIN fields put it at the end every frame.
      Confirmed on Ubuntu (AppImage, Wayland, 2026-12-04).
- [x] Toggle buttons show when they are on (2026-12-03, Windows report):
      since the own look (Phosphor icons, 0.7.0) the list, on-top and guide
      buttons switched but never looked pressed (egui draws no frame for a
      selected button whose frame is hidden while inactive). Mute was hard
      to see too: now its button is highlighted with a yellow icon and the
      volume slider fades while the sound is off. Checked in WSL; Windows
      (2026-12-03): the buttons are highlighted now; Ubuntu (AppImage,
      Wayland, 2026-12-04) too.
- [x] Design pass (VS Code-like, minimal): Inter for text, Phosphor icons
      (font files in assets/fonts; the egui-phosphor crate lags behind egui),
      flat icon buttons, themes Dark Modern / Graphite / Mono / Light (bar
      over the video stays dark). Checked in WSL on all four themes.
- [x] Settings in pages (tabs): Sources, Playback, Interface, Network,
      Parental control. PgUp / PgDn or Ctrl+(Shift+)Tab switch pages, so a
      gamepad's LB / RB do too; a page with an error is shown in red; the
      dialog keeps one size on every page and opens on the page used last.
      Checked in WSL (2026-12-03): all pages fit without scrolling on a
      1600×900 window at WSL's scale, same width on every page, PgDn also
      from inside a text field, error page in red. Steam Deck, 0.8.0
      (2026-12-08): LB / RB switch pages, but neither the D-pad nor the
      stick reached the items (only touch did): egui moves the focus with
      arrows only from a focused widget, and none is on opening or after a
      page switch. Fixed: the first arrow then focuses the page's first
      item (frame test). Deck, 0.8.1 (2026-12-08): the D-pad now reaches
      the items, but got stuck in the PIN fields (see Parental control).
- [x] Group menu above the list with the D-pad (Deck, 0.8.1, 2026-12-08):
      the focus went down the groups but the menu did not scroll, so it
      left the visible part. egui does not scroll to a widget focused by
      arrows; now the group menu and the locked groups in the settings
      scroll it into view (unit test). Deck, 0.8.2 (2026-12-15): scrolls
      as it should; once, on the first try, something seemed to jump, not
      reproduced since (user will report if it comes back).
- [x] Window size kept between runs (2026-12-15, Windows report: the
      window came back smaller, in odd proportions). eframe saves the size
      divided by the interface scale and restores it multiplied by the
      scale at window creation, but the app set its scale only after that:
      with `scale=125` the window shrank by 1.25 on every run until it hit
      the minimum on one side. Now eframe starts at the saved scale (unit
      test). Windows (2026-12-16): the size is kept now, also after
      changing the interface scale and restarting. Linux had the
      same bug at scales other than 100 % (shared code; below 100 % the
      window grew instead, up to the monitor size); not checked there.
- [ ] Maybe later: hover/press animations (user not sure they want them).
- [ ] Toolkit question (decided: stay on egui for now). Alternatives looked at:
      Slint (declarative, polished widgets, can render under an OpenGL
      underlay), iced (Elm-style), Tauri/Dioxus (web UI — embedding mpv's
      video is much harder there). egui fits the mpv OpenGL embedding well
      and can look good with styling; revisit only if styling hits limits.

## Settings

- [x] Preferred audio and subtitle languages (settings → Playback, e.g.
      `ru, en`; `ru` also finds `rus`, `de` finds `ger`/`deu`). Checked with
      libmpv on a synthetic TS with `eng` + `deu` audio; checked by hand
      with 0.7.0 (2026-12-03): the default audio and subtitle languages
      are picked.
- [x] Deinterlacing (0.7.1): settings → Playback (Auto: only frames
      marked interlaced, On, Off) and `D` for the channel on screen,
      remembered per channel; the info shows "Deinterlacing: on". Checked in
      WSL with a synthetic 576i MPEG-2 TS (Auto finds it, D switches) and
      libmpv 0.41. Windows + NVIDIA, 0.7.1 with the real playlist
      (2026-12-03): of 24 channels Auto turned it on for the 2 interlaced
      ones only, on the GPU (nvdec + `bwdif_cuda`); D cycles On/Off/Auto,
      a clearly visible difference. With VA-API: works in the AppImage on
      the Ubuntu 26.04 laptop, Wayland (2026-12-04); not yet seen on the Deck.

## Network

- [x] Proxy (settings → Network): HTTP and SOCKS4/5 for playlists, guides
      and logos (ureq); streams only through an HTTP proxy (mpv's
      `http-proxy`, FFmpeg has no SOCKS). Empty: ureq follows `ALL_PROXY` /
      `HTTPS_PROXY` / `HTTP_PROXY`. Tried in WSL with a local test proxy
      (`logproxy.py`): HTTP with and without a login (playlist, guide, logos,
      TS and HTTPS HLS streams via CONNECT), SOCKS4a and SOCKS5h with a login
      (downloads only, streams direct as intended); a wrong login or a dead
      proxy now says so instead of "network error". Also through a remote
      server (Canada, via SSH tunnel; HTTP and SOCKS5h with a login): real
      playlist, guide, logos and an HTTPS HLS channel; traffic left from the
      server's address. HTTP streams start slowly there (~15 s: 105 ms RTT,
      and FFmpeg sends the login only after a 407 on every connection).
- [x] Proxy: changing it in the settings while running (the playlist,
      guide and channel are loaded again, logos that failed are retried).
      Checked on Windows (0.7.1 dev, 2026-12-03) against the WSL test proxy
      with a host reachable only through it: none → HTTP with login (list,
      guide, logo through CONNECT; test streams and an HTTPS channel play) →
      wrong password (407; saved copy of the list, the HTTPS channel fails
      with mpv's "Could not connect to server") → SOCKS5h (downloads through
      it, test streams fail as expected, HTTPS direct) → HTTP again → none
      (saved copy, HTTPS direct). Since then a stream that fails names the
      cause (proxy login refused, no connection through the proxy, SOCKS
      not used for streams, no internet) from curl's and FFmpeg's log
      wording, the message over the video wraps, and the debug log says why
      a saved copy was used. Checked on Windows (2026-12-03): curl logs
      `HTTP error 407` for HTTP streams and `Could not connect to server`
      for HTTPS ones through a proxy with a wrong password, `Could not
      resolve hostname` with SOCKS; all three are recognised.

## Logos

- [x] Logos in memory are limited for very long lists: at most 512
      textures (least recently drawn go first), 64 loaded but not yet shown,
      128 waiting downloads (those scrolled past are dropped). Dropped ones
      come back from the disk cache.

## Testing

- Public playlists for manual tests (no keys, many formats and odd names):
  <https://github.com/iptv-org/iptv/tree/master/streams>. Never commit
  downloaded copies; unit tests keep using synthetic `example.com` data.

## Gamepads and Steam Deck

- [x] Runs on the Steam Deck: the Flatpak in Desktop Mode, a non-Steam
      game in Game Mode (fullscreen under gamescope); the settings dialog
      fits the screen. Bluetooth headphones work (the sound loss seen in
      0.5.1 did not come back).
- [x] No sound in Game Mode (0.5.2): WirePlumber restored a saved mute for
      streams named "mpv". 0.5.3 names the stream "OpenZap", shows a mute
      by the system mixer and lifts it with M; sound confirmed on the Deck.
      Still to see there: the "Muted in the system mixer" note and M.
- [x] No way to quit in Game Mode except the Steam menu: quit button (🚪)
      (0.5.4, works on the Deck). `Ctrl` + `Q` cannot be typed there (no Ctrl
      on Steam's keyboard): a gamepad button for quitting comes with native
      gamepad support.
- [x] Browse… in Game Mode showed no dialog (no portal backend for it) and
      left processes behind that kept Steam thinking the game still ran.
      0.5.5 uses a built-in file browser there (`XDG_CURRENT_DESKTOP`
      contains gamescope, or `SteamGamepadUI=1`; the `session:` log line
      shows the variables). Works on the Deck: fits the screen, no leftover
      processes, Steam returns to the library at once; "All files" and moving
      through the list with the D-pad work too.
- [x] Gamepad control (0.6.0): `gilrs` on a thread, buttons become the
      existing keys (src/pad.rs). Works on the Deck with Steam's Gamepad
      template ("Steam Virtual Gamepad", SDL mapping), also when the layout
      is switched while running; all buttons, the file browser and
      View + Menu quit confirmed. Holding ↓ on the video opened 10 streams
      a second: switches in quick succession now play only where they stop.
      0.6.1 confirmed on the Deck (debounced zapping).
- [x] List flicker on the Deck: 0.6.1 flickered only at the last
      channels; with the clamp in 0.6.2 the selected row always sits at the
      bottom and flickers on every move (Deck, 2026-11-27). Not reproduced
      on WSL (docked and overlay, 100 % and 75 %) nor in a headless test
      of the Deck setup (Game Mode, 75 %, list on the right opened with A,
      D-pad down). The centring now uses the list height egui drew last
      frame instead of an estimate; `--debug` logs the scroll values
      ("list scroll:"). Cause found on 0.6.3 (Deck, 2026-12-02): a finger
      tap leaves the (hidden) pointer over the list, and rows moved there by
      the keys flicker; with the pointer moved off the list all is fine. Fix:
      no row hover highlight after a key scroll until the pointer moves or
      presses. Fixed in 0.7.0 (Deck, 2026-12-03): pointer left over the
      list, D-pad up and down, no flicker.
- [x] Settings dialog with a gamepad (0.6.0, Deck): D-pad moves between
      fields, A toggles/opens, B cancels, the focus outline is visible.
- [x] Interface scale (settings, `Ctrl` + `+`/`-`/`0`, 75–200 %) works on
      the Deck; no automatic "TV" scale for Game Mode needed (75 % is
      preferred there).
- [ ] Bar stayed up after the start in Game Mode until the screen was
      tapped (0.8.3, Deck, 2026-12-27): the hidden pointer stays where
      Steam's Play button was tapped, over the bar, and hovering held it.
      Fix: hovering holds the bar only while the pointer is in use (moved
      or pressed since the last key or gamepad button). To check on the Deck.
- [ ] After browsing the list and closing it, the bar showed the channel
      last selected instead of the one playing (0.8.3, Deck, 2026-12-27).
      Fix: the selection goes back to the channel playing when the list
      goes away (not while the guide panel is open). To check on the Deck.

## Packaging

- [x] Flatpak on the Steam Deck (KDE Plasma in Desktop Mode): video, VA-API
      decoding, file chooser.
- [x] Flatpak on Ubuntu (Wayland) with NVIDIA: video and 4K decoding work.
      The large first download is the Freedesktop runtime, fetched once
      and shared with other Flatpak apps.
- [x] Flatpak on Ubuntu (2026-12-02): Browse… opens the file chooser for
      the playlist and the guide; icon and menu entry are there. `openzap`
      is not a command there (Flatpak only exports `io.github.bolthp.OpenZap`
      / `flatpak run`), as expected.
- [ ] Publish on Flathub. Prepared for 0.7.0: repository renamed to
      bolthp/OpenZap (Flathub derives github.com/bolthp/OpenZap from the app
      ID), manifest and metainfo pass flatpak-builder-lint (gamepads use the
      conditional `--device-if=all:!has-input-device` + `--device=input`,
      which needs Flathub's org.flatpak.Builder to build), new screenshot
      with synthetic channels; `scripts/flathub-manifest.sh vX.Y.Z` writes
      the git-sourced manifest and cargo-sources.json.
      BLOCKED by Flathub's generative AI policy (requirements page,
      2026-12-02): manifests "must not contain AI-generated or AI-assisted
      content"; AI tools "must not open or automate Flathub submission pull
      requests, or generate their commit messages, descriptions, review
      comments, or replies"; AI-generated code in the app must be disclosed
      and is judged at reviewer discretion. So the submission (manifest,
      PR text, replies) has to be the author's own work; Claude must not
      prepare or file it.
- [x] AppImage (no runtime download): scripts/build-appimage.sh builds
      libmpv 0.42 / FFmpeg 9.0.2 / libplacebo like the Flatpak, plus newer
      wayland, libdrm and libva (VA-API drivers from the host), on Ubuntu
      22.04; release.yml job `appimage` (stack cached from main). Checked
      locally 2026-12-03: built in an Ubuntu 22.04 rootfs; plays in WSL
      (Ubuntu, X11) and in the 22.04 rootfs itself (X11, software decoding);
      menu entry points at the .AppImage file.
  - [x] First CI build (2026-12-03, run 47172427446): ~10 min with the
        libmpv build, stack cached (22 MB); the CI AppImage plays in WSL.
  - [x] Test on real hardware: VA-API (AMD/Intel), Wayland session, sound
        (PulseAudio / PipeWire-Pulse), Steam Deck desktop mode.
        Ubuntu 26.04 laptop (2026-12-04, CI AppImage of 562fbc2): starts,
        is the latest build, parental control works. Problems:
        - software decoding only (the Flatpak decodes with VA-API there):
          the host's drivers export only `__vaDriverInit_1_23`, the
          bundled libva 2.22 looks for 1_22 and older. Fixed: OpenZap
          loads the host's libva (and -drm/-x11/-wayland) before libmpv
          when it is at least as new as the bundled one
          (src/player/libva.rs; the debug log names the choice).
        - `--debug` wrote the log to ~/.config/openzap (the AppImage's own
          folder is read-only) without saying so. Fixed: next to the
          .AppImage file; the path is printed on the terminal.
        - "xkbcommon: ERROR: ... unrecognized keysym dead_hamza" on start:
          the bundled libxkbcommon (22.04) is older than the host's
          Compose files. Fixed: libxkbcommon is no longer bundled.
        Checked in WSL (Ubuntu, libva 2.23): the process maps the host's
        libva 2.23 and libxkbcommon, plays; the log lands next to the
        AppImage. VA-API itself cannot be tried in WSL (no access to the
        render node).
        Retest on the laptop (2026-12-04, Wayland, CI AppImage of 49b831a,
        run 47348336397): everything works: VA-API decoding, deinterlacing,
        the PIN cursor, the search clear button, pressed toggle buttons.
        `--debug` prints the log path on the terminal.
        Not checked here: Steam Deck desktop mode, Intel graphics.
- [x] Windows installer (MSI) next to the zip (wix/openzap.wxs, WiX 5 on the
      CI runner): per-user into %LOCALAPPDATA%\Programs\OpenZap (no admin,
      the debug log next to the exe stays writable), Start menu entry,
      uninstall from Settings → Apps, a newer MSI replaces the old one
      (fixed `UpgradeCode`). Settings stay in %APPDATA%. 0.7.0 MSI
      installed on Windows (2026-12-03): SmartScreen warned (unsigned: "More
      info" → "Run anyway"), then a quiet install with no questions, Start
      menu entry with icon ("Recently added"). Uninstall from Settings →
      Apps works; installing again showed no SmartScreen warning. Upgrade
      0.7.0 → 0.7.1 MSI (2026-12-03): one entry with the new version, new
      icon in the Start menu, settings kept. Code signing: not for now
      (decided 2026-12-05). If wanted later: SignPath Foundation signs
      open-source projects for free (publisher shown as SignPath
      Foundation; automated CI build, 2FA, an application to review).
- [ ] winget (planned with 1.0.0): manifests in winget/ (bolthp.OpenZap,
      MSI, per-user). 0.8.0 passes `winget validate` (2026-12-05).
      `winget install --manifest` on Windows (2026-12-05): download, hash
      check, quiet install; replaced the MSI-installed 0.7.1 with 0.8.0
      (per-user context, files in %LOCALAPPDATA%\Programs\OpenZap; winget
      lists it as ARP\Machine anyway). SmartScreen still asked ("Run
      anyway"): winget does not avoid it for an unsigned MSI. `winget
      uninstall openzap` removes it; settings are kept. 0.8.1 (2026-12-08):
      `winget install --manifest` works (download, hash, install); local
      manifests first need `winget settings --enable LocalManifestFiles`
      (admin). `winget upgrade --manifest` with nothing installed says "No
      installed package found" (expected; upgrade from 0.8.0 not tried).
      `winget upgrade --manifest` 0.8.2 → 0.8.3 (2026-12-16): "No
      installed package found", though `winget list` shows 0.8.2 (as
      ARP\Machine\X64\{ProductCode}, registry under HKLM). Likely cause
      (from the log): upgrade looks the manifest's Id up in the sources
      (winget, msstore) to tie it to the installed app, and bolthp.OpenZap
      is not in winget-pkgs yet, so a local manifest cannot upgrade.
      Instead: `winget install --manifest` of 0.8.3 over 0.8.2 (the MSI's
      MajorUpgrade replaces it). Real `winget upgrade` only after the PR.
      Checked (2026-12-16): download, hash, install; `winget list openzap`
      then shows only 0.8.3 (new ProductCode), 0.8.2 is gone.
      winget-pkgs welcomes agents (AGENTS.md); the PR comes from
      the user's account. Later: open the PR on each release automatically.
- [ ] macOS build, once someone can test it (the user has no Mac,
      2026-12-04).
