use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS:decode */

/// The number four bytes spell, most significant first.
spec fn be32(a: u8, b: u8, c: u8, d: u8) -> int {
    a as int * 0x100_0000 + b as int * 0x1_0000 + c as int * 0x100 + d as int
}

/// Shifting out the four bytes of a u32 and spelling them again gives it back.
mod bytes {
    use vstd::prelude::*;

    verus! {

    pub proof fn lemma_be_bytes(x: u32)
        ensures
            ((x >> 24u32) as u8) as int * 0x100_0000 + ((x >> 16u32) as u8) as int * 0x1_0000
                + ((x >> 8u32) as u8) as int * 0x100 + (x as u8) as int == x as int,
    {
        assert(((x >> 24u32) as u8) as u32 * 0x100_0000u32 + ((x >> 16u32) as u8) as u32 * 0x1_0000u32
            + ((x >> 8u32) as u8) as u32 * 0x100u32 + (x as u8) as u32 == x) by (bit_vector);
        assert(((x >> 24u32) as u8) as u32 * 0x100_0000u32 + ((x >> 16u32) as u8) as u32 * 0x1_0000u32
            + ((x >> 8u32) as u8) as u32 * 0x100u32 + (x as u8) as u32
            == ((x >> 24u32) as u8) as int * 0x100_0000 + ((x >> 16u32) as u8) as int * 0x1_0000
                + ((x >> 8u32) as u8) as int * 0x100 + (x as u8) as int);
    }

    }
}

fn header(kind: u8, id: u32, len: usize) -> (result: [u8; 9])
    ensures
        result[0] == kind,
        be32(result[1], result[2], result[3], result[4]) == id as int,
        // The length's low 32 bits; for every length that fits a u32, the length itself.
        be32(result[5], result[6], result[7], result[8]) == (len as u32) as int,
        len <= u32::MAX ==> be32(result[5], result[6], result[7], result[8]) == len as int,
{
/* EXECUTABLE_BODY:encode */
}

fn decode_header(h: [u8; 9]) -> (result: Result<(u8, u32, usize), usize>)
    ensures
        be32(h[5], h[6], h[7], h[8]) <= MAX_FRAME ==> result == Ok::<(u8, u32, usize), usize>((h[0], be32(h[1], h[2], h[3], h[4]) as u32, be32(h[5], h[6], h[7], h[8]) as usize)),
        be32(h[5], h[6], h[7], h[8]) > MAX_FRAME ==> result == Err::<(u8, u32, usize), usize>(be32(h[5], h[6], h[7], h[8]) as usize),
        match result { Ok((_, _, n)) => n <= MAX_FRAME, Err(n) => n > MAX_FRAME },
{
/* EXECUTABLE_BODY:decode */
}

/// For every kind, id and length, the header send writes reads back as
/// the same kind, id and length when the length is at most MAX_FRAME, and as
/// a refusal carrying that length otherwise.
fn round_trip(kind: u8, id: u32, len: usize)
    requires
        len <= u32::MAX,
    ensures
        true,
{
    let h = header(kind, id, len);
    let d = decode_header(h);
    assert(len as int <= MAX_FRAME ==> d == Ok::<(u8, u32, usize), usize>((kind, id, len as usize)));
    assert(len as int > MAX_FRAME ==> d == Err::<(u8, u32, usize), usize>(len as usize));
}

fn main() {
    assert((1usize << 20usize) == 0x10_0000usize) by (bit_vector);
    assert(MAX_FRAME == 0x10_0000usize);
    round_trip(2, 7, 3);
    round_trip(2, 7, 0x10_0000);
    round_trip(2, 7, 0xffff_ffff);
    let max = header(2, 7, 0xffff_ffff);
    let refused = decode_header(max);
    assert(refused == Err::<(u8, u32, usize), usize>(0xffff_ffffusize));
    let one = header(2, 1, 1);
    assert(one[0] == 2 && one[4] == 1 && one[8] == 1 && one[1] == 0 && one[5] == 0 && one[7] == 0) by {
        assert(one[1] as int * 0x100_0000 + one[2] as int * 0x1_0000 + one[3] as int * 0x100 + one[4] as int == 1);
    }
    let full: [u8; 9] = [2, 0, 0, 0, 7, 0, 0x10, 0, 0];
    let at_limit = decode_header(full);
    assert(at_limit == Ok::<(u8, u32, usize), usize>((2u8, 7u32, 0x10_0000usize)));
    let over: [u8; 9] = [2, 0, 0, 0, 7, 0, 0x10, 0, 1];
    let too_long = decode_header(over);
    assert(too_long == Err::<(u8, u32, usize), usize>(0x10_0001usize));
    let top: [u8; 9] = [4, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff];
    let huge = decode_header(top);
    assert(huge == Err::<(u8, u32, usize), usize>(0xffff_ffffusize));
    let empty: [u8; 9] = [3, 0x12, 0x34, 0x56, 0x78, 0, 0, 0, 0];
    let eof = decode_header(empty);
    assert(eof == Ok::<(u8, u32, usize), usize>((3u8, 0x1234_5678u32, 0usize)));
}

}
