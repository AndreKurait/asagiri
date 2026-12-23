use vstd::prelude::*;

verus! {

/// 2^p for the prefix widths HPACK uses (1 to 8 bits).
spec fn two_to(p: u8) -> int {
    if p == 1 { 2 } else if p == 2 { 4 } else if p == 3 { 8 } else if p == 4 { 16 }
    else if p == 5 { 32 } else if p == 6 { 64 } else if p == 7 { 128 } else { 256 }
}

/// 2^(7k), the weight of the k-th continuation byte.
spec fn pow7(k: int) -> int {
    if k <= 0 { 1 } else if k == 1 { 128 } else if k == 2 { 16384 } else if k == 3 { 2097152 } else { 268435456 }
}

/// RFC 7541 5.1 continuation: byte `idx` is the k-th continuation byte and
/// adds its low 7 bits times 2^(7k); a byte below 128 ends the integer. At
/// most four continuation bytes are accepted; a missing byte is None.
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

/// RFC 7541 5.1: the value of the integer at the start of `buf` with a
/// p-bit prefix, and how many bytes it takes.
spec fn hpack_int(buf: Seq<u8>, p: u8) -> Option<(int, int)> {
    if buf.len() == 0 {
        None
    } else if (buf[0] as int % two_to(p)) < two_to(p) - 1 {
        Some((buf[0] as int % two_to(p), 1))
    } else {
        cont(buf, 1, 0, two_to(p) - 1)
    }
}

proof fn lemma_cont_bounds(buf: Seq<u8>, idx: int, k: int, acc: int)
    ensures
        cont(buf, idx, k, acc) matches Some(r) ==> idx < r.1 <= buf.len() && r.1 <= idx + 4 - k,
    decreases 4 - k,
{
    if !(idx < 0 || idx >= buf.len() || k < 0 || k >= 4) && buf[idx] >= 128 {
        lemma_cont_bounds(buf, idx + 1, k + 1, acc + (buf[idx] % 128) as int * pow7(k));
    }
}

/// Where the string literal at the start of `buf` ends: after its 7-bit-prefix
/// length and that many bytes, when they fit.
spec fn str_end(buf: Seq<u8>) -> Option<int> {
    match hpack_int(buf, 7) {
        Some(d) => if d.1 + d.0 <= buf.len() { Some(d.1 + d.0) } else { None },
        None => None,
    }
}

spec fn decoded(x: Seq<u8>, p: u8, r: Option<(usize, usize)>) -> bool {
    match r {
        Some(v) => hpack_int(x, p) == Some((v.0 as int, v.1 as int)),
        None => hpack_int(x, p) is None,
    }
}

fn decode_int(buf: &[u8], prefix_bits: u8) -> (result: Option<(usize, usize)>)
    requires
        1 <= prefix_bits <= 8,
    ensures
        decoded(buf@, prefix_bits, result),
        result matches Some(r) ==> 1 <= r.1 <= buf@.len() && r.1 <= 5,
        result matches Some(r) ==> r.0 < 268435456 + 256,
{
/* EXECUTABLE_BODY:decode_int */
}

fn parse_hpack_str(buf: &[u8], decode_int: impl Fn(&[u8], u8) -> Option<(usize, usize)>) -> (result: Option<(bool, &[u8], usize)>)
    requires
        forall|x: &[u8], p: u8| 1 <= p <= 8 ==> #[trigger] decode_int.requires((x, p)),
        forall|x: &[u8], p: u8, r: Option<(usize, usize)>| #[trigger] decode_int.ensures((x, p), r) ==> decoded(x@, p, r),
    ensures
        result is None <==> str_end(buf@) is None,
        result matches Some(r) ==> str_end(buf@) == Some(r.2 as int),
        result matches Some(r) ==> hpack_int(buf@, 7) matches Some(d) && r.1@ == buf@.subrange(d.1, d.1 + d.0),
        result matches Some(r) ==> r.0 == (buf@[0] & 0x80u8 != 0),
{
/* EXECUTABLE_BODY:parse_hpack_str */
}

// The witnesses get a prover of their own: checked after a rejected body in the same solver,
// they ran out of its resource limit at 30% of the default budget on x86-64 Linux.
#[verifier::spinoff_prover]
fn main() {
    // RFC 7541 C.1.1: 10 in a 5-bit prefix.
    let ten: [u8; 1] = [10];
    let r = decode_int(&ten, 5);
    assert(ten@[0] == 10 && ten@.len() == 1);
    assert(two_to(5) == 32 && 10int % 32 == 10) by (compute);
    assert(hpack_int(ten@, 5) == Some((10int, 1int)));
    assert(r == Some((10usize, 1usize)));
    // RFC 7541 C.1.2: 1337 in a 5-bit prefix (31, 154, 10).
    let big: [u8; 3] = [31, 154, 10];
    let r = decode_int(&big, 5);
    proof {
        reveal_with_fuel(cont, 3);
    }
    assert(r == Some((1337usize, 3usize)));
    // RFC 7541 C.1.3: 42 in an 8-bit prefix.
    let byte: [u8; 1] = [42];
    let r = decode_int(&byte, 8);
    assert(byte@[0] == 42 && byte@.len() == 1);
    assert(two_to(8) == 256 && 42int % 256 == 42) by (compute);
    assert(hpack_int(byte@, 8) == Some((42int, 1int)));
    assert(r == Some((42usize, 1usize)));
    // Empty input and a missing continuation byte.
    let empty: [u8; 0] = [];
    let r = decode_int(&empty, 7);
    assert(r is None);
    let cut: [u8; 2] = [31, 154];
    let r = decode_int(&cut, 5);
    assert(r is None);
    // Four continuation bytes are the most: 127 + (2^28 - 1).
    let four: [u8; 5] = [127, 255, 255, 255, 127];
    let r = decode_int(&four, 7);
    proof {
        reveal_with_fuel(cont, 5);
        assert(four@[1] == 255 && four@[2] == 255 && four@[3] == 255 && four@[4] == 127);
        assert(cont(four@, 4, 3, 2097278int) == Some((268435582int, 5int)));
        assert(cont(four@, 3, 2, 16510int) == Some((268435582int, 5int)));
        assert(cont(four@, 2, 1, 254int) == Some((268435582int, 5int)));
        assert(cont(four@, 1, 0, 127int) == Some((268435582int, 5int)));
    }
    assert(r == Some((268435582usize, 5usize)));
    let five: [u8; 6] = [127, 128, 128, 128, 128, 0];
    let r = decode_int(&five, 7);
    proof {
        reveal_with_fuel(cont, 6);
    }
    assert(r is None);
    // A Huffman string of three bytes.
    let s: [u8; 4] = [0x83, 97, 98, 99];
    let r = parse_hpack_str(&s, decode_int);
    assert(s@[0] == 0x83 && s@.len() == 4);
    assert(two_to(7) == 128 && 131int % 128 == 3) by (compute);
    assert(hpack_int(s@, 7) == Some((3int, 1int)));
    let ghost f = s@[0];
    assert(f & 0x80u8 != 0) by (bit_vector) requires f == 0x83u8;
    match r {
        Some(v) => {
            assert(v.0 && v.2 == 4);
            assert(v.1@ =~= seq![97u8, 98u8, 99u8]);
        },
        None => assert(false),
    }
    // A literal string longer than the buffer.
    let short: [u8; 2] = [0x05, 97];
    let r = parse_hpack_str(&short, decode_int);
    assert(r is None);
    // An empty plain string.
    let none: [u8; 1] = [0];
    let r = parse_hpack_str(&none, decode_int);
    assert(none@[0] == 0 && none@.len() == 1);
    assert(two_to(7) == 128 && 0int % 128 == 0) by (compute);
    assert(hpack_int(none@, 7) == Some((0int, 1int)));
    let ghost f = none@[0];
    assert(f & 0x80u8 == 0) by (bit_vector) requires f == 0u8;
    match r {
        Some(v) => {
            assert(!v.0 && v.2 == 1 && v.1@.len() == 0);
        },
        None => assert(false),
    }
    let r = parse_hpack_str(&empty, decode_int);
    assert(r is None);
}

}
