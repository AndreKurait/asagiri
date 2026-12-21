use vstd::prelude::*;

verus! {

// The permission bits of a mode (setuid, setgid, sticky and rwx for all),
// without the file-type bits above them.
spec fn permissions(mode: u32) -> int {
    mode as int % 4096
}

mod lemmas {
    use vstd::prelude::*;

    // The production mask is the permission bits, for every mode.
    pub broadcast proof fn mask_is_permissions(mode: u32)
        ensures
            #[trigger] (mode & 0o7777u32) == mode % 4096,
    {
        assert((mode & 0o7777u32) == mode % 4096) by (bit_vector);
    }
}

broadcast use lemmas::mask_is_permissions;

fn marker_untouched(is_file: bool, len: u64, mode: u32, uid: u32, gid: u32) -> (result: bool)
    ensures
        result ==> is_file,
        result ==> len == 0,
        result ==> permissions(mode) == 0o755,
        result ==> uid == 0 && gid == 0,
        (is_file && len == 0 && permissions(mode) == 0o755 && uid == 0 && gid == 0) ==> result,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let made = marker_untouched(true, 0, 0o100755, 0, 0);
    assert(made);
    let bare = marker_untouched(true, 0, 0o755, 0, 0);
    assert(bare);
    let not_a_file = marker_untouched(false, 0, 0o120755, 0, 0);
    assert(!not_a_file);
    let written = marker_untouched(true, 1, 0o100755, 0, 0);
    assert(!written);
    let private = marker_untouched(true, 0, 0o100600, 0, 0);
    assert(!private);
    let touched = marker_untouched(true, 0, 0o100644, 0, 0);
    assert(!touched);
    let sticky = marker_untouched(true, 0, 0o101755, 0, 0);
    assert(!sticky);
    let setuid = marker_untouched(true, 0, 0o104755, 0, 0);
    assert(!setuid);
    let setgid = marker_untouched(true, 0, 0o102755, 0, 0);
    assert(!setgid);
    let user = marker_untouched(true, 0, 0o100755, 1000, 0);
    assert(!user);
    let group = marker_untouched(true, 0, 0o100755, 0, 1000);
    assert(!group);
}

}
