//! The one rule for whether a container runs under SELinux labels, shared by
//! label allocation (`labels_for_in`) and `:z`/`:Z` relabelling
//! (`relabel_active`) so the two can never disagree.

/// Whether a container is confined: the host confines containers, the
/// container did not ask for `label=disable`, and either nothing in its mode
/// (`--privileged`, `--ipc=host`, `--pid=host`) unconfines it or it asked for
/// an explicit process label (`user`, `role`, `type` or `level`; `filetype`
/// alone is no such request).
pub(super) fn confined(host_confines: bool, disabled: bool, unconfined_by_mode: bool, has_process_override: bool) -> bool {
    host_confines && !disabled && (!unconfined_by_mode || has_process_override)
}
