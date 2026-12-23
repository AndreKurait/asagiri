//! The state to show for a request that got no answer: "stopped" when the
//! engine refused or is not there; when it was only slow (`timed_out`: a
//! loaded engine, or one the bridge is starting), nothing, so the last state
//! stays, or "booting" if none was `shown` yet.

pub(super) fn unanswered_state(timed_out: bool, shown: bool) -> Option<&'static str> {
    if timed_out && shown {
        None
    } else if timed_out {
        Some("booting")
    } else {
        Some("stopped")
    }
}
