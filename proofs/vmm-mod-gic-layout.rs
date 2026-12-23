use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// The first multiple of `a` at or above `v`.
spec fn align_up(v: int, a: int) -> int {
    if v % a == 0 { v } else { v + a - v % a }
}

spec fn max(a: int, b: int) -> int {
    if a >= b { a } else { b }
}

// The alignments actually used.
spec fn gicd_align_of(gicd_align: u64) -> int {
    max(gicd_align as int, 1)
}

spec fn gicr_align_of(gicr_align: u64) -> int {
    max(gicr_align as int, 0x1_0000)
}

// The layout in unbounded arithmetic.
spec fn gicd_of(gicd_align: u64) -> int {
    align_up(0x0800_0000, gicd_align_of(gicd_align))
}

spec fn gicr_of(gicd_size: u64, gicd_align: u64, gicr_align: u64) -> int {
    align_up(gicd_of(gicd_align) + gicd_size, gicr_align_of(gicr_align))
}

spec fn virtio_of(gicd_size: u64, gicd_align: u64, gicr_size: u64, gicr_align: u64) -> int {
    align_up(max(gicr_of(gicd_size, gicd_align, gicr_align) + gicr_size, 0x0a00_0000), 0x1_0000)
}

// align_up(v, a) is the least multiple of a that is at least v.
proof fn lemma_align_up(v: int, a: int)
    requires
        v >= 0,
        a >= 1,
    ensures
        align_up(v, a) % a == 0,
        v <= align_up(v, a) < v + a,
{
    assert((v + a - v % a) % a == 0) by (nonlinear_arith)
        requires
            a >= 1,
            v >= 0,
    {
        assert(v == a * (v / a) + v % a) by (nonlinear_arith) requires a >= 1;
        assert(v + a - v % a == a * (v / a + 1)) by (nonlinear_arith) requires v == a * (v / a) + v % a;
        vstd::arithmetic::div_mod::lemma_mod_multiples_basic(v / a + 1, a);
    };
    assert(0 <= v % a < a) by (nonlinear_arith) requires a >= 1, v >= 0;
}

// The three bases are aligned, in order, do not overlap, and are the least such addresses.
proof fn lemma_layout(gicd_size: u64, gicd_align: u64, gicr_size: u64, gicr_align: u64)
    ensures
        gicd_of(gicd_align) % gicd_align_of(gicd_align) == 0,
        0x0800_0000 <= gicd_of(gicd_align) < 0x0800_0000 + gicd_align_of(gicd_align),
        gicr_of(gicd_size, gicd_align, gicr_align) % gicr_align_of(gicr_align) == 0,
        gicd_of(gicd_align) + gicd_size <= gicr_of(gicd_size, gicd_align, gicr_align)
            < gicd_of(gicd_align) + gicd_size + gicr_align_of(gicr_align),
        virtio_of(gicd_size, gicd_align, gicr_size, gicr_align) % 0x1_0000 == 0,
        gicr_of(gicd_size, gicd_align, gicr_align) + gicr_size <= virtio_of(gicd_size, gicd_align, gicr_size, gicr_align),
        0x0a00_0000 <= virtio_of(gicd_size, gicd_align, gicr_size, gicr_align),
{
    lemma_align_up(0x0800_0000, gicd_align_of(gicd_align));
    lemma_align_up(gicd_of(gicd_align) + gicd_size, gicr_align_of(gicr_align));
    lemma_align_up(max(gicr_of(gicd_size, gicd_align, gicr_align) + gicr_size, 0x0a00_0000), 0x1_0000);
}

fn gic_layout(gicd_size: u64, gicd_align: u64, gicr_size: u64, gicr_align: u64, ram_base: u64) -> (result: Option<(u64, u64, u64)>)
    ensures
        // Refused exactly when the seven 0x200-byte slots would not end at or below guest RAM.
        result is Some <==> virtio_of(gicd_size, gicd_align, gicr_size, gicr_align) + 7 * 0x200 <= ram_base,
        // Otherwise the bases are exactly the layout above (see lemma_layout for its properties).
        result matches Some((d, r, v)) ==> d == gicd_of(gicd_align),
        result matches Some((d, r, v)) ==> r == gicr_of(gicd_size, gicd_align, gicr_align),
        result matches Some((d, r, v)) ==> v == virtio_of(gicd_size, gicd_align, gicr_size, gicr_align),
        // In words: in order, without overlap, with the slots below RAM.
        result matches Some((d, r, v)) ==> 0x0800_0000 <= d && d + gicd_size <= r && r + gicr_size <= v
            && 0x0a00_0000 <= v && v + 7 * 0x200 <= ram_base,
{
/* EXECUTABLE_BODY */
}

fn main() {
    // Sizes and alignments of the kind macOS 15 reports.
    assert(virtio_of(0x1_0000, 0x1_0000, 0x100_0000, 0x2_0000) == 0x0a00_0000) by (compute);
    let usual = gic_layout(0x1_0000, 0x1_0000, 0x100_0000, 0x2_0000, 0x8000_0000);
    assert(gicr_of(0x1_0000, 0x1_0000, 0x2_0000) == 0x0802_0000) by (compute);
    assert(gicd_of(0x1_0000) == 0x0800_0000) by (compute);
    match usual {
        Some((d, r, v)) => assert(d == 0x0800_0000 && r == 0x0802_0000 && v == 0x0a00_0000),
        None => assert(false),
    }
    // No alignment requested, and a redistributor region past the virtio floor.
    assert(virtio_of(0x1234, 0, 0x2_0000_0001, 0) == 0x2_0802_0000) by (compute);
    let unaligned = gic_layout(0x1234, 0, 0x2_0000_0001, 0, 0x8000_0000_0000);
    assert(gicr_of(0x1234, 0, 0) == 0x0801_0000) by (compute);
    assert(gicd_of(0) == 0x0800_0000) by (compute);
    match unaligned {
        Some((d, r, v)) => assert(d == 0x0800_0000 && r == 0x0801_0000 && v == 0x2_0802_0000),
        None => assert(false),
    }
    // A distributor alignment that rounds the floor up.
    assert(gicd_of(0x0300_0000) == 0x0900_0000) by (compute);
    assert(gicr_of(0x1_0000, 0x0300_0000, 0x1_0000) == 0x0901_0000) by (compute);
    assert(virtio_of(0x1_0000, 0x0300_0000, 0x1_0000, 0x1_0000) == 0x0a00_0000) by (compute);
    let rounded = gic_layout(0x1_0000, 0x0300_0000, 0x1_0000, 0x1_0000, 0x8000_0000);
    match rounded {
        Some((d, r, v)) => assert(d == 0x0900_0000 && r == 0x0901_0000 && v == 0x0a00_0000),
        None => assert(false),
    }
    // The slots may end exactly at RAM, not one byte into it.
    let exact = gic_layout(0x1_0000, 0x1_0000, 0x100_0000, 0x2_0000, 0x0a00_0e00);
    assert(exact is Some);
    let into_ram = gic_layout(0x1_0000, 0x1_0000, 0x100_0000, 0x2_0000, 0x0a00_0dff);
    assert(into_ram is None);
    // Sizes that would pass u64::MAX.
    let wraps = gic_layout(u64::MAX, 0x1_0000, 0, 0x1_0000, u64::MAX);
    assert(wraps is None);
    assert(virtio_of(0, u64::MAX, 0, u64::MAX) == 0x1_0000_0000_0000_0000) by (compute);
    let huge_align = gic_layout(0, u64::MAX, 0, u64::MAX, u64::MAX);
    assert(huge_align is None);
}

}
