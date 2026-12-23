use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// The value `u32::from_le_bytes` reads from four bytes.
spec fn le32(b0: u8, b1: u8, b2: u8, b3: u8) -> u32 {
    (b0 as u32) | ((b1 as u32) << 8u32) | ((b2 as u32) << 16u32) | ((b3 as u32) << 24u32)
}

// That value as a number: the first byte is the least significant.
proof fn le32_value(b0: u8, b1: u8, b2: u8, b3: u8)
    ensures le32(b0, b1, b2, b3) as int == b0 as int + 256 * b1 as int + 65536 * b2 as int + 16777216 * b3 as int,
{
    let x = le32(b0, b1, b2, b3);
    assert(x == (b0 as u32) | ((b1 as u32) << 8u32) | ((b2 as u32) << 16u32) | ((b3 as u32) << 24u32));
    assert((b0 as u32) | ((b1 as u32) << 8u32) | ((b2 as u32) << 16u32) | ((b3 as u32) << 24u32)
        == (b0 as u32) + (b1 as u32) * 256 + (b2 as u32) * 65536 + (b3 as u32) * 16777216) by (bit_vector);
}

// MAX_FRAME is 1 MiB.
proof fn max_frame_is_one_mib()
    ensures MAX_FRAME == 1048576,
{
    assert(1usize << 20usize == 1048576usize) by (bit_vector);
}

// The length field of a header: it counts the kind and the payload.
spec fn field(h: [u8; 4]) -> int {
    le32(h[0], h[1], h[2], h[3]) as int
}

fn frame_len(header: &[u8; 4]) -> (result: Result<usize, DecodeError>)
    ensures
        2 <= field(*header) <= MAX_FRAME - 4 ==> result == Ok::<usize, DecodeError>((field(*header) + 4) as usize),
        !(2 <= field(*header) <= MAX_FRAME - 4) ==> result == Err::<usize, DecodeError>(DecodeError::TooLarge(field(*header) as usize)),
        match result { Ok(total) => 6 <= total <= MAX_FRAME, Err(_) => true },
{
/* EXECUTABLE_BODY */
}

fn main() {
    proof { max_frame_is_one_mib(); }
    proof { le32_value(0, 0, 0, 0); le32_value(1, 0, 0, 0); le32_value(2, 0, 0, 0); le32_value(0xfc, 0xff, 0x0f, 0);
        le32_value(0xfd, 0xff, 0x0f, 0); le32_value(0, 0, 0x10, 0); le32_value(0xff, 0xff, 0xff, 0xff); le32_value(2, 0, 0, 1); }
    let zero = frame_len(&[0, 0, 0, 0]);
    assert(zero == Err::<usize, DecodeError>(DecodeError::TooLarge(0)));
    let one = frame_len(&[1, 0, 0, 0]);
    assert(one == Err::<usize, DecodeError>(DecodeError::TooLarge(1)));
    let kind_only = frame_len(&[2, 0, 0, 0]);
    assert(kind_only == Ok::<usize, DecodeError>(6));
    let largest = frame_len(&[0xfc, 0xff, 0x0f, 0]);
    assert(largest == Ok::<usize, DecodeError>(MAX_FRAME));
    let past = frame_len(&[0xfd, 0xff, 0x0f, 0]);
    assert(past == Err::<usize, DecodeError>(DecodeError::TooLarge(1048573)));
    let whole = frame_len(&[0, 0, 0x10, 0]);
    assert(whole == Err::<usize, DecodeError>(DecodeError::TooLarge(MAX_FRAME)));
    let top = frame_len(&[0xff, 0xff, 0xff, 0xff]);
    assert(top == Err::<usize, DecodeError>(DecodeError::TooLarge(0xffff_ffff)));
    let high = frame_len(&[2, 0, 0, 1]);
    assert(high == Err::<usize, DecodeError>(DecodeError::TooLarge(0x0100_0002)));
}

}
