use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// The mode bits that grant write access to the group (0o020) and to others (0o002).
spec fn group_write(mode: u32) -> bool {
    mode & 0o020u32 != 0
}

spec fn other_write(mode: u32) -> bool {
    mode & 0o002u32 != 0
}

// A path owned by root:root and trusted for root may be group-writable.
spec fn root_group(trust_uid: u32, gid: u32) -> bool {
    trust_uid == 0 && gid == 0
}

// Either write bit is set exactly when mode & 0o022 is nonzero.
proof fn lemma_write_bits(mode: u32)
    ensures
        (mode & 0o022u32 != 0) == (group_write(mode) || other_write(mode)),
{
    assert((mode & 0o022u32 != 0) == ((mode & 0o020u32 != 0) || (mode & 0o002u32 != 0))) by (bit_vector);
}

fn trust_verdict(trust_uid: u32, owner: u32, gid: u32, mode: u32) -> (result: Verdict)
    ensures
        owner != trust_uid ==> result == Verdict::OtherOwner,
        owner == trust_uid && other_write(mode) ==> result == Verdict::Writable,
        owner == trust_uid && group_write(mode) && !root_group(trust_uid, gid) ==> result == Verdict::Writable,
        result == Verdict::Trusted <==> (owner == trust_uid && !other_write(mode)
            && (!group_write(mode) || root_group(trust_uid, gid))),
        result == Verdict::OtherOwner <==> owner != trust_uid,
{
/* EXECUTABLE_BODY */
}

// Any trust uid other than root refuses every path writable by group or others.
proof fn lemma_non_root_refuses_shared_write(trust_uid: u32, owner: u32, gid: u32, mode: u32)
    requires
        trust_uid != 0,
        mode & 0o022u32 != 0,
    ensures
        // the right side of the Trusted clause of trust_verdict is false
        !(owner == trust_uid && !other_write(mode) && (!group_write(mode) || root_group(trust_uid, gid))),
{
    lemma_write_bits(mode);
}

fn main() {
    // /etc/cni as packaged: 0775 root:root, trusted for root.
    let packaged = trust_verdict(0, 0, 0, 0o40775);
    assert(0o40775u32 & 0o002u32 == 0) by (bit_vector);
    assert(packaged == Verdict::Trusted);
    // The same mode with a non-root group: refused.
    let staff = trust_verdict(0, 0, 50, 0o40775);
    assert(0o40775u32 & 0o020u32 != 0) by (bit_vector);
    assert(staff == Verdict::Writable);
    // World-writable root:root: refused.
    let world = trust_verdict(0, 0, 0, 0o777);
    assert(0o777u32 & 0o002u32 != 0) by (bit_vector);
    assert(world == Verdict::Writable);
    // Root-only file: trusted.
    let plain = trust_verdict(0, 0, 0, 0o755);
    assert(0o755u32 & 0o002u32 == 0) by (bit_vector);
    assert(0o755u32 & 0o020u32 == 0) by (bit_vector);
    assert(plain == Verdict::Trusted);
    // Owned by another uid, whatever the mode.
    let other = trust_verdict(0, 1000, 0, 0o700);
    assert(other == Verdict::OtherOwner);
    // A non-root trust uid with gid 0 still refuses group write.
    let tests = trust_verdict(501, 501, 0, 0o770);
    assert(0o770u32 & 0o002u32 == 0) by (bit_vector);
    assert(0o770u32 & 0o020u32 != 0) by (bit_vector);
    assert(tests == Verdict::Writable);
    let tests_ok = trust_verdict(501, 501, 20, 0o700);
    assert(0o700u32 & 0o002u32 == 0) by (bit_vector);
    assert(0o700u32 & 0o020u32 == 0) by (bit_vector);
    assert(tests_ok == Verdict::Trusted);
    let top = trust_verdict(u32::MAX, u32::MAX, u32::MAX, u32::MAX);
    assert(u32::MAX & 0o002u32 != 0) by (bit_vector);
    assert(top == Verdict::Writable);
}

}
