use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

spec fn round_up(x: int) -> int {
    if x % 0x20_0000 == 0 { x } else { x - x % 0x20_0000 + 0x20_0000 }
}

// The first 2 MiB boundary at least 2 MiB past the kernel image's end, when
// a u64 holds it.
spec fn placement(kernel_gpa: int, image_size: int) -> Option<u64> {
    let start = round_up(kernel_gpa + image_size + 0x20_0000);
    if start <= u64::MAX { Some(start as u64) } else { None }
}

proof fn lemma_mask()
    ensures forall|x: u64| #[trigger] (x & !0x1F_FFFFu64) == x - x % 0x20_0000,
{
    assert(forall|x: u64| #[trigger] (x & !0x1F_FFFFu64) == x - x % 0x20_0000) by (bit_vector);
}

fn initrd_start(kernel_gpa: u64, image_size: u64) -> (result: Option<u64>)
    ensures
        result == placement(kernel_gpa as int, image_size as int),
        match result {
            Some(start) => kernel_gpa + image_size + 0x20_0000 <= start
                && start < kernel_gpa + image_size + 0x40_0000,
            None => true,
        },
        match result {
            Some(start) => start % 0x20_0000 == 0,
            None => true,
        },
{
/* EXECUTABLE_BODY */
}

fn main() {
    let typical = initrd_start(0x8008_0000, 0x0200_0000);
    assert(typical == Some(0x8240_0000u64));
    let aligned_end = initrd_start(0x8000_0000, 0x0020_0000);
    assert(aligned_end == Some(0x8040_0000u64));
    let corrupt = initrd_start(0x8008_0000, 0xFFFF_FFFF_FFFF_0000);
    assert(corrupt == None::<u64>);
    let last = initrd_start(0, 0xFFFF_FFFF_FFC0_0000);
    assert(last == Some(0xFFFF_FFFF_FFE0_0000u64));
    let one_more = initrd_start(0, 0xFFFF_FFFF_FFC0_0001);
    assert(one_more == None::<u64>);
    let top = initrd_start(u64::MAX, u64::MAX);
    assert(top == None::<u64>);
}

}
