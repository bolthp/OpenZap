//! Keeps the screen on while a stream plays. mpv would do this itself
//! (`stop-screensaver`), but it does not own our window.
//!
//! - Windows: `SetThreadExecutionState` on the UI thread.
//! - Linux: the desktop portal's Inhibit (GNOME, KDE, also inside the
//!   Flatpak), else `org.freedesktop.ScreenSaver`; over D-Bus on a thread
//!   of its own, so a slow bus never holds up a frame.
//! - Elsewhere nothing yet.

use std::sync::Arc;

use crate::debuglog::DebugLog;

/// Asks the system to keep the screen on, or lets it sleep again.
pub struct KeepAwake {
    on: bool,
    sys: sys::Inhibitor,
}

impl KeepAwake {
    pub fn new(log: Option<Arc<DebugLog>>) -> Self {
        KeepAwake {
            on: false,
            sys: sys::Inhibitor::new(log),
        }
    }

    /// Called every frame; only a change reaches the system.
    pub fn set(&mut self, on: bool) {
        if changed(&mut self.on, on) {
            self.sys.set(on);
        }
    }
}

/// Stores `new` in `state`; true when that is a change.
fn changed(state: &mut bool, new: bool) -> bool {
    std::mem::replace(state, new) != new
}

fn log(log: &Option<Arc<DebugLog>>, msg: &str) {
    if let Some(log) = log {
        log.line(msg);
    }
}

#[cfg(windows)]
mod sys {
    use std::sync::Arc;

    use crate::debuglog::DebugLog;

    const ES_CONTINUOUS: u32 = 0x8000_0000;
    const ES_SYSTEM_REQUIRED: u32 = 0x0000_0001;
    const ES_DISPLAY_REQUIRED: u32 = 0x0000_0002;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn SetThreadExecutionState(flags: u32) -> u32;
    }

    pub struct Inhibitor {
        log: Option<Arc<DebugLog>>,
    }

    impl Inhibitor {
        pub fn new(log: Option<Arc<DebugLog>>) -> Self {
            Inhibitor { log }
        }

        /// The state belongs to the calling thread: always the UI thread.
        pub fn set(&mut self, on: bool) {
            let flags = if on {
                ES_CONTINUOUS | ES_SYSTEM_REQUIRED | ES_DISPLAY_REQUIRED
            } else {
                ES_CONTINUOUS
            };
            // SAFETY: takes flags only; 0 means it failed.
            let ok = unsafe { SetThreadExecutionState(flags) } != 0;
            super::log(
                &self.log,
                &format!("screen kept on: {on}{}", if ok { "" } else { " (failed)" }),
            );
        }
    }
}

#[cfg(target_os = "linux")]
mod sys {
    use std::collections::HashMap;
    use std::sync::Arc;
    use std::sync::mpsc::{Receiver, Sender, channel};
    use std::time::{Duration, Instant};

    use zbus::blocking::{Connection, MessageIterator};
    use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};

    use crate::debuglog::DebugLog;

    const PORTAL: &str = "org.freedesktop.portal.Desktop";
    const REQUEST: &str = "org.freedesktop.portal.Request";
    const SCREENSAVER: &str = "org.freedesktop.ScreenSaver";
    /// Inhibit flags of the portal: suspend and idle (screen saver, blanking).
    const SUSPEND_AND_IDLE: u32 = 4 | 8;
    const REASON: &str = "Playing video";
    /// The portal reports a failed inhibit right after the call (GNOME's
    /// backend without a GNOME session answers within a fraction of a
    /// second); silence means it holds.
    const RESPONSE_WAIT: Duration = Duration::from_secs(2);

    pub struct Inhibitor {
        tx: Option<Sender<bool>>,
    }

    impl Inhibitor {
        pub fn new(log: Option<Arc<DebugLog>>) -> Self {
            let (tx, rx) = channel::<bool>();
            let spawned = std::thread::Builder::new()
                .name("keep-awake".into())
                .spawn(move || {
                    let mut bus = None;
                    let mut held = None;
                    for on in rx {
                        if on && held.is_none() {
                            held = inhibit(&mut bus, &log);
                        } else if !on && let Some(h) = held.take() {
                            release(&bus, h, &log);
                        }
                    }
                });
            Inhibitor {
                tx: spawned.ok().map(|_| tx),
            }
        }

        pub fn set(&mut self, on: bool) {
            if let Some(tx) = &self.tx {
                let _ = tx.send(on);
            }
        }
    }

    /// The session bus and the portal's answers to our requests
    /// (request path, response code), read by a thread of their own.
    struct Bus {
        conn: Connection,
        responses: Receiver<(String, u32)>,
        requests: u32,
    }

    impl Bus {
        fn open() -> zbus::Result<Bus> {
            let conn = Connection::session()?;
            let sender = conn
                .unique_name()
                .map(|n| n.to_string())
                .unwrap_or_default();
            let rule = zbus::MatchRule::builder()
                .msg_type(zbus::message::Type::Signal)
                .interface(REQUEST)?
                .member("Response")?
                .path_namespace(request_path(&sender, "").trim_end_matches('/').to_owned())?
                .build();
            let messages = MessageIterator::for_match_rule(rule, &conn, None)?;
            let (tx, responses) = channel();
            std::thread::Builder::new()
                .name("keep-awake-bus".into())
                .spawn(move || {
                    for msg in messages.flatten() {
                        let path = msg.header().path().map(|p| p.to_string());
                        let body = msg.body();
                        let code = body.deserialize::<(u32, HashMap<String, OwnedValue>)>();
                        if let (Some(path), Ok((code, _))) = (path, code)
                            && tx.send((path, code)).is_err()
                        {
                            break;
                        }
                    }
                })
                .map_err(|e| zbus::Error::Failure(e.to_string()))?;
            Ok(Bus {
                conn,
                responses,
                requests: 0,
            })
        }

        /// Asks the portal; `Ok(false)` when it answered that it cannot.
        fn portal_inhibit(&mut self) -> zbus::Result<(OwnedObjectPath, bool)> {
            self.requests += 1;
            let token = format!("openzap{}", self.requests);
            let options = HashMap::from([
                ("reason", Value::from(REASON)),
                ("handle_token", Value::from(token.as_str())),
            ]);
            let handle = self
                .conn
                .call_method(
                    Some(PORTAL),
                    "/org/freedesktop/portal/desktop",
                    Some("org.freedesktop.portal.Inhibit"),
                    "Inhibit",
                    &("", SUSPEND_AND_IDLE, options),
                )?
                .body()
                .deserialize::<OwnedObjectPath>()?;
            let deadline = Instant::now() + RESPONSE_WAIT;
            while let Some(left) = deadline.checked_duration_since(Instant::now()) {
                match self.responses.recv_timeout(left) {
                    Ok((path, code)) if path == handle.as_str() => return Ok((handle, code == 0)),
                    Ok(_) => {}
                    Err(_) => break,
                }
            }
            Ok((handle, true))
        }
    }

    /// The object path the portal gives a request: the caller's unique
    /// name without ':' and with '.' as '_', then the token.
    pub(super) fn request_path(sender: &str, token: &str) -> String {
        let sender = sender.trim_start_matches(':').replace('.', "_");
        format!("/org/freedesktop/portal/desktop/request/{sender}/{token}")
    }

    /// What has to be given back to let the screen sleep.
    enum Held {
        Portal(OwnedObjectPath),
        ScreenSaver(u32),
    }

    fn inhibit(bus: &mut Option<Bus>, log: &Option<Arc<DebugLog>>) -> Option<Held> {
        if bus.is_none() {
            match Bus::open() {
                Ok(b) => *bus = Some(b),
                Err(e) => {
                    super::log(log, &format!("screen kept on: no session bus: {e}"));
                    return None;
                }
            }
        }
        let bus = bus.as_mut()?;
        let portal = match bus.portal_inhibit() {
            Ok((handle, true)) => {
                super::log(log, "screen kept on: portal");
                return Some(Held::Portal(handle));
            }
            Ok(_) => "refused".to_string(),
            Err(e) => e.to_string(),
        };
        let saver = bus
            .conn
            .call_method(
                Some(SCREENSAVER),
                "/org/freedesktop/ScreenSaver",
                Some(SCREENSAVER),
                "Inhibit",
                &("OpenZap", REASON),
            )
            .and_then(|reply| reply.body().deserialize::<u32>());
        match saver {
            Ok(cookie) => {
                super::log(
                    log,
                    &format!("screen kept on: org.freedesktop.ScreenSaver (portal: {portal})"),
                );
                Some(Held::ScreenSaver(cookie))
            }
            Err(e) => {
                super::log(
                    log,
                    &format!("screen kept on: failed (portal: {portal}; screen saver: {e})"),
                );
                None
            }
        }
    }

    fn release(bus: &Option<Bus>, held: Held, log: &Option<Arc<DebugLog>>) {
        let Some(bus) = bus else { return };
        let result = match &held {
            Held::Portal(handle) => {
                bus.conn
                    .call_method(Some(PORTAL), handle, Some(REQUEST), "Close", &())
            }
            Held::ScreenSaver(cookie) => bus.conn.call_method(
                Some(SCREENSAVER),
                "/org/freedesktop/ScreenSaver",
                Some(SCREENSAVER),
                "UnInhibit",
                &(*cookie,),
            ),
        };
        match result {
            Ok(_) => super::log(log, "screen kept on: false"),
            Err(e) => super::log(log, &format!("screen kept on: release failed: {e}")),
        }
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
mod sys {
    use std::sync::Arc;

    use crate::debuglog::DebugLog;

    pub struct Inhibitor;

    impl Inhibitor {
        pub fn new(_log: Option<Arc<DebugLog>>) -> Self {
            Inhibitor
        }

        pub fn set(&mut self, _on: bool) {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_changes_count() {
        let mut state = false;
        assert!(!changed(&mut state, false));
        assert!(changed(&mut state, true));
        assert!(!changed(&mut state, true));
        assert!(changed(&mut state, false));
        assert!(!state);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn portal_request_paths() {
        assert_eq!(
            sys::request_path(":1.42", "openzap1"),
            "/org/freedesktop/portal/desktop/request/1_42/openzap1"
        );
    }
}
