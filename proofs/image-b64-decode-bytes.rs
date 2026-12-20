use vstd::prelude::*;

verus! {

/// ASCII whitespace (space, tab, line feed, form feed, carriage return) and `=`.
spec fn skipped(c: u8) -> bool {
    c == 32 || c == 9 || c == 10 || c == 12 || c == 13 || c == 61
}

/// The first `n` bytes of `s` without the skipped bytes.
spec fn kept_prefix(s: Seq<u8>, n: int) -> Seq<u8>
    decreases n,
{
    if n <= 0 {
        Seq::empty()
    } else {
        let rest = kept_prefix(s, n - 1);
        if skipped(s[n - 1]) { rest } else { rest.push(s[n - 1]) }
    }
}

/// The value of one base64 digit of either alphabet, or -1.
spec fn sextet(c: u8) -> int {
    if 65 <= c <= 90 {
        c - 65
    } else if 97 <= c <= 122 {
        c - 71
    } else if 48 <= c <= 57 {
        c + 4
    } else if c == 43 || c == 45 {
        62
    } else if c == 47 || c == 95 {
        63
    } else {
        -1
    }
}

/// Every digit is valid.
spec fn all_valid(k: Seq<u8>) -> bool {
    forall|t: int| 0 <= t < k.len() ==> sextet(#[trigger] k[t]) >= 0
}

/// Byte `j` of the decoding of the digits `k`: the 8 bits from bit 8j of
/// the digits' 6-bit values written one after another, high bit first.
spec fn decoded_byte(k: Seq<u8>, j: int) -> int {
    let b = 4 * (j / 3);
    if j % 3 == 0 {
        sextet(k[b]) * 4 + sextet(k[b + 1]) / 16
    } else if j % 3 == 1 {
        (sextet(k[b + 1]) % 16) * 16 + sextet(k[b + 2]) / 4
    } else {
        (sextet(k[b + 2]) % 4) * 64 + sextet(k[b + 3])
    }
}

/// The digit value at position `t` once the digits before `i` are read.
spec fn sx(k: Seq<u8>, t: int, i: int) -> u32 {
    if t < i { sextet(k[t]) as u32 } else { 0u32 }
}

spec fn pack(a: u32, b: u32, c: u32, d: u32) -> u32 {
    (a << 18u32) | (b << 12u32) | (c << 6u32) | d
}

proof fn lemma_or0(v: u32)
    requires v < 64,
    ensures 0u32 | (v << 18u32) == pack(v, 0, 0, 0),
{
    assert(0u32 | (v << 18u32) == (v << 18u32) | (0u32 << 12u32) | (0u32 << 6u32) | 0u32) by (bit_vector)
        requires v < 64;
}

proof fn lemma_or1(a: u32, v: u32)
    requires a < 64, v < 64,
    ensures pack(a, 0, 0, 0) | (v << 12u32) == pack(a, v, 0, 0),
{
    assert(((a << 18u32) | (0u32 << 12u32) | (0u32 << 6u32) | 0u32) | (v << 12u32)
        == (a << 18u32) | (v << 12u32) | (0u32 << 6u32) | 0u32) by (bit_vector)
        requires a < 64, v < 64;
}

proof fn lemma_or2(a: u32, b: u32, v: u32)
    requires a < 64, b < 64, v < 64,
    ensures pack(a, b, 0, 0) | (v << 6u32) == pack(a, b, v, 0),
{
    assert(((a << 18u32) | (b << 12u32) | (0u32 << 6u32) | 0u32) | (v << 6u32)
        == (a << 18u32) | (b << 12u32) | (v << 6u32) | 0u32) by (bit_vector)
        requires a < 64, b < 64, v < 64;
}

proof fn lemma_or3(a: u32, b: u32, c: u32, v: u32)
    requires a < 64, b < 64, c < 64, v < 64,
    ensures pack(a, b, c, 0) | (v << 0u32) == pack(a, b, c, v),
{
    assert(((a << 18u32) | (b << 12u32) | (c << 6u32) | 0u32) | (v << 0u32)
        == (a << 18u32) | (b << 12u32) | (c << 6u32) | v) by (bit_vector)
        requires a < 64, b < 64, c < 64, v < 64;
}

proof fn lemma_bytes(a: u32, b: u32, c: u32, d: u32)
    requires a < 64, b < 64, c < 64, d < 64,
    ensures
        ((pack(a, b, c, d) >> 16u32) as u8) as int == a * 4 + b / 16,
        ((pack(a, b, c, d) >> 8u32) as u8) as int == (b % 16) * 16 + c / 4,
        (pack(a, b, c, d) as u8) as int == (c % 4) * 64 + d,
{
    let n = pack(a, b, c, d);
    assert(((((a << 18u32) | (b << 12u32) | (c << 6u32) | d) >> 16u32) & 255u32) == a * 4u32 + b / 16u32) by (bit_vector)
        requires a < 64, b < 64, c < 64, d < 64;
    assert(((((a << 18u32) | (b << 12u32) | (c << 6u32) | d) >> 8u32) & 255u32) == (b % 16u32) * 16u32 + c / 4u32) by (bit_vector)
        requires a < 64, b < 64, c < 64, d < 64;
    assert((((a << 18u32) | (b << 12u32) | (c << 6u32) | d) & 255u32) == (c % 4u32) * 64u32 + d) by (bit_vector)
        requires a < 64, b < 64, c < 64, d < 64;
    assert(((n >> 16u32) as u8) as int == (n >> 16u32) & 255u32) by (bit_vector);
    assert(((n >> 8u32) as u8) as int == (n >> 8u32) & 255u32) by (bit_vector);
    assert((n as u8) as int == n & 255u32) by (bit_vector);
}

/// Reading digit `i` (value `v`) of the group at `start` adds it to the packed value.
proof fn lemma_step(n: u32, k: Seq<u8>, start: int, i: int, v: u32, sh: usize)
    requires
        0 <= start <= i < start + 4,
        i < k.len(),
        v as int == sextet(k[i]),
        forall|t: int| 0 <= t <= i ==> sextet(#[trigger] k[t]) >= 0,
        sh == 18 - 6 * (i - start),
        n == pack(sx(k, start, i), sx(k, start + 1, i), sx(k, start + 2, i), sx(k, start + 3, i)),
    ensures
        n | (v << sh) == pack(sx(k, start, i + 1), sx(k, start + 1, i + 1), sx(k, start + 2, i + 1), sx(k, start + 3, i + 1)),
{
    assert(sextet(k[i]) >= 0);
    assert(sextet(k[i]) < 64);
    assert(sx(k, i, i + 1) == v);
    if i == start {
        assert(sh == 18);
        assert(v << sh == v << 18u32);
        assert(sx(k, start, i) == 0 && sx(k, start + 1, i) == 0 && sx(k, start + 2, i) == 0 && sx(k, start + 3, i) == 0);
        assert(sx(k, start + 1, i + 1) == 0 && sx(k, start + 2, i + 1) == 0 && sx(k, start + 3, i + 1) == 0);
        assert(n == 0) by { lemma_zero(); }
        lemma_or0(v);
    } else if i == start + 1 {
        assert(sextet(k[start]) >= 0);
        assert(sh == 12);
        assert(v << sh == v << 12u32);
        let a = sx(k, start, i);
        assert(sx(k, start, i + 1) == a);
        assert(sx(k, start + 1, i) == 0 && sx(k, start + 2, i) == 0 && sx(k, start + 3, i) == 0);
        assert(sx(k, start + 2, i + 1) == 0 && sx(k, start + 3, i + 1) == 0);
        lemma_or1(a, v);
    } else if i == start + 2 {
        assert(sextet(k[start]) >= 0);
        assert(sextet(k[start + 1]) >= 0);
        assert(sh == 6);
        assert(v << sh == v << 6u32);
        let a = sx(k, start, i);
        let b = sx(k, start + 1, i);
        assert(sx(k, start, i + 1) == a && sx(k, start + 1, i + 1) == b);
        assert(sx(k, start + 2, i) == 0 && sx(k, start + 3, i) == 0);
        assert(sx(k, start + 3, i + 1) == 0);
        lemma_or2(a, b, v);
    } else {
        assert(sextet(k[start]) >= 0);
        assert(sextet(k[start + 1]) >= 0);
        assert(sextet(k[start + 2]) >= 0);
        assert(sh == 0);
        assert(v << sh == v << 0u32);
        let a = sx(k, start, i);
        let b = sx(k, start + 1, i);
        let c = sx(k, start + 2, i);
        assert(sx(k, start, i + 1) == a && sx(k, start + 1, i + 1) == b && sx(k, start + 2, i + 1) == c);
        assert(sx(k, start + 3, i) == 0);
        lemma_or3(a, b, c, v);
    }
}

proof fn lemma_zero()
    ensures pack(0, 0, 0, 0) == 0,
{
    assert((0u32 << 18u32) | (0u32 << 12u32) | (0u32 << 6u32) | 0u32 == 0u32) by (bit_vector);
}

/// The bytes of a finished group of `end - start` digits.
proof fn lemma_group(n: u32, k: Seq<u8>, start: int, end: int)
    requires
        0 <= start < end <= k.len(),
        end - start <= 4,
        end - start >= 2,
        start % 4 == 0,
        forall|t: int| 0 <= t < end ==> sextet(#[trigger] k[t]) >= 0,
        n == pack(sx(k, start, end), sx(k, start + 1, end), sx(k, start + 2, end), sx(k, start + 3, end)),
    ensures
        ((n >> 16u32) as u8) as int == decoded_byte(k, start / 4 * 3),
        end - start > 2 ==> ((n >> 8u32) as u8) as int == decoded_byte(k, start / 4 * 3 + 1),
        end - start > 3 ==> (n as u8) as int == decoded_byte(k, start / 4 * 3 + 2),
{
    let a = sx(k, start, end);
    let b = sx(k, start + 1, end);
    let c = sx(k, start + 2, end);
    let d = sx(k, start + 3, end);
    assert(0 <= sextet(k[start]) < 64);
    assert(0 <= sextet(k[start + 1]) < 64);
    if end - start > 2 { assert(0 <= sextet(k[start + 2]) < 64); }
    if end - start > 3 { assert(0 <= sextet(k[start + 3]) < 64); }
    lemma_bytes(a, b, c, d);
    let q = start / 4;
    assert(4 * ((q * 3) / 3) == start);
    assert(4 * ((q * 3 + 1) / 3) == start);
    assert(4 * ((q * 3 + 2) / 3) == start);
    assert((q * 3) % 3 == 0);
    assert((q * 3 + 1) % 3 == 1);
    assert((q * 3 + 2) % 3 == 2);
}

fn decode_bytes(text: &[u8]) -> (result: Option<Vec<u8>>)
    ensures
        result.is_some() == (kept_prefix(text@, text@.len() as int).len() % 4 != 1
            && all_valid(kept_prefix(text@, text@.len() as int))),
        result matches Some(v) ==> v@.len() == kept_prefix(text@, text@.len() as int).len() * 3 / 4,
        result matches Some(v) ==> forall|j: int| 0 <= j < v@.len()
            ==> #[trigger] v@[j] as int == decoded_byte(kept_prefix(text@, text@.len() as int), j),
{
/* EXECUTABLE_BODY */
}

fn main() {
    proof {
        reveal_with_fuel(kept_prefix, 8);
    }
    // "Zm8": unpadded
    let fo: [u8; 3] = [90, 109, 56];
    let r = decode_bytes(&fo);
    assert(kept_prefix(fo@, 3) == seq![90u8, 109u8, 56u8]);
    assert(r matches Some(v) && v@.len() == 2 && v@[0] == 102 && v@[1] == 111);
    // "-_8=": URL-safe and padded
    let url: [u8; 4] = [45, 95, 56, 61];
    let r = decode_bytes(&url);
    assert(kept_prefix(url@, 4) == seq![45u8, 95u8, 56u8]);
    assert(r matches Some(v) && v@.len() == 2 && v@[0] == 0xfb && v@[1] == 0xff);
    // " Z\nm8 ": whitespace anywhere
    let spaced: [u8; 6] = [32, 90, 10, 109, 56, 32];
    let r = decode_bytes(&spaced);
    assert(kept_prefix(spaced@, 6) == seq![90u8, 109u8, 56u8]);
    assert(r matches Some(v) && v@.len() == 2 && v@[0] == 102 && v@[1] == 111);
    // "Z": one digit left over
    let one: [u8; 1] = [90];
    let r = decode_bytes(&one);
    assert(kept_prefix(one@, 1) == seq![90u8]);
    assert(r.is_none());
    // "Zm9!": a byte outside both alphabets
    let bad: [u8; 4] = [90, 109, 57, 33];
    let r = decode_bytes(&bad);
    assert(kept_prefix(bad@, 4) == seq![90u8, 109u8, 57u8, 33u8]);
    assert(sextet(33) < 0);
    assert(r.is_none());
    // "": nothing
    let empty: [u8; 0] = [];
    let r = decode_bytes(&empty);
    assert(r matches Some(v) && v@.len() == 0);
    // "Zm9v": a whole group
    let foo: [u8; 4] = [90, 109, 57, 118];
    let r = decode_bytes(&foo);
    assert(kept_prefix(foo@, 4) == seq![90u8, 109u8, 57u8, 118u8]);
    assert(r matches Some(v) && v@.len() == 3 && v@[0] == 102 && v@[1] == 111 && v@[2] == 111);
}

}
