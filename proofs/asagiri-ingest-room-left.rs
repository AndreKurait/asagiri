use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// What must stay free after the write, saturating at u64::MAX.
spec fn needed(more: u64) -> int {
    if more as int + FREE_FLOOR as int > u64::MAX as int { u64::MAX as int } else { more as int + FREE_FLOOR as int }
}

// The floor is 1 GiB, as room_for's message says.
proof fn free_floor_is_one_gib()
    ensures FREE_FLOOR == 1073741824,
{
    assert(1u64 << 30u64 == 1073741824u64) by (bit_vector);
}

fn room_left(free: Option<u64>, more: u64) -> (result: bool)
    ensures
        free == None::<u64> ==> result,
        forall|f: u64| free == Some(f) ==> (result <==> f as int >= needed(more)),
        forall|f: u64| free == Some(f) && more as int + FREE_FLOOR as int <= u64::MAX as int ==> (result <==> f as int >= more as int + FREE_FLOOR as int),
        forall|f: u64| free == Some(f) && f < u64::MAX ==> (result <==> f as int >= more as int + FREE_FLOOR as int),
{
/* EXECUTABLE_BODY */
}

fn main() {
    proof { free_floor_is_one_gib(); }
    let r = room_left(None, u64::MAX);
    assert(r);
    let r = room_left(Some(1073741824), 0);
    assert(r);
    let r = room_left(Some(1073741823), 0);
    assert(!r);
    let r = room_left(Some(1073741824 + 10), 10);
    assert(r);
    let r = room_left(Some(1073741824 + 9), 10);
    assert(!r);
    let r = room_left(Some(u64::MAX - 1), u64::MAX);
    assert(!r);
    let r = room_left(Some(0), 0);
    assert(!r);
}

}
