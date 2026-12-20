//! What `ensure_layers_with` does with one image layer: send it to the guest,
//! record a guest copy it already has as unpacked, or leave it alone. The guest
//! is asked only for a layer the host store has verified as done, so an
//! uncommitted `.staging` marker the guest reports can never cause a skip.

/// The decision for one layer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum LayerAction {
    /// Send the layer blob to the guest.
    Send,
    /// The guest has the verified layer and the host blob is still a file:
    /// record it as unpacked so the host copy can be evicted.
    RecordUnpacked,
    /// The guest has the verified layer and there is no host blob to record.
    Skip,
}

pub(super) fn layer_action<E>(verified_done: bool, guest_has: impl FnOnce() -> Result<bool, E>, host_blob_is_file: impl FnOnce() -> bool) -> Result<LayerAction, E> {
    if !verified_done {
        return Ok(LayerAction::Send);
    }
    match guest_has() {
        Err(e) => Err(e),
        Ok(false) => Ok(LayerAction::Send),
        Ok(true) => {
            if host_blob_is_file() {
                Ok(LayerAction::RecordUnpacked)
            } else {
                Ok(LayerAction::Skip)
            }
        }
    }
}
