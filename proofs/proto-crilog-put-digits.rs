use vstd::prelude::*;

verus! {

// v with its last n decimal digits dropped.
spec fn drop_digits(v: nat, n: nat) -> nat
    decreases n,
{
    if n == 0 { v } else { drop_digits(v / 10, (n - 1) as nat) }
}

// The decimal digit of v worth 10^e.
spec fn digit(v: nat, e: nat) -> nat {
    drop_digits(v, e) % 10
}

proof fn lemma_drop_one_more(v: nat, n: nat)
    ensures drop_digits(v, n + 1) == drop_digits(v, n) / 10,
    decreases n,
{
    assert(drop_digits(v, n + 1) == drop_digits(v / 10, n));
    if n > 0 {
        lemma_drop_one_more(v / 10, (n - 1) as nat);
        assert(drop_digits(v, n) == drop_digits(v / 10, (n - 1) as nat));
    } else {
        assert(drop_digits(v / 10, 0) == v / 10);
    }
}

/* EXECUTABLE_ITEMS */

fn put_digits(buf: &mut [u8], pos: usize, mut val: u32, width: usize)
    requires
        pos + width <= old(buf)@.len() <= usize::MAX,
    ensures
        final(buf)@.len() == old(buf)@.len(),
        forall|k: int| 0 <= k < final(buf)@.len() && !(pos <= k < pos + width) ==> #[trigger] final(buf)@[k] == old(buf)@[k],
        forall|k: int| pos <= k < pos + width ==> #[trigger] final(buf)@[k] == 48 + digit(val as nat, (pos + width - 1 - k) as nat),
        forall|k: int| pos <= k < pos + width ==> 48 <= #[trigger] final(buf)@[k] <= 57,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let mut buf = [0x2du8; 30];
    put_digits(&mut buf, 0, 2024, 4);
    assert(digit(2024, 3) == 2 && digit(2024, 2) == 0 && digit(2024, 1) == 2 && digit(2024, 0) == 4) by (compute_only);
    assert(buf[0] == 0x32u8 && buf[1] == 0x30u8 && buf[2] == 0x32u8 && buf[3] == 0x34u8 && buf[4] == 0x2du8);
    // Zero-padded to the width.
    put_digits(&mut buf, 20, 5, 9);
    assert(digit(5, 8) == 0 && digit(5, 0) == 5) by (compute_only);
    assert(buf[20] == 0x30u8 && buf[28] == 0x35u8 && buf[29] == 0x2du8 && buf[19] == 0x2du8);
    // Only the last `width` digits of a wider value.
    put_digits(&mut buf, 5, 123, 2);
    assert(digit(123, 1) == 2 && digit(123, 0) == 3) by (compute_only);
    assert(buf[5] == 0x32u8 && buf[6] == 0x33u8 && buf[0] == 0x32u8);
    // Width zero writes nothing.
    put_digits(&mut buf, 30, u32::MAX, 0);
    assert(buf[29] == 0x2du8);
}

}
