use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// Docker's default capabilities: CHOWN 0, DAC_OVERRIDE 1, FOWNER 3, FSETID 4,
// KILL 5, SETGID 6, SETUID 7, SETPCAP 8, NET_BIND_SERVICE 10, NET_RAW 13,
// SYS_CHROOT 18, MKNOD 27, AUDIT_WRITE 29, SETFCAP 31.
spec fn keep_caps() -> Seq<u32> {
    seq![0u32, 1, 3, 4, 5, 6, 7, 8, 10, 13, 18, 27, 29, 31]
}

// The mask of the first n capabilities of the list.
spec fn partial(n: nat) -> u64
    decreases n,
{
    if n == 0 {
        0
    } else {
        partial((n - 1) as nat) | (1u64 << keep_caps()[n - 1])
    }
}

// Bit b of a mask.
spec fn has_bit(mask: u64, b: u64) -> bool {
    (mask >> b) & 1 == 1
}

// The whole list gives 0xa80425fb, whose set bits are exactly the list.
proof fn lemma_default_mask()
    ensures
        partial(14) == 0xa804_25fbu64,
        forall|b: u64| #![auto] b < 64 ==> (has_bit(0xa804_25fbu64, b) <==> (b == 0 || b == 1 || b == 3 || b == 4 || b == 5 || b == 6 || b == 7 || b == 8 || b == 10 || b == 13 || b == 18 || b == 27 || b == 29 || b == 31)),
{
    assert(partial(14) == 0xa804_25fbu64) by (compute);
    assert(forall|b: u64| #![auto] b < 64 ==> ((((0xa804_25fbu64 >> b) & 1) == 1) <==> (b == 0 || b == 1 || b == 3 || b == 4 || b == 5 || b == 6 || b == 7 || b == 8 || b == 10 || b == 13 || b == 18 || b == 27 || b == 29 || b == 31))) by (bit_vector);
}

fn default_caps() -> (result: u64)
    ensures
        result == 0xa804_25fbu64,
        result == partial(14),
        forall|b: u64| #![auto] b < 64 ==> (has_bit(result, b) <==> (b == 0 || b == 1 || b == 3 || b == 4 || b == 5 || b == 6 || b == 7 || b == 8 || b == 10 || b == 13 || b == 18 || b == 27 || b == 29 || b == 31)),
{
/* EXECUTABLE_BODY */
}

fn main() {
    let caps = default_caps();
    assert(caps == 0xa804_25fbu64);
}

}
