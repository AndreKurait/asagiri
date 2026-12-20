use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// The owner may be trusted: this process's effective uid, or root when root is allowed.
spec fn trusted_owner(uid: u32, euid: u32, allow_root: bool) -> bool {
    uid == euid || (allow_root && uid == 0)
}

// Someone may execute it: the owner, the group or others.
spec fn executable(mode: u32) -> bool {
    (mode & 0o100) != 0 || (mode & 0o010) != 0 || (mode & 0o001) != 0
}

// Someone other than the owner may change it.
spec fn writable_by_others(mode: u32) -> bool {
    (mode & 0o020) != 0 || (mode & 0o002) != 0
}

spec fn trusted(link_is_symlink: bool, link_uid: u32, is_file: bool, mode: u32, uid: u32, euid: u32, allow_root: bool) -> bool {
    (!link_is_symlink || trusted_owner(link_uid, euid, allow_root)) && is_file && executable(mode)
        && !writable_by_others(mode) && trusted_owner(uid, euid, allow_root)
}

proof fn mode_bits(mode: u32)
    ensures
        ((mode & 0o111) != 0) == ((mode & 0o100) != 0 || (mode & 0o010) != 0 || (mode & 0o001) != 0),
        ((mode & 0o022) == 0) == ((mode & 0o020) == 0 && (mode & 0o002) == 0),
{
    assert(((mode & 0o111) != 0) == ((mode & 0o100) != 0 || (mode & 0o010) != 0 || (mode & 0o001) != 0)) by (bit_vector);
    assert(((mode & 0o022) == 0) == ((mode & 0o020) == 0 && (mode & 0o002) == 0)) by (bit_vector);
}

fn trusted_binary_metadata(link_is_symlink: bool, link_uid: u32, is_file: bool, mode: u32, uid: u32, euid: u32, allow_root: bool) -> (result: bool)
    ensures
        result == trusted(link_is_symlink, link_uid, is_file, mode, uid, euid, allow_root),
        result ==> !writable_by_others(mode),
        result ==> is_file && executable(mode),
        result && uid == 0 && euid != 0 ==> allow_root,
        result && link_is_symlink && link_uid == 0 && euid != 0 ==> allow_root,
{
/* EXECUTABLE_BODY */
}

fn main() {
    proof {
        mode_bits(0o100755u32);
        mode_bits(0o755u32);
        mode_bits(0o601u32);
        mode_bits(0o775u32);
        mode_bits(0o757u32);
        mode_bits(0o644u32);
        assert((0o100755u32 & 0o111) != 0 && (0o100755u32 & 0o022) == 0) by (bit_vector);
        assert((0o755u32 & 0o111) != 0 && (0o755u32 & 0o022) == 0) by (bit_vector);
        assert((0o601u32 & 0o111) != 0 && (0o601u32 & 0o022) == 0) by (bit_vector);
        assert((0o775u32 & 0o020) != 0) by (bit_vector);
        assert((0o757u32 & 0o002) != 0) by (bit_vector);
        assert((0o644u32 & 0o111) == 0) by (bit_vector);
    }
    // A user's own 0o755 file, directly and through the user's own link.
    let r = trusted_binary_metadata(false, 501, true, 0o100755, 501, 501, false);
    assert(r);
    let r = trusted_binary_metadata(true, 501, true, 0o755, 501, 501, false);
    assert(r);
    // Execute for others only still counts as executable.
    let r = trusted_binary_metadata(false, 501, true, 0o601, 501, 501, false);
    assert(r);
    // Group- or world-writable: never, not even for root's files with root allowed.
    let r = trusted_binary_metadata(false, 501, true, 0o775, 501, 501, false);
    assert(!r);
    let r = trusted_binary_metadata(false, 0, true, 0o757, 0, 0, true);
    assert(!r);
    // Not executable, or not a regular file.
    let r = trusted_binary_metadata(false, 501, true, 0o644, 501, 501, false);
    assert(!r);
    let r = trusted_binary_metadata(false, 501, false, 0o755, 501, 501, false);
    assert(!r);
    // A root-owned /usr/bin binary as the root daemon, and as a user only when allowed.
    let r = trusted_binary_metadata(false, 0, true, 0o755, 0, 0, false);
    assert(r);
    let r = trusted_binary_metadata(false, 0, true, 0o755, 0, 501, true);
    assert(r);
    let r = trusted_binary_metadata(false, 0, true, 0o755, 0, 501, false);
    assert(!r);
    // Someone else's file or link.
    let r = trusted_binary_metadata(false, 502, true, 0o755, 502, 501, true);
    assert(!r);
    let r = trusted_binary_metadata(true, 502, true, 0o755, 501, 501, true);
    assert(!r);
    let r = trusted_binary_metadata(true, 0, true, 0o755, 501, 501, false);
    assert(!r);
    // A root-owned link (homebrew) to the user's file, root allowed.
    let r = trusted_binary_metadata(true, 0, true, 0o755, 501, 501, true);
    assert(r);
    // Another user's link is ignored when the path is not a link.
    let r = trusted_binary_metadata(false, 502, true, 0o755, 501, 501, false);
    assert(r);
}

}
