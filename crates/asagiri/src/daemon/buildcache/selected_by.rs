//! Whether a prune takes a build cache record.

/// Whether a record, `in_use` by a build or not and `shared` with other
/// records or not, is selected by a prune with the request's `all` and the
/// `inuse`, `parent`, `shared` (`want_shared`) and `private` (`want_private`)
/// filters; `matches` is whether its type, id, description and age filters
/// hold. A record in use is never taken, nor a shared one without `all`; an
/// `inuse` or `parent` filter takes nothing (a record in use is never pruned,
/// and none of these records has a parent).
// The prover sees the record and the selection as plain flags.
#[allow(clippy::too_many_arguments)]
pub(super) fn selected_by(in_use: bool, shared: bool, all: bool, inuse: bool, parent: bool, want_shared: bool, want_private: bool, matches: bool) -> bool {
    if in_use || inuse || parent || (!all && shared) {
        return false;
    }
    (!want_shared || shared) && (!want_private || !shared) && matches
}
