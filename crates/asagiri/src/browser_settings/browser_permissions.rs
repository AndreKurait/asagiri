//! What the browser may do, from the stored settings: nothing without a
//! password hash, and container changes only while the browser is enabled.
//! Returns (enabled, allow_container_changes).

pub(super) fn browser_permissions(enabled: bool, allow_container_changes: bool, password_configured: bool) -> (bool, bool) {
    (enabled && password_configured, enabled && allow_container_changes && password_configured)
}
