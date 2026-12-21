use vstd::prelude::*;
use vstd::arithmetic::power2::pow2;

verus! {

// The mask as a number: the four bytes big-endian.
spec fn be(m: [u8; 4]) -> int {
    m[0] as int * 0x100_0000 + m[1] as int * 0x1_0000 + m[2] as int * 0x100 + m[3] as int
}

// The mask of prefix length p: p leading one bits and then only zeros, 2^32 - 2^(32 - p).
spec fn top_ones(p: int) -> int {
    pow2(32) as int - pow2((32 - p) as nat) as int
}

proof fn lemma_be(b0: u32, b1: u32, b2: u32, b3: u32, x: u32)
    requires
        b0 < 256, b1 < 256, b2 < 256, b3 < 256,
        x == (b0 << 24u32) | (b1 << 16u32) | (b2 << 8u32) | b3,
    ensures
        x as int == b0 as int * 0x100_0000 + b1 as int * 0x1_0000 + b2 as int * 0x100 + b3 as int,
{
    assert(x == b0 * 0x100_0000 + b1 * 0x1_0000 + b2 * 0x100 + b3) by (bit_vector)
        requires
            b0 < 256, b1 < 256, b2 < 256, b3 < 256,
            x == (b0 << 24u32) | (b1 << 16u32) | (b2 << 8u32) | b3;
}

// All ones shifted left by s is 2^32 - 2^s.
proof fn lemma_shifted(s: u32)
    requires s < 32,
    ensures (0xffff_ffffu32 << s) as int == pow2(32) as int - pow2(s as nat) as int,
{
    assert((0xffff_ffffu32 << s) == 0xffff_ffffu32 - ((1u32 << s) - 1u32)) by (bit_vector)
        requires s < 32;
    vstd::arithmetic::power2::lemma2_to64();
    vstd::arithmetic::power2::lemma_pow2_strictly_increases(s as nat, 32);
    vstd::bits::lemma_u32_shl_is_mul(1u32, s);
}

// Different prefix lengths give different masks.
proof fn lemma_one_length(p: int, q: int)
    requires 0 <= p <= 32, 0 <= q <= 32, top_ones(p) == top_ones(q),
    ensures p == q,
{
    if p < q {
        vstd::arithmetic::power2::lemma_pow2_strictly_increases((32 - q) as nat, (32 - p) as nat);
    } else if q < p {
        vstd::arithmetic::power2::lemma_pow2_strictly_increases((32 - p) as nat, (32 - q) as nat);
    }
}

fn mask_to_prefix(mask: [u8; 4]) -> (result: Option<u8>)
    ensures
        // A served length: /1 to /30, and the mask is exactly that many leading ones.
        match result {
            Some(p) => 1 <= p <= 30 && be(mask) == top_ones(p as int),
            None => true,
        },
        // None only when no length from /1 to /30 gives this mask (so /0, /31, /32 and holes);
        // with the clause above, None exactly then.
        result is None ==> (forall|p: int| 1 <= p <= 30 ==> be(mask) != #[trigger] top_ones(p)),
{
/* EXECUTABLE_BODY:to */
}

fn mask_from_prefix(prefix: u8) -> (result: u32)
    requires prefix <= 32,
    ensures
        // The top `prefix` bits set and the rest clear; /0 is 0.
        result as int == top_ones(prefix as int),
{
/* EXECUTABLE_BODY:from */
}

fn main() {
    proof {
        vstd::arithmetic::power2::lemma2_to64();
    }
    let p8 = mask_to_prefix([255, 0, 0, 0]);
    assert(be([255u8, 0u8, 0u8, 0u8]) == top_ones(8));
    match p8 {
        Some(p) => { proof { lemma_one_length(p as int, 8); } assert(p == 8); }
        None => { assert(false); }
    }
    let p24 = mask_to_prefix([255, 255, 255, 0]);
    assert(be([255u8, 255u8, 255u8, 0u8]) == top_ones(24));
    match p24 {
        Some(p) => { proof { lemma_one_length(p as int, 24); } assert(p == 24); }
        None => { assert(false); }
    }
    let p30 = mask_to_prefix([255, 255, 255, 252]);
    assert(be([255u8, 255u8, 255u8, 252u8]) == top_ones(30));
    match p30 {
        Some(p) => { proof { lemma_one_length(p as int, 30); } assert(p == 30); }
        None => { assert(false); }
    }
    let p1 = mask_to_prefix([128, 0, 0, 0]);
    assert(be([128u8, 0u8, 0u8, 0u8]) == top_ones(1));
    match p1 {
        Some(p) => { proof { lemma_one_length(p as int, 1); } assert(p == 1); }
        None => { assert(false); }
    }
    let p31 = mask_to_prefix([255, 255, 255, 254]);
    assert(be([255u8, 255u8, 255u8, 254u8]) == top_ones(31));
    assert(p31 is None) by {
        if p31 is Some {
            lemma_one_length(p31->0 as int, 31);
        }
    };
    let p32 = mask_to_prefix([255, 255, 255, 255]);
    assert(be([255u8, 255u8, 255u8, 255u8]) == top_ones(32));
    assert(p32 is None) by {
        if p32 is Some {
            lemma_one_length(p32->0 as int, 32);
        }
    };
    let p0 = mask_to_prefix([0, 0, 0, 0]);
    assert(be([0u8, 0u8, 0u8, 0u8]) == top_ones(0));
    assert(p0 is None) by {
        if p0 is Some {
            lemma_one_length(p0->0 as int, 0);
        }
    };
    let hole = mask_to_prefix([255, 0, 255, 0]);
    assert(hole is None) by {
        if hole is Some {
            let p = hole->0 as int;
            // 255.0.255.0 lies strictly between the /8 and /9 masks.
            assert(top_ones(8) < be([255u8, 0u8, 255u8, 0u8]) < top_ones(9));
            if p <= 8 {
                if p < 8 { vstd::arithmetic::power2::lemma_pow2_strictly_increases(24, (32 - p) as nat); }
            } else {
                if p > 9 { vstd::arithmetic::power2::lemma_pow2_strictly_increases((32 - p) as nat, 23); }
            }
        }
    };
    let none = mask_from_prefix(0);
    assert(none == 0);
    let lan = mask_from_prefix(24);
    assert(lan == 0xffff_ff00u32);
    let one = mask_from_prefix(1);
    assert(one == 0x8000_0000u32);
    let all = mask_from_prefix(32);
    assert(all == 0xffff_ffffu32);
    let back = mask_from_prefix(30);
    assert(back == 0xffff_fffcu32);
}

}
