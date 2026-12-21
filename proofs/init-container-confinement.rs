use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

fn confinement(flags: u32, caps: u64, default_caps: u64) -> (result: Confinement)
    ensures
        // run_flags::PRIVILEGED is bit 6.
        result.privileged == (flags & 64 != 0),
        // The seccomp filter is off exactly when PRIVILEGED (bit 6) or
        // NO_SECCOMP (bit 7) is set.
        result.seccomp == (flags & 64 == 0 && flags & 128 == 0),
        result.seccomp ==> !result.privileged,
        // run_flags::NO_NEW_PRIVS is bit 8.
        result.no_new_privs == (flags & 256 != 0),
        // Docker's default set for a zero mask; any other mask unchanged.
        caps == 0 ==> result.caps == default_caps,
        caps != 0 ==> result.caps == caps,
{
/* EXECUTABLE_BODY */
}

fn main() {
    // A plain container with Docker's default set (0xa80425fb).
    assert(0u32 & 64 == 0 && 0u32 & 128 == 0 && 0u32 & 256 == 0) by (bit_vector);
    assert(64u32 & 64 != 0 && 64u32 & 256 == 0) by (bit_vector);
    assert(128u32 & 64 == 0 && 128u32 & 128 != 0 && 128u32 & 256 == 0) by (bit_vector);
    let plain = confinement(0, 0, 0xa804_25fb);
    assert(plain.seccomp && !plain.privileged && !plain.no_new_privs && plain.caps == 0xa804_25fbu64);
    // --privileged: no filter, every capability the daemon sent.
    let all = 0x1ff_ffff_ffffu64;
    let privileged = confinement(64, all, 0xa804_25fb);
    assert(privileged.privileged && !privileged.seccomp && privileged.caps == all);
    // --security-opt seccomp=unconfined.
    let unconfined = confinement(128, 1, 0xa804_25fb);
    assert(!unconfined.privileged && !unconfined.seccomp && unconfined.caps == 1u64);
    // --security-opt no-new-privileges with other flags set.
    let nnp = confinement(256 | 1 | 1024, 0, 7);
    assert(nnp.no_new_privs && nnp.seccomp && !nnp.privileged && nnp.caps == 7u64) by {
        assert((256u32 | 1u32 | 1024u32) & 256 != 0 && (256u32 | 1u32 | 1024u32) & 64 == 0 && (256u32 | 1u32 | 1024u32) & 128 == 0) by (bit_vector);
    }
    let every = confinement(u32::MAX, u64::MAX, 0);
    assert(every.privileged && !every.seccomp && every.no_new_privs && every.caps == u64::MAX) by {
        assert(0xffff_ffffu32 & 64 != 0 && 0xffff_ffffu32 & 256 != 0) by (bit_vector);
    }
}

}
