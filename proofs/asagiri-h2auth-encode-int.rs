use vstd::prelude::*;

verus! {

/// 2^p for the prefix widths HPACK uses (1 to 8 bits).
spec fn two_to(p: u8) -> int {
    if p == 1 { 2 } else if p == 2 { 4 } else if p == 3 { 8 } else if p == 4 { 16 }
    else if p == 5 { 32 } else if p == 6 { 64 } else if p == 7 { 128 } else { 256 }
}

/// The 7-bit groups of `v`, least significant first; every group but the
/// last has bit 7 set (RFC 7541 5.1 continuation bytes).
spec fn groups(v: nat) -> Seq<u8>
    decreases v,
{
    if v < 128 { seq![v as u8] } else { seq![(v % 128 + 128) as u8] + groups(v / 128) }
}

/// RFC 7541 5.1: `v` with a p-bit prefix under the high bits `high`.
spec fn encoding(high: u8, p: u8, v: nat) -> Seq<u8> {
    let m = two_to(p) - 1;
    if v < m { seq![(high as int + v) as u8] } else { seq![(high as int + m) as u8] + groups((v - m) as nat) }
}

/// 2^(7k), the weight of the k-th continuation byte (as the decoder reads it).
spec fn pow7(k: int) -> int {
    if k <= 0 { 1 } else if k == 1 { 128 } else if k == 2 { 16384 } else if k == 3 { 2097152 } else { 268435456 }
}

/// The decoder's reading of continuation bytes (the asagiri-h2auth-parse-hpack-str
/// contract's spec): at most four, a byte below 128 ends the integer.
spec fn cont(buf: Seq<u8>, idx: int, k: int, acc: int) -> Option<(int, int)>
    decreases 4 - k,
{
    if idx < 0 || idx >= buf.len() || k < 0 || k >= 4 {
        None
    } else {
        let acc2 = acc + (buf[idx] % 128) as int * pow7(k);
        if buf[idx] < 128 {
            Some((acc2, idx + 1))
        } else {
            cont(buf, idx + 1, k + 1, acc2)
        }
    }
}

/// The decoder's reading of a whole HPACK integer.
spec fn hpack_int(buf: Seq<u8>, p: u8) -> Option<(int, int)> {
    if buf.len() == 0 {
        None
    } else if (buf[0] as int % two_to(p)) < two_to(p) - 1 {
        Some((buf[0] as int % two_to(p), 1))
    } else {
        cont(buf, 1, 0, two_to(p) - 1)
    }
}

proof fn lemma_shift(p: u8)
    requires
        1 <= p <= 8,
    ensures
        (1usize << p) as int == two_to(p),
{
    if p == 1 { assert((1usize << p) == 2usize) by (bit_vector) requires p == 1u8; }
    else if p == 2 { assert((1usize << p) == 4usize) by (bit_vector) requires p == 2u8; }
    else if p == 3 { assert((1usize << p) == 8usize) by (bit_vector) requires p == 3u8; }
    else if p == 4 { assert((1usize << p) == 16usize) by (bit_vector) requires p == 4u8; }
    else if p == 5 { assert((1usize << p) == 32usize) by (bit_vector) requires p == 5u8; }
    else if p == 6 { assert((1usize << p) == 64usize) by (bit_vector) requires p == 6u8; }
    else if p == 7 { assert((1usize << p) == 128usize) by (bit_vector) requires p == 7u8; }
    else { assert((1usize << p) == 256usize) by (bit_vector) requires p == 8u8; }
}

/// High bits clear of the prefix: OR is addition, it stays a byte, and the
/// prefix reads back x.
proof fn lemma_or(h: u8, x: u8, p: u8)
    requires
        1 <= p <= 8,
        h as int % two_to(p) == 0,
        x < two_to(p),
    ensures
        (h | x) as int == h as int + x as int,
        (h as int + x as int) < 256,
        (h as int + x as int) % two_to(p) == x as int,
{
    if p == 1 { assert(((h | x) as u16) == ((h as u16) + (x as u16)) as u16 && (((h as u16) + (x as u16)) as u16) < 256u16 && (((h as u16) + (x as u16)) as u16) % 2u16 == x as u16) by (bit_vector) requires h % 2u8 == 0u8, x < 2u8; }
    else if p == 2 { assert(((h | x) as u16) == ((h as u16) + (x as u16)) as u16 && (((h as u16) + (x as u16)) as u16) < 256u16 && (((h as u16) + (x as u16)) as u16) % 4u16 == x as u16) by (bit_vector) requires h % 4u8 == 0u8, x < 4u8; }
    else if p == 3 { assert(((h | x) as u16) == ((h as u16) + (x as u16)) as u16 && (((h as u16) + (x as u16)) as u16) < 256u16 && (((h as u16) + (x as u16)) as u16) % 8u16 == x as u16) by (bit_vector) requires h % 8u8 == 0u8, x < 8u8; }
    else if p == 4 { assert(((h | x) as u16) == ((h as u16) + (x as u16)) as u16 && (((h as u16) + (x as u16)) as u16) < 256u16 && (((h as u16) + (x as u16)) as u16) % 16u16 == x as u16) by (bit_vector) requires h % 16u8 == 0u8, x < 16u8; }
    else if p == 5 { assert(((h | x) as u16) == ((h as u16) + (x as u16)) as u16 && (((h as u16) + (x as u16)) as u16) < 256u16 && (((h as u16) + (x as u16)) as u16) % 32u16 == x as u16) by (bit_vector) requires h % 32u8 == 0u8, x < 32u8; }
    else if p == 6 { assert(((h | x) as u16) == ((h as u16) + (x as u16)) as u16 && (((h as u16) + (x as u16)) as u16) < 256u16 && (((h as u16) + (x as u16)) as u16) % 64u16 == x as u16) by (bit_vector) requires h % 64u8 == 0u8, x < 64u8; }
    else if p == 7 { assert(((h | x) as u16) == ((h as u16) + (x as u16)) as u16 && (((h as u16) + (x as u16)) as u16) < 256u16 && (((h as u16) + (x as u16)) as u16) % 128u16 == x as u16) by (bit_vector) requires h % 128u8 == 0u8, x < 128u8; }
    else { assert(((h | x) as u16) == ((h as u16) + (x as u16)) as u16 && (((h as u16) + (x as u16)) as u16) < 256u16 && (((h as u16) + (x as u16)) as u16) % 256u16 == x as u16) by (bit_vector) requires h == 0u8; }
}

proof fn lemma_groups_len(v: nat)
    ensures
        groups(v).len() >= 1,
        v < 128 ==> groups(v).len() == 1,
        v < 16384 ==> groups(v).len() <= 2,
        v < 2097152 ==> groups(v).len() <= 3,
        v < 268435456 ==> groups(v).len() <= 4,
    decreases v,
{
    if v >= 128 {
        lemma_groups_len(v / 128);
    }
}

/// The decoder reads w back from its groups (followed by anything), when w
/// fits the continuation bytes left.
proof fn lemma_cont_groups(pre: Seq<u8>, w: nat, rest: Seq<u8>, k: int, acc: int)
    requires
        0 <= k < 4,
        w < pow7(4 - k),
    ensures
        cont(pre + groups(w) + rest, pre.len() as int, k, acc)
            == Some((acc + w * pow7(k), (pre.len() + groups(w).len()) as int)),
    decreases w,
{
    let buf = pre + groups(w) + rest;
    let idx = pre.len() as int;
    assert(buf[idx] == groups(w)[0]);
    if w < 128 {
        assert(groups(w)[0] == w as u8);
        assert(buf[idx] % 128 == w);
    } else {
        let g = seq![(w % 128 + 128) as u8];
        assert(groups(w) == g + groups(w / 128));
        assert(buf[idx] == (w % 128 + 128) as u8);
        assert(buf[idx] % 128 == w % 128);
        assert(k + 1 < 4) by {
            if k == 3 { assert(pow7(1) == 128); }
        }
        assert(w / 128 < pow7(4 - (k + 1))) by {
            if k == 0 { assert(w < 268435456); } else if k == 1 { assert(w < 2097152); } else { assert(w < 16384); }
        }
        let pre2 = pre + g;
        assert(pre2 + groups(w / 128) + rest =~= buf);
        lemma_cont_groups(pre2, w / 128, rest, k + 1, acc + (w % 128) as int * pow7(k));
        assert(pow7(k + 1) == pow7(k) * 128);
        assert((w % 128) as int * pow7(k) + (w / 128) as int * (pow7(k) * 128) == w * pow7(k)) by (nonlinear_arith)
            requires w as int == (w / 128) as int * 128 + (w % 128) as int;
    }
}

/// What the encoder writes, the decoder reads back as the same value and
/// length, whatever follows, for every value whose continuation fits in the
/// four bytes the decoder accepts.
proof fn lemma_round_trip(h: u8, p: u8, v: nat, rest: Seq<u8>)
    requires
        1 <= p <= 8,
        h as int % two_to(p) == 0,
        v < two_to(p) - 1 + 268435456,
    ensures
        hpack_int(encoding(h, p, v) + rest, p) == Some((v as int, encoding(h, p, v).len() as int)),
        encoding(h, p, v).len() <= 5,
{
    let m = two_to(p) - 1;
    let buf = encoding(h, p, v) + rest;
    if v < m {
        lemma_or(h, v as u8, p);
        assert(buf[0] as int == h as int + v);
    } else {
        lemma_or(h, m as u8, p);
        assert(buf[0] as int == h as int + m);
        let pre = seq![(h as int + m) as u8];
        assert(pre + groups((v - m) as nat) + rest =~= buf);
        lemma_cont_groups(pre, (v - m) as nat, rest, 0, m);
        lemma_groups_len((v - m) as nat);
    }
}

fn encode_int(out: &mut Vec<u8>, high_bits: u8, prefix_bits: u8, mut val: usize)
    requires
        1 <= prefix_bits <= 8,
        high_bits as int % two_to(prefix_bits) == 0,
    ensures
        final(out)@ == old(out)@ + encoding(high_bits, prefix_bits, val as nat),
{
/* EXECUTABLE_BODY */
}

fn main() {
    // RFC 7541 C.1.1: 10 in a 5-bit prefix.
    let mut out: Vec<u8> = Vec::new();
    out.push(7);
    encode_int(&mut out, 0, 5, 10);
    assert(out@ =~= seq![7u8, 10u8]);
    // RFC 7541 C.1.2: 1337 in a 5-bit prefix is 31, 154, 10.
    let mut out: Vec<u8> = Vec::new();
    encode_int(&mut out, 0, 5, 1337);
    proof {
        reveal_with_fuel(groups, 3);
        assert(groups(1306) =~= seq![154u8, 10u8]);
    }
    assert(out@ =~= seq![31u8, 154u8, 10u8]);
    // RFC 7541 C.1.3: 42 in an 8-bit prefix.
    let mut out: Vec<u8> = Vec::new();
    encode_int(&mut out, 0, 8, 42);
    assert(out@ =~= seq![42u8]);
    // A Huffman string length: 126 fits the 7-bit prefix, 127 does not.
    let mut out: Vec<u8> = Vec::new();
    encode_int(&mut out, 0x80, 7, 126);
    assert(out@ =~= seq![0xfeu8]);
    let mut out: Vec<u8> = Vec::new();
    encode_int(&mut out, 0x80, 7, 127);
    assert(groups(0) =~= seq![0u8]);
    assert(out@ =~= seq![0xffu8, 0u8]);
    // Exactly 128 past the prefix takes two continuation bytes.
    let mut out: Vec<u8> = Vec::new();
    encode_int(&mut out, 0, 7, 255);
    proof {
        reveal_with_fuel(groups, 3);
        assert(groups(128) =~= seq![128u8, 1u8]);
    }
    assert(out@ =~= seq![127u8, 128u8, 1u8]);
    // The largest value: the 7-bit groups of usize::MAX - 127.
    let mut out: Vec<u8> = Vec::new();
    encode_int(&mut out, 0, 7, usize::MAX);
    proof {
        lemma_groups_len((usize::MAX - 127) as nat);
        lemma_round_trip(0x80, 7, 1337, seq![9u8]);
    }
    assert(out@.len() >= 2);
}

}
