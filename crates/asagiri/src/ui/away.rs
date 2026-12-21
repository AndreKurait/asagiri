//! Opening the window after two weeks away. Someone who hasn't had Asagiri's
//! window on screen for 14 days or more is on an old version, and tends to
//! pass over the corner card that offers a newer one. For them the
//! automatic check says how many days they were away (`"away"` on its
//! update event), and the page downloads the release by itself and opens
//! on an "update first" screen; the restart still waits for a press. The
//! Mac (ui/mod.rs) and Windows (asagiri-win's update.rs, which includes this
//! file) use it the same way. Linux's window comes from a package and never
//! updates itself, so it never asks.
//!
//! `lastSeen` in ui.json is when the window was last on screen, in
//! milliseconds since the epoch, written by the app (never by the page)
//! when the window comes on screen and at each automatic check while it
//! is. Coming on screen writes over the value the check that follows needs,
//! so the value from before is kept here for that check ([`shown`], [`since`]).

use std::sync::{Mutex, PoisonError};

// The paths are spelled out: asagiri-win includes this file with #[path],
// and its children are then looked for beside it, not in away/.
#[path = "away/days.rs"]
mod days;
#[path = "away/pick.rs"]
mod pick;

pub use days::days;
use pick::pick;

/// The `lastSeen` saved before the window last came on screen, and when it did.
static SHOWN: Mutex<Option<(Option<u64>, u64)>> = Mutex::new(None);

/// The window came on screen at `now_ms`, and `before` is the `lastSeen`
/// about to be written over: kept for the check that follows. Whether the
/// person was away.
pub fn shown(before: Option<u64>, now_ms: u64) -> bool {
    *SHOWN.lock().unwrap_or_else(PoisonError::into_inner) = Some((before, now_ms));
    days(before, now_ms).is_some()
}

/// The `lastSeen` an automatic check counts from: the one saved, unless the
/// window came on screen just before it, which wrote over it; then the one
/// from before that. A showing counts for one check.
pub fn since(saved: Option<u64>, now_ms: u64) -> Option<u64> {
    let shown = SHOWN.lock().unwrap_or_else(PoisonError::into_inner).take();
    pick(saved, shown, now_ms)
}

/// Whether ui.json holds nothing the person saved in the window: only
/// `lastSeen`, which the app writes each time the window comes on screen,
/// and `updateAway`, which `asagiri update --when-away` can save before the
/// window ever opened. Until something else is saved, the next start is
/// still the first one (the language step), as it was when no file existed.
pub fn untouched(saved: &[u8]) -> bool {
    serde_json::from_slice::<serde_json::Value>(saved).ok().and_then(|v| v.as_object().map(|o| o.keys().all(|k| k == "updateAway" || k == "lastSeen"))).unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::days::DAY_MS;
    use super::*;

    const T: u64 = 1_800_000_000_000;

    #[test]
    fn a_showing_counts_for_one_check() {
        // The only test that touches SHOWN.
        assert!(shown(Some(T - 15 * DAY_MS), T), "fifteen days away");
        assert_eq!(since(Some(T), T + 1_000), Some(T - 15 * DAY_MS));
        assert_eq!(since(Some(T), T + 2_000), Some(T), "taken by the first check");
        assert!(!shown(Some(T - 13 * DAY_MS), T), "thirteen days away");
        assert!(!shown(Some(T - DAY_MS), T), "a day away");
        assert!(!shown(None, T), "never seen");
        let _ = since(None, T);
    }

    #[test]
    fn a_file_with_nothing_the_person_saved_is_still_a_first_start() {
        assert!(untouched(br#"{"updateAway":false}"#), "asagiri update --when-away, before the window ever opened");
        assert!(untouched(br#"{"updateAway":true}"#));
        assert!(untouched(b"{}"));
        // The window came on screen and was quit before anything was picked:
        // the language step still comes back, as when no file was written.
        assert!(untouched(br#"{"lastSeen":1800000000000}"#));
        assert!(untouched(br#"{"updateAway":false,"lastSeen":1}"#));
        assert!(!untouched(br#"{"lastSeen":1,"langAsked":true}"#), "the language step was answered");
        assert!(!untouched(br#"{"theme":"dark","stopOnQuit":false}"#), "the window saved a setting");
        assert!(!untouched(b"not json"), "unreadable: as before, a file that exists is not a first start");
        assert!(!untouched(b"[]"));
    }
}
