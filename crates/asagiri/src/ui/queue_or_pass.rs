//! Scripts for the page while its WebView reloads (mac.rs and gtk.rs): held
//! until `"ready"`, the oldest dropped beyond a bound. Proved for every queue
//! by proofs/asagiri-ui-queue-or-pass.rs.

/// Maximum scripts queued while a WebView reloads before `"ready"` arrives.
pub(super) const MAX_QUEUED: usize = 64;

/// Queues `js` when the page is mid-reload (`slot` is `Some`), or returns it
/// for immediate evaluation when the page is live (`slot` is `None`).
pub(super) fn queue_or_pass(slot: &mut Option<std::collections::VecDeque<String>>, js: String) -> Option<String> {
    let Some(queued) = slot.as_mut() else {
        return Some(js);
    };
    if queued.len() >= MAX_QUEUED {
        queued.pop_front();
    }
    queued.push_back(js);
    None
}
