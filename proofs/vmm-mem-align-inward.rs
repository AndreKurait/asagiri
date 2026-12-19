use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

spec fn round_down(x: int) -> int {
    x - x % 16384
}

spec fn round_up(x: int) -> int {
    if x % 16384 == 0 { x } else { x - x % 16384 + 16384 }
}

// The whole 16 KiB host pages inside [off, off + len): their start and total
// length, or None when the range leaves the address space or holds no whole page.
spec fn inward(off: int, len: int) -> Option<(usize, usize)> {
    if off + len > usize::MAX {
        None
    } else {
        let start = round_up(off);
        let end = round_down(off + len);
        if end > start { Some((start as usize, (end - start) as usize)) } else { None }
    }
}

proof fn lemma_mask()
    ensures forall|x: usize| #[trigger] (x & !16383usize) == x - x % 16384,
{
    assert(forall|x: usize| #[trigger] (x & !16383usize) == x - x % 16384) by (bit_vector);
}

// When rounding off up to a page would leave the address space, every page
// boundary at or below off + len lies below off.
proof fn lemma_top(off: usize, len: usize)
    requires
        off as int + len as int <= usize::MAX,
        off as int + 16383 > usize::MAX,
    ensures
        round_down(off + len) < off,
{
    assert(usize::MAX == 0xffff_ffff || usize::MAX == 0xffff_ffff_ffff_ffff);
    let y = off + len;
    assert(y - y % 16384 <= usize::MAX - 16383);
}

fn align_inward(off: usize, len: usize) -> (result: Option<(usize, usize)>)
    ensures
        result == inward(off as int, len as int),
        match result {
            Some((start, length)) => off <= start && start + length <= off + len,
            None => true,
        },
        match result {
            Some((start, length)) => start % 16384 == 0 && length % 16384 == 0 && length >= 16384,
            None => true,
        },
{
/* EXECUTABLE_BODY */
}

fn main() {
    let block = align_inward(0x20_0000, 0x20_0000);
    assert(block == Some((0x20_0000usize, 0x20_0000usize)));
    let inner = align_inward(4096, 32768);
    assert(inner == Some((16384usize, 16384usize)));
    let one_page_unaligned = align_inward(4096, 16384);
    assert(one_page_unaligned == None::<(usize, usize)>);
    let sub_page = align_inward(0, 12288);
    assert(sub_page == None::<(usize, usize)>);
    let exact = align_inward(0, 16384);
    assert(exact == Some((0usize, 16384usize)));
    let empty_unaligned = align_inward(4096, 0);
    assert(empty_unaligned == None::<(usize, usize)>);
    let wraps = align_inward(16384, usize::MAX);
    assert(wraps == None::<(usize, usize)>);
    let top = align_inward(usize::MAX - 100, 100);
    assert(top == None::<(usize, usize)>);
}

}
