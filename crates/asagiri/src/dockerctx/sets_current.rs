//! Whether the Windows repair sets docker's `currentContext` (`cur`, as
//! read and trimmed) to Asagiri's own (`ours`). Only `asagiri setup` may:
//! with `force_use`, or with `set_current_if_empty` when `cur` names a
//! context that is gone (an invalid name, no meta.json, or Docker Desktop's
//! `desktop-linux` with Docker Desktop removed) or is empty while Docker
//! Desktop is not installed. Neither flag (the repair at every start) never
//! changes it, and it is never set when it already is ours. `meta_exists` is
//! asked only for a valid name other than empty, `default` and ours.
//! Proved for every input by proofs/asagiri-dockerctx-sets-current.rs.

pub(super) fn sets_current(force_use: bool, set_current_if_empty: bool, cur: &str, ours: &str, desktop_installed: bool, name_valid: bool, meta_exists: impl FnOnce() -> bool) -> bool {
    let dangling = !cur.is_empty()
        && cur != "default"
        && cur != ours
        && (!name_valid || !meta_exists() || (cur == "desktop-linux" && !desktop_installed));
    let want_ours = force_use || (set_current_if_empty && (dangling || (cur.is_empty() && !desktop_installed)));
    want_ours && cur != ours
}
