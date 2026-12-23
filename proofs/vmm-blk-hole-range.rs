use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

spec fn round_down(x: int) -> int {
    x - x % 4096
}

spec fn round_up(x: int) -> int {
    if x % 4096 == 0 { x } else { x - x % 4096 + 4096 }
}

// The whole 4096-byte blocks inside [off, off + len), cut at the last block an
// off_t can address (i64::MAX rounded down to a block).
spec fn hole(off: int, len: int) -> Option<(u64, u64)> {
    let limit = 0x7FFF_FFFF_FFFF_F000int;
    if off > limit {
        None
    } else {
        let start = round_up(off);
        let end = round_down(if off + len > limit { limit } else { off + len });
        if end > start { Some((start as u64, (end - start) as u64)) } else { None }
    }
}

proof fn lemma_mask()
    ensures forall|x: u64| #[trigger] (x & !4095u64) == x - x % 4096,
{
    assert(forall|x: u64| #[trigger] (x & !4095u64) == x - x % 4096) by (bit_vector);
}

fn hole_range(byte_off: u64, byte_len: u64) -> (result: Option<(u64, u64)>)
    ensures
        result == hole(byte_off as int, byte_len as int),
        match result {
            Some((start, len)) => start % 4096 == 0 && len % 4096 == 0 && len > 0,
            None => true,
        },
        match result {
            Some((start, len)) => byte_off <= start && start + len <= byte_off + byte_len,
            None => true,
        },
        match result {
            Some((start, len)) => start + len <= i64::MAX,
            None => true,
        },
{
/* EXECUTABLE_BODY */
}

fn main() {
    let aligned = hole_range(4096, 8192);
    assert(aligned == Some((4096u64, 8192u64)));
    let inner = hole_range(512, 8192);
    assert(inner == Some((4096u64, 4096u64)));
    let too_small = hole_range(512, 4096);
    assert(too_small == None::<(u64, u64)>);
    let empty = hole_range(0, 0);
    assert(empty == None::<(u64, u64)>);
    let one_block = hole_range(0, 4096);
    assert(one_block == Some((0u64, 4096u64)));
    let unbounded = hole_range(0, u64::MAX);
    assert(unbounded == Some((0u64, 0x7FFF_FFFF_FFFF_F000u64)));
    let last_sector = hole_range(0xFFFF_FFFF_FFFF_FE00, 512);
    assert(last_sector == None::<(u64, u64)>);
    let at_limit = hole_range(0x7FFF_FFFF_FFFF_E000, u64::MAX);
    assert(at_limit == Some((0x7FFF_FFFF_FFFF_E000u64, 4096u64)));
    let past_limit = hole_range(0x7FFF_FFFF_FFFF_F001, 4096);
    assert(past_limit == None::<(u64, u64)>);
}

}
