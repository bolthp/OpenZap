//! Parental control: a PIN that guards chosen groups and channels.
//!
//! The PIN is kept as a hash so it cannot be read from the config at a
//! glance. With 4–8 digits it is no real secret (anyone with the file can
//! try them all); it keeps children out, not attackers.

use std::collections::BTreeSet;

pub const MIN_PIN_LEN: usize = 4;
pub const MAX_PIN_LEN: usize = 8;

/// Wrong PINs in a row before entering is paused.
pub const MAX_FAILURES: u32 = 5;
/// How long entering is paused after too many wrong PINs, seconds.
pub const PAUSE_SECS: f64 = 30.0;

/// After the PIN was entered in the settings or a new one was set, the
/// parental settings stay open this long (seconds) without asking again.
pub const SETTINGS_OPEN_SECS: f64 = 15.0 * 60.0;

/// 4–8 digits.
pub fn is_valid_pin(pin: &str) -> bool {
    (MIN_PIN_LEN..=MAX_PIN_LEN).contains(&pin.len()) && pin.bytes().all(|b| b.is_ascii_digit())
}

/// The stored form of a PIN: FNV-1a (64 bit) as hex. Not `DefaultHasher`,
/// whose output may change between Rust releases.
pub fn hash_pin(pin: &str) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in "openzap-pin:".bytes().chain(pin.bytes()) {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{hash:016x}")
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Parental {
    /// `hash_pin` of the PIN; `None`: parental control is off.
    pub pin_hash: Option<String>,
    /// Group titles whose channels are locked.
    pub locked_groups: BTreeSet<String>,
    /// Keys (`Channel::key`) of single locked channels.
    pub locked_channels: BTreeSet<String>,
}

impl Parental {
    /// A PIN is set, so locks apply.
    pub fn is_on(&self) -> bool {
        self.pin_hash.is_some()
    }

    pub fn pin_matches(&self, pin: &str) -> bool {
        self.pin_hash.as_deref() == Some(hash_pin(pin).as_str())
    }

    /// Whether the channel with this key and group is locked.
    pub fn is_locked(&self, key: &str, group: Option<&str>) -> bool {
        self.is_on()
            && (self.locked_channels.contains(key)
                || group.is_some_and(|g| self.locked_groups.contains(g)))
    }

    /// Locks or unlocks a single channel; returns its new state.
    pub fn toggle_channel(&mut self, key: &str) -> bool {
        if self.locked_channels.remove(key) {
            false
        } else {
            self.locked_channels.insert(key.to_string());
            true
        }
    }
}

/// Counts wrong PINs and pauses entering after too many. Times are egui
/// input times in seconds.
#[derive(Debug, Default)]
pub struct Attempts {
    failures: u32,
    paused_until: Option<f64>,
}

impl Attempts {
    /// Seconds left before a PIN may be entered again.
    pub fn paused_for(&self, time: f64) -> Option<f64> {
        self.paused_until
            .map(|until| until - time)
            .filter(|&left| left > 0.0)
    }

    pub fn succeeded(&mut self) {
        *self = Attempts::default();
    }

    /// A wrong PIN; true if entering is paused now.
    pub fn failed(&mut self, time: f64) -> bool {
        self.failures += 1;
        if self.failures >= MAX_FAILURES {
            self.failures = 0;
            self.paused_until = Some(time + PAUSE_SECS);
            true
        } else {
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pins_are_four_to_eight_digits() {
        for good in ["0000", "1234", "12345678"] {
            assert!(is_valid_pin(good), "{good}");
        }
        for bad in ["", "123", "123456789", "12a4", " 1234", "١٢٣٤"] {
            assert!(!is_valid_pin(bad), "{bad}");
        }
    }

    #[test]
    fn hash_is_stable_and_hides_the_pin() {
        let h = hash_pin("1234");
        assert_eq!(h, hash_pin("1234"));
        assert_ne!(h, hash_pin("1235"));
        assert_eq!(h.len(), 16);
        assert!(!h.contains("1234"));
    }

    #[test]
    fn locks_apply_only_with_a_pin() {
        let mut p = Parental::default();
        p.locked_groups.insert("Adult".into());
        p.toggle_channel("film.example");
        assert!(!p.is_locked("film.example", None), "no PIN, no locks");

        p.pin_hash = Some(hash_pin("1234"));
        assert!(p.pin_matches("1234") && !p.pin_matches("0000"));
        assert!(p.is_locked("film.example", Some("Movies")));
        assert!(p.is_locked("other.example", Some("Adult")));
        assert!(!p.is_locked("other.example", Some("News")));
        assert!(!p.is_locked("other.example", None));

        assert!(!p.toggle_channel("film.example"));
        assert!(!p.is_locked("film.example", Some("Movies")));
    }

    #[test]
    fn too_many_wrong_pins_pause_entering() {
        let mut a = Attempts::default();
        for i in 1..MAX_FAILURES {
            assert!(!a.failed(f64::from(i)));
            assert_eq!(a.paused_for(f64::from(i)), None);
        }
        assert!(a.failed(10.0));
        assert_eq!(a.paused_for(10.0), Some(PAUSE_SECS));
        assert_eq!(a.paused_for(10.0 + PAUSE_SECS), None);
        // A right PIN forgets earlier mistakes.
        a.failed(50.0);
        a.succeeded();
        for _ in 1..MAX_FAILURES {
            assert!(!a.failed(60.0));
        }
    }
}
