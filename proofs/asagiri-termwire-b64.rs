use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

/// The ASCII code of the base64 digit for the 6-bit value `v` (RFC 4648 table 1).
spec fn sym(v: int) -> int {
    if v < 26 {
        65 + v
    } else if v < 52 {
        71 + v
    } else if v < 62 {
        v - 4
    } else if v == 62 {
        43
    } else {
        47
    }
}

/// Input byte `i`, or zero past the end.
spec fn at(s: Seq<u8>, i: int) -> int {
    if 0 <= i < s.len() {
        s[i] as int
    } else {
        0
    }
}

/// Group `k` as a 24-bit big-endian number, missing bytes zero.
spec fn group(s: Seq<u8>, k: int) -> int {
    at(s, 3 * k) * 65536 + at(s, 3 * k + 1) * 256 + at(s, 3 * k + 2)
}

/// The 6-bit value at position `p` (0 is the most significant) of group `k`.
spec fn digit(s: Seq<u8>, k: int, p: int) -> int {
    if p == 0 {
        group(s, k) / 262144 % 64
    } else if p == 1 {
        group(s, k) / 4096 % 64
    } else if p == 2 {
        group(s, k) / 64 % 64
    } else {
        group(s, k) % 64
    }
}

/// Output byte `j`: digit `j % 4` of group `j / 4`, or `=` (61) where that
/// digit would only encode bytes past the end.
spec fn out_byte(s: Seq<u8>, j: int) -> int {
    if j % 4 >= 2 && 3 * (j / 4) + j % 4 > s.len() {
        61
    } else {
        sym(digit(s, j / 4, j % 4))
    }
}

proof fn lemma_alphabet()
    ensures
        forall|v: int| 0 <= v < 64 ==> #[trigger] A@[v] as int == sym(v),
{
    assert(A@[0] as int == sym(0));
    assert forall|v: int| 0 <= v < 64 implies #[trigger] A@[v] as int == sym(v) by {
        if v == 0 {} else if v == 1 {} else if v == 2 {} else if v == 3 {} else if v == 4 {} else if v == 5 {}
        else if v == 6 {} else if v == 7 {} else if v == 8 {} else if v == 9 {} else if v == 10 {} else if v == 11 {}
        else if v == 12 {} else if v == 13 {} else if v == 14 {} else if v == 15 {} else if v == 16 {} else if v == 17 {}
        else if v == 18 {} else if v == 19 {} else if v == 20 {} else if v == 21 {} else if v == 22 {} else if v == 23 {}
        else if v == 24 {} else if v == 25 {} else if v == 26 {} else if v == 27 {} else if v == 28 {} else if v == 29 {}
        else if v == 30 {} else if v == 31 {} else if v == 32 {} else if v == 33 {} else if v == 34 {} else if v == 35 {}
        else if v == 36 {} else if v == 37 {} else if v == 38 {} else if v == 39 {} else if v == 40 {} else if v == 41 {}
        else if v == 42 {} else if v == 43 {} else if v == 44 {} else if v == 45 {} else if v == 46 {} else if v == 47 {}
        else if v == 48 {} else if v == 49 {} else if v == 50 {} else if v == 51 {} else if v == 52 {} else if v == 53 {}
        else if v == 54 {} else if v == 55 {} else if v == 56 {} else if v == 57 {} else if v == 58 {} else if v == 59 {}
        else if v == 60 {} else if v == 61 {} else if v == 62 {} else {}
    }
}

/// The four digits of a group, read from its 24-bit value by shifts and masks.
proof fn lemma_quad(n: u32, b0: u32, b1: u32, b2: u32)
    requires
        b0 < 256,
        b1 < 256,
        b2 < 256,
        n == (b0 << 16u32) | (b1 << 8u32) | b2,
    ensures
        n as int == b0 * 65536 + b1 * 256 + b2,
        ((n >> 18u32) as usize & 63usize) as int == n as int / 262144 % 64,
        ((n >> 12u32) as usize & 63usize) as int == n as int / 4096 % 64,
        ((n >> 6u32) as usize & 63usize) as int == n as int / 64 % 64,
        (n as usize & 63usize) as int == n as int % 64,
{
    assert(n == b0 * 65536 + b1 * 256 + b2) by (bit_vector)
        requires b0 < 256u32, b1 < 256u32, b2 < 256u32, n == (b0 << 16u32) | (b1 << 8u32) | b2;
    assert(((n >> 18u32) & 63u32) == n / 262144u32 % 64u32) by (bit_vector);
    assert(((n >> 12u32) & 63u32) == n / 4096u32 % 64u32) by (bit_vector);
    assert(((n >> 6u32) & 63u32) == n / 64u32 % 64u32) by (bit_vector);
    assert((n & 63u32) == n % 64u32) by (bit_vector);
    assert(((n >> 18u32) as usize & 63usize) == ((n >> 18u32) & 63u32) as usize) by (bit_vector);
    assert(((n >> 12u32) as usize & 63usize) == ((n >> 12u32) & 63u32) as usize) by (bit_vector);
    assert(((n >> 6u32) as usize & 63usize) == ((n >> 6u32) & 63u32) as usize) by (bit_vector);
    assert((n as usize & 63usize) == (n & 63u32) as usize) by (bit_vector);
}

fn b64_bytes(bytes: &[u8]) -> (result: Vec<u8>)
    ensures
        result@.len() == 4 * ((bytes@.len() + 2) / 3),
        forall|j: int| 0 <= j < result@.len() ==> #[trigger] result@[j] as int == out_byte(bytes@, j),
        forall|j: int| 0 <= j < result@.len() ==> #[trigger] result@[j] < 128,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let empty: [u8; 0] = [];
    let r = b64_bytes(&empty);
    assert(r@.len() == 0);
    // "f" is "Zg=="
    let f: [u8; 1] = [102];
    let r = b64_bytes(&f);
    assert(r@.len() == 4);
    assert(r@[0] == 90 && r@[1] == 103 && r@[2] == 61 && r@[3] == 61);
    // "fo" is "Zm8="
    let fo: [u8; 2] = [102, 111];
    let r = b64_bytes(&fo);
    assert(r@.len() == 4);
    assert(r@[0] == 90 && r@[1] == 109 && r@[2] == 56 && r@[3] == 61);
    // "foo" is "Zm9v"
    let foo: [u8; 3] = [102, 111, 111];
    let r = b64_bytes(&foo);
    assert(r@.len() == 4);
    assert(r@[0] == 90 && r@[1] == 109 && r@[2] == 57 && r@[3] == 118);
    // "foob" is "Zm9vYg=="
    let foob: [u8; 4] = [102, 111, 111, 98];
    let r = b64_bytes(&foob);
    assert(r@.len() == 8);
    assert(r@[0] == 90 && r@[1] == 109 && r@[2] == 57 && r@[3] == 118);
    assert(r@[4] == 89 && r@[5] == 103 && r@[6] == 61 && r@[7] == 61);
    // FB FF FF is "+///", the two last digits; 00 is "AA=="
    let high: [u8; 4] = [0xfb, 0xff, 0xff, 0];
    let r = b64_bytes(&high);
    assert(r@.len() == 8);
    assert(r@[0] == 43 && r@[1] == 47 && r@[2] == 47 && r@[3] == 47);
    assert(r@[4] == 65 && r@[5] == 65 && r@[6] == 61 && r@[7] == 61);
    // "Asagiri" is "QXNhZ2lyaQ==", the terminal's known vector
    let word: [u8; 7] = [65, 115, 97, 103, 105, 114, 105];
    let r = b64_bytes(&word);
    assert(r@.len() == 12);
    assert(r@[0] == 81 && r@[1] == 88 && r@[2] == 78 && r@[3] == 104);
    assert(r@[4] == 90 && r@[5] == 50 && r@[6] == 108 && r@[7] == 121);
    assert(r@[8] == 97 && r@[9] == 81 && r@[10] == 61 && r@[11] == 61);
}

}
