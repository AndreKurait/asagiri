//! Whether the WebView may reload once more after its renderer ended
//! (ReloadGuard): the times of the reloads allowed before, in nanoseconds
//! from the Unix epoch, keep only those at or before `now` and less than
//! `window` old (a time ahead of `now`, from a clock that moved back, is
//! dropped); with `max` of them left the reload is refused, otherwise `now`
//! is recorded and it is allowed.

pub(super) fn allow_reload(recent: &mut Vec<i128>, now: i128, window: i128, max: usize) -> bool {
    let mut kept = Vec::new();
    let mut index = 0usize;
    while index < recent.len() {
        let at = recent[index];
        // An age that does not fit in i128 is past every window as well.
        let live = match now.checked_sub(at) {
            Some(age) => (0..window).contains(&age),
            None => false,
        };
        if live {
            kept.push(at);
        }
        index += 1;
    }
    *recent = kept;
    if recent.len() >= max {
        return false;
    }
    recent.push(now);
    true
}
