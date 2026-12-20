//! Whether an integration may run a tool now, from its permissions as just
//! read: nothing runs while the integration is disabled, and a tool that
//! changes a container (start, stop, restart) runs only when container
//! changes are allowed too.

/// Why a tool call is refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Denied {
    Disabled,
    ChangesDisabled,
}

pub(super) fn permission_gate(enabled: bool, allow_container_changes: bool, is_change: bool) -> Result<(), Denied> {
    if !enabled {
        return Err(Denied::Disabled);
    }
    if is_change && !allow_container_changes {
        return Err(Denied::ChangesDisabled);
    }
    Ok(())
}
