use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

/// ::1, written out so the contract does not lean on the item it checks.
spec fn is_loopback6(dst: [u8; 16]) -> bool {
    dst@ =~= seq![0u8, 0u8, 0u8, 0u8, 0u8, 0u8, 0u8, 0u8, 0u8, 0u8, 0u8, 0u8, 0u8, 0u8, 0u8, 1u8]
}

fn redirected_from6(dst: [u8; 16], dst_port: u16, relay_port: u16) -> (result: bool)
    ensures
        result == (is_loopback6(dst) && dst_port != relay_port),
        dst_port == relay_port ==> !result,
        !is_loopback6(dst) ==> !result,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let relay: u16 = 1026;
    let lo6: [u8; 16] = [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1];
    let published = redirected_from6(lo6, 5999, relay);
    assert(published);
    let direct = redirected_from6(lo6, relay, relay);
    assert(!direct);
    let unspecified = redirected_from6([0; 16], 5999, relay);
    assert(!unspecified);
    let two: [u8; 16] = [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 2];
    let other = redirected_from6(two, 5999, relay);
    assert(!other);
    let mapped: [u8; 16] = [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0xff, 0xff, 127, 0, 0, 1];
    let v4_mapped = redirected_from6(mapped, 5999, relay);
    assert(!v4_mapped);
    let ula: [u8; 16] = [0xfd, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 1];
    let unique_local = redirected_from6(ula, 5999, relay);
    assert(!unique_local);
    let link: [u8; 16] = [0xfe, 0x80, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1];
    let link_local = redirected_from6(link, 5999, relay);
    assert(!link_local);
}

}
