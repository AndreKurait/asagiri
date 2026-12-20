use vstd::prelude::*;

verus! {

fn is_privileged(masked_empty: bool, readonly_empty: bool, allow_all_dev: bool, keep: u64, sys_admin: u64, seccomp_open: bool) -> (result: bool)
    ensures
        result ==> masked_empty,
        result ==> readonly_empty,
        result ==> allow_all_dev,
        result ==> keep & sys_admin != 0,
        result ==> seccomp_open,
        masked_empty && readonly_empty && allow_all_dev && keep & sys_admin != 0 && seccomp_open ==> result,
{
/* EXECUTABLE_BODY */
}

fn main() {
    // CAP_SYS_ADMIN is bit 21; every one of the 41 capabilities kept.
    let sys_admin: u64 = 2097152;
    let all: u64 = 2199023255551;
    assert(all & sys_admin != 0) by (bit_vector)
        requires all == 2199023255551u64, sys_admin == 2097152u64;
    let r1 = is_privileged(true, true, true, all, sys_admin, true);
    assert(r1);
    // Each mark alone missing leaves the container unprivileged.
    let r2 = is_privileged(false, true, true, all, sys_admin, true);
    assert(!r2);
    let r3 = is_privileged(true, false, true, all, sys_admin, true);
    assert(!r3);
    let r4 = is_privileged(true, true, false, all, sys_admin, true);
    assert(!r4);
    let r5 = is_privileged(true, true, true, all, sys_admin, false);
    assert(!r5);
    // Every capability but SYS_ADMIN (ctr's default set has 14 of them).
    let without: u64 = 2199021158399;
    assert(without & sys_admin == 0) by (bit_vector)
        requires without == 2199021158399u64, sys_admin == 2097152u64;
    let r6 = is_privileged(true, true, true, without, sys_admin, true);
    assert(!r6);
    // Nothing kept.
    assert(0u64 & sys_admin == 0) by (bit_vector);
    let r7 = is_privileged(true, true, true, 0, sys_admin, true);
    assert(!r7);
}

}
