use vstd::prelude::*;

verus! {

/// No group-write (0o020) and no other-write (0o002) bit, each on its own.
mod bits {
    use vstd::prelude::*;

    verus! {

    pub broadcast proof fn lemma_no_foreign_write(mode: u32)
        ensures
            #[trigger] (mode & 0o022u32) == 0u32 <==> ((mode & 0o020u32) == 0u32 && (mode & 0o002u32) == 0u32),
    {
        assert(((mode & 0o022u32) == 0u32) <==> ((mode & 0o020u32) == 0u32 && (mode & 0o002u32) == 0u32)) by (bit_vector);
    }

    }
}

broadcast use bits::lemma_no_foreign_write;

/// What the installer may copy as root.
spec fn may_install(is_file: bool, mode: u32, uid: u32, euid: u32, readonly_fuse: bool) -> bool {
    is_file
        && (mode & 0o020u32) == 0u32
        && (mode & 0o002u32) == 0u32
        && (mode & 0o100u32) != 0u32
        && (readonly_fuse || uid == euid)
}

fn trusted_engine_input(is_file: bool, mode: u32, uid: u32, euid: u32, readonly_fuse: bool) -> (result: bool)
    ensures
        result == may_install(is_file, mode, uid, euid, readonly_fuse),
        !is_file ==> !result,
        (mode & 0o020u32) != 0u32 ==> !result,
        (mode & 0o002u32) != 0u32 ==> !result,
        (mode & 0o100u32) == 0u32 ==> !result,
        !readonly_fuse && uid != euid ==> !result,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let owned = trusted_engine_input(true, 0o755, 1000, 1000, false);
    assert(owned) by { assert((0o755u32 & 0o020u32) == 0u32 && (0o755u32 & 0o002u32) == 0u32 && (0o755u32 & 0o100u32) != 0u32) by (bit_vector); }
    let setid = trusted_engine_input(true, 0o6755, 0, 0, false);
    assert(setid) by { assert((0o6755u32 & 0o020u32) == 0u32 && (0o6755u32 & 0o002u32) == 0u32 && (0o6755u32 & 0o100u32) != 0u32) by (bit_vector); }
    let owner_only = trusted_engine_input(true, 0o100, 0, 0, false);
    assert(owner_only) by { assert((0o100u32 & 0o020u32) == 0u32 && (0o100u32 & 0o002u32) == 0u32 && (0o100u32 & 0o100u32) != 0u32) by (bit_vector); }
    let fuse = trusted_engine_input(true, 0o755, 1234, 0, true);
    assert(fuse) by { assert((0o755u32 & 0o020u32) == 0u32 && (0o755u32 & 0o002u32) == 0u32 && (0o755u32 & 0o100u32) != 0u32) by (bit_vector); }
    let foreign = trusted_engine_input(true, 0o755, 1234, 0, false);
    assert(!foreign);
    let world = trusted_engine_input(true, 0o757, 0, 0, false);
    assert(!world) by { assert((0o757u32 & 0o002u32) != 0u32) by (bit_vector); }
    let group = trusted_engine_input(true, 0o775, 0, 0, true);
    assert(!group) by { assert((0o775u32 & 0o020u32) != 0u32) by (bit_vector); }
    let not_exec = trusted_engine_input(true, 0o655, 0, 0, false);
    assert(!not_exec) by { assert((0o655u32 & 0o100u32) == 0u32) by (bit_vector); }
    let directory = trusted_engine_input(false, 0o755, 0, 0, true);
    assert(!directory);
}

}
