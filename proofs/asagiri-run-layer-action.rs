use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

fn layer_action<E>(verified_done: bool, guest_has: impl FnOnce() -> Result<bool, E>, host_blob_is_file: impl FnOnce() -> bool) -> (result: Result<LayerAction, E>)
    requires
        // The guest may be asked only about a verified layer, and the host
        // blob only after the guest said it has that layer.
        verified_done ==> guest_has.requires(()),
        verified_done && guest_has.ensures((), Ok::<bool, E>(true)) ==> host_blob_is_file.requires(()),
    ensures
        // A layer the host has not verified as done is always sent.
        !verified_done ==> result == Ok::<LayerAction, E>(LayerAction::Send),
        // A layer is left unsent only when it is verified and the guest has it.
        (result == Ok::<LayerAction, E>(LayerAction::RecordUnpacked) || result == Ok::<LayerAction, E>(LayerAction::Skip))
            ==> verified_done && guest_has.ensures((), Ok::<bool, E>(true)),
        // A verified layer is sent only when the guest lacks it.
        verified_done && result == Ok::<LayerAction, E>(LayerAction::Send) ==> guest_has.ensures((), Ok::<bool, E>(false)),
        // An unsent layer is recorded exactly when the host blob is a file.
        result == Ok::<LayerAction, E>(LayerAction::RecordUnpacked) ==> host_blob_is_file.ensures((), true),
        result == Ok::<LayerAction, E>(LayerAction::Skip) ==> host_blob_is_file.ensures((), false),
        // The full decision for a verified layer, from what the two questions answered.
        verified_done ==> exists|g: Result<bool, E>| #[trigger] guest_has.ensures((), g) && match g {
            Err(e) => result == Err::<LayerAction, E>(e),
            Ok(false) => result == Ok::<LayerAction, E>(LayerAction::Send),
            Ok(true) => exists|h: bool| #[trigger] host_blob_is_file.ensures((), h)
                && result == Ok::<LayerAction, E>(if h { LayerAction::RecordUnpacked } else { LayerAction::Skip }),
        },
        // An error is the guest query's own error, for a verified layer only.
        match result {
            Err(e) => verified_done && guest_has.ensures((), Err::<bool, E>(e)),
            Ok(_) => true,
        },
{
/* EXECUTABLE_BODY */
}

fn main() {
    // Not verified as done: neither question can be asked, the layer is sent.
    let unverified = layer_action(false, || -> (r: Result<bool, u8>) requires false { Ok(true) }, || -> (r: bool) requires false { true });
    assert(unverified == Ok::<LayerAction, u8>(LayerAction::Send));
    // Verified and missing in the guest: sent, the host blob is not asked.
    let missing = layer_action(true, || -> (r: Result<bool, u8>) ensures r == Ok::<bool, u8>(false) { Ok(false) }, || -> (r: bool) requires false { true });
    assert(missing == Ok::<LayerAction, u8>(LayerAction::Send));
    // Verified, present, host blob still a file: recorded.
    let recorded = layer_action(true, || -> (r: Result<bool, u8>) ensures r == Ok::<bool, u8>(true) { Ok(true) }, || -> (r: bool) ensures r { true });
    assert(recorded == Ok::<LayerAction, u8>(LayerAction::RecordUnpacked));
    // Verified, present, no host blob: skipped.
    let skipped = layer_action(true, || -> (r: Result<bool, u8>) ensures r == Ok::<bool, u8>(true) { Ok(true) }, || -> (r: bool) ensures !r { false });
    assert(skipped == Ok::<LayerAction, u8>(LayerAction::Skip));
    // The guest query fails: its error is returned, the host blob is not asked.
    let failed = layer_action(true, || -> (r: Result<bool, u8>) ensures r == Err::<bool, u8>(7) { Err(7) }, || -> (r: bool) requires false { true });
    assert(failed == Err::<LayerAction, u8>(7));
}

}
