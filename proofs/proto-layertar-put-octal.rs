use vstd::prelude::*;

verus! {

// 8 to the n.
spec fn pow8(n: nat) -> int
    decreases n,
{
    if n == 0 { 1 } else { 8 * pow8((n - 1) as nat) }
}

// v with its last n octal digits dropped.
spec fn drop_octal(v: nat, n: nat) -> nat
    decreases n,
{
    if n == 0 { v } else { drop_octal(v / 8, (n - 1) as nat) }
}

// The octal digit of v worth 8^e.
spec fn octal_digit(v: nat, e: nat) -> nat {
    drop_octal(v, e) % 8
}

// What Go's formatOctal writes: x when it fits in width - 1 digits, otherwise 0.
spec fn octal_value(width: nat, x: int) -> nat {
    if 0 <= x < pow8((width - 1) as nat) { x as nat } else { 0 }
}

proof fn lemma_drop_one_more(v: nat, n: nat)
    ensures drop_octal(v, n + 1) == drop_octal(v, n) / 8,
    decreases n,
{
    assert(drop_octal(v, n + 1) == drop_octal(v / 8, n));
    if n > 0 {
        lemma_drop_one_more(v / 8, (n - 1) as nat);
        assert(drop_octal(v, n) == drop_octal(v / 8, (n - 1) as nat));
    } else {
        assert(drop_octal(v / 8, 0) == v / 8);
    }
}

proof fn lemma_pow8_positive(n: nat)
    ensures pow8(n) >= 1,
    decreases n,
{
    if n > 0 { lemma_pow8_positive((n - 1) as nat); }
}

// A value below 8^n has nothing left once n digits are dropped.
proof fn lemma_below_pow8(v: nat, n: nat)
    requires v < pow8(n),
    ensures drop_octal(v, n) == 0,
    decreases n,
{
    if n > 0 {
        assert(v / 8 < pow8((n - 1) as nat)) by (nonlinear_arith) requires v < 8 * pow8((n - 1) as nat);
        lemma_below_pow8(v / 8, (n - 1) as nat);
    }
}

proof fn lemma_shift(width: usize)
    requires 1 <= width <= 22,
    ensures (1i128 << ((width - 1) * 3) as usize) == pow8((width - 1) as nat),
{
    if width == 1 { assert((1i128 << 0usize) == pow8(0)) by (compute_only); }
    else if width == 2 { assert((1i128 << 3usize) == pow8(1)) by (compute_only); }
    else if width == 3 { assert((1i128 << 6usize) == pow8(2)) by (compute_only); }
    else if width == 4 { assert((1i128 << 9usize) == pow8(3)) by (compute_only); }
    else if width == 5 { assert((1i128 << 12usize) == pow8(4)) by (compute_only); }
    else if width == 6 { assert((1i128 << 15usize) == pow8(5)) by (compute_only); }
    else if width == 7 { assert((1i128 << 18usize) == pow8(6)) by (compute_only); }
    else if width == 8 { assert((1i128 << 21usize) == pow8(7)) by (compute_only); }
    else if width == 9 { assert((1i128 << 24usize) == pow8(8)) by (compute_only); }
    else if width == 10 { assert((1i128 << 27usize) == pow8(9)) by (compute_only); }
    else if width == 11 { assert((1i128 << 30usize) == pow8(10)) by (compute_only); }
    else if width == 12 { assert((1i128 << 33usize) == pow8(11)) by (compute_only); }
    else if width == 13 { assert((1i128 << 36usize) == pow8(12)) by (compute_only); }
    else if width == 14 { assert((1i128 << 39usize) == pow8(13)) by (compute_only); }
    else if width == 15 { assert((1i128 << 42usize) == pow8(14)) by (compute_only); }
    else if width == 16 { assert((1i128 << 45usize) == pow8(15)) by (compute_only); }
    else if width == 17 { assert((1i128 << 48usize) == pow8(16)) by (compute_only); }
    else if width == 18 { assert((1i128 << 51usize) == pow8(17)) by (compute_only); }
    else if width == 19 { assert((1i128 << 54usize) == pow8(18)) by (compute_only); }
    else if width == 20 { assert((1i128 << 57usize) == pow8(19)) by (compute_only); }
    else if width == 21 { assert((1i128 << 60usize) == pow8(20)) by (compute_only); }
    else { assert((1i128 << 63usize) == pow8(21)) by (compute_only); }
}

/* EXECUTABLE_ITEMS:fits */
/* EXECUTABLE_ITEMS:put */

fn fits_octal(width: usize, x: i128) -> (result: bool)
    requires
        1 <= width <= 22,
    ensures
        result == (0 <= x < pow8((width - 1) as nat)),
{
/* EXECUTABLE_BODY:fits */
}

fn put_octal(field: &mut [u8], x: i128, fits: impl Fn(usize, i128) -> bool)
    requires
        1 <= old(field)@.len() <= 22,
        // fits is Go's fitsInOctal: production passes fits_octal, proved above.
        forall|w: usize, v: i128| 1 <= w <= 22 ==> fits.requires((w, v)),
        forall|w: usize, v: i128, r: bool| 1 <= w <= 22 && fits.ensures((w, v), r) ==> r == (0 <= v < pow8((w - 1) as nat)),
    ensures
        final(field)@.len() == old(field)@.len(),
        // The value written has no digit beyond the field: it reads back exactly.
        drop_octal(octal_value(old(field)@.len() as nat, x as int), (old(field)@.len() - 1) as nat) == 0,
        // Digits, most significant first, zero padded, in every byte but the last.
        forall|k: int| 0 <= k < old(field)@.len() - 1 ==> #[trigger] final(field)@[k] == 48 + octal_digit(octal_value(old(field)@.len() as nat, x as int), (old(field)@.len() - 2 - k) as nat),
        // The last byte is the NUL, except in a one-byte field, which holds the digit 0.
        final(field)@[old(field)@.len() - 1] == if old(field)@.len() == 1 { 48u8 } else { 0u8 },
{
/* EXECUTABLE_BODY:put */
}

fn main() {
    let a = fits_octal(8, 2097151);
    assert(pow8(7) == 2097152) by (compute_only);
    assert(a);
    let b = fits_octal(8, 2097152);
    assert(!b);
    let c = fits_octal(8, -1);
    assert(!c);
    let d = fits_octal(12, 0);
    assert(pow8(11) == 8589934592) by (compute_only);
    assert(d);
    let mut f = [9u8; 8];
    put_octal(&mut f, 0o644, fits_octal);
    assert(octal_value(8, 0o644) == 0o644) by (compute_only);
    assert(octal_digit(0o644, 6) == 0 && octal_digit(0o644, 3) == 0 && octal_digit(0o644, 2) == 6 && octal_digit(0o644, 1) == 4 && octal_digit(0o644, 0) == 4) by (compute_only);
    assert(f[0] == 48 && f[3] == 48 && f[4] == 54 && f[5] == 52 && f[6] == 52 && f[7] == 0);
    // Too large: zero.
    let mut f = [9u8; 8];
    put_octal(&mut f, 0o10000000, fits_octal);
    assert(octal_value(8, 0o10000000) == 0) by (compute_only);
    assert(octal_digit(0, 0) == 0 && octal_digit(0, 6) == 0) by (compute_only);
    assert(f[0] == 48 && f[6] == 48 && f[7] == 0);
    // The largest that fits: all sevens.
    let mut f = [9u8; 8];
    put_octal(&mut f, 0o7777777, fits_octal);
    assert(octal_value(8, 0o7777777) == 0o7777777) by (compute_only);
    assert(octal_digit(0o7777777, 6) == 7 && octal_digit(0o7777777, 0) == 7) by (compute_only);
    assert(f[0] == 55 && f[6] == 55 && f[7] == 0);
    // Negative: zero.
    let mut f = [9u8; 12];
    put_octal(&mut f, -5, fits_octal);
    assert(octal_value(12, -5) == 0) by (compute_only);
    assert(octal_digit(0, 10) == 0) by (compute_only);
    assert(f[0] == 48 && f[10] == 48 && f[11] == 0);
    // One byte: the digit 0 and no NUL.
    let mut f = [9u8; 1];
    put_octal(&mut f, 3, fits_octal);
    assert(f[0] == 48);
}

}
