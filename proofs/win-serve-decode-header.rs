use vstd::prelude::*;

verus! {

/// The u32 that the four bytes of `s` from `o` spell big-endian, as
/// `u32::from_be_bytes` reads it (the same reading as
/// proofs/win-serve-header.rs, whose header writes these bytes).
spec fn be32(s: Seq<u8>, o: int) -> int {
    s[o] as int * 0x1000000 + s[o + 1] as int * 0x10000 + s[o + 2] as int * 0x100 + s[o + 3] as int
}

/* EXECUTABLE_ITEMS */

/// MAX_FRAME, written `1 << 20`, is 1 MiB.
proof fn lemma_limit()
    ensures
        MAX_FRAME == 0x10_0000,
{
    assert((1usize << 20usize) == 0x10_0000usize) by (bit_vector);
}

fn decode_header(h: [u8; 9]) -> (result: Result<(u8, u32, usize), usize>)
    ensures
        MAX_FRAME == 0x10_0000,
        result is Err <==> be32(h@, 5) > 0x10_0000,
        result matches Err(n) ==> n as int == be32(h@, 5),
        result matches Ok(f) ==> f.0 == h@[0],
        result matches Ok(f) ==> f.1 as int == be32(h@, 1),
        result matches Ok(f) ==> f.2 as int == be32(h@, 5),
        result matches Ok(f) ==> f.2 <= MAX_FRAME,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let data = decode_header([2, 0, 0, 0, 7, 0, 0, 0, 3]);
    assert(data == Ok::<(u8, u32, usize), usize>((2u8, 7u32, 3usize)));
    let empty = decode_header([5, 0, 0, 0, 0, 0, 0, 0, 0]);
    assert(empty == Ok::<(u8, u32, usize), usize>((5u8, 0u32, 0usize)));
    let largest = decode_header([2, 1, 2, 3, 4, 0, 0x10, 0, 0]);
    assert(largest == Ok::<(u8, u32, usize), usize>((2u8, 0x01020304u32, 0x10_0000usize)));
    let one_over = decode_header([2, 0, 0, 0, 7, 0, 0x10, 0, 1]);
    assert(one_over == Err::<(u8, u32, usize), usize>(0x10_0001usize));
    let all_ones = decode_header([0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff]);
    assert(all_ones == Err::<(u8, u32, usize), usize>(0xffff_ffffusize));
    let id_max = decode_header([4, 0xff, 0xff, 0xff, 0xff, 0, 0, 0, 0]);
    assert(id_max == Ok::<(u8, u32, usize), usize>((4u8, u32::MAX, 0usize)));
}

}
