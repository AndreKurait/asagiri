use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS:frame */

/* EXECUTABLE_ITEMS:keeper */

// The value `u32::from_le_bytes` reads from four bytes.
spec fn le32(b0: u8, b1: u8, b2: u8, b3: u8) -> u32 {
    (b0 as u32) | ((b1 as u32) << 8u32) | ((b2 as u32) << 16u32) | ((b3 as u32) << 24u32)
}

// That value as a number: the first byte is the least significant.
proof fn le32_value(b0: u8, b1: u8, b2: u8, b3: u8)
    ensures le32(b0, b1, b2, b3) as int == b0 as int + 256 * b1 as int + 65536 * b2 as int + 16777216 * b3 as int,
{
    assert((b0 as u32) | ((b1 as u32) << 8u32) | ((b2 as u32) << 16u32) | ((b3 as u32) << 24u32)
        == (b0 as u32) + (b1 as u32) * 256 + (b2 as u32) * 65536 + (b3 as u32) * 16777216) by (bit_vector);
}

// MAX_FRAME is 1 MiB.
proof fn max_frame_is_one_mib()
    ensures MAX_FRAME == 1048576,
{
    assert(1usize << 20usize == 1048576usize) by (bit_vector);
}

// A keeper frame's total size: its length field plus the 4 bytes of the field itself.
spec fn total(h: [u8; 4]) -> int {
    le32(h[0], h[1], h[2], h[3]) as int + 4
}

// The plain-frame check, bound here because it holds MAX_FRAME and DecodeError
// (its full contract is proto-lib-frame-len).
fn frame_len(header: &[u8; 4]) -> (result: Result<usize, DecodeError>)
    ensures
        2 <= le32(header[0], header[1], header[2], header[3]) <= MAX_FRAME - 4
            ==> result == Ok::<usize, DecodeError>((le32(header[0], header[1], header[2], header[3]) + 4) as usize),
        match result { Ok(total) => 6 <= total <= MAX_FRAME, Err(_) => true },
{
/* EXECUTABLE_BODY:frame */
}

fn keeper_frame_len(len_prefix: &[u8; 4]) -> (result: Result<usize, crate::DecodeError>)
    ensures
        total(*len_prefix) > usize::MAX ==> result == Err::<usize, DecodeError>(DecodeError::TooLarge(usize::MAX)),
        total(*len_prefix) <= usize::MAX && total(*len_prefix) < KEEPER_HEADER ==> result == Err::<usize, DecodeError>(DecodeError::Truncated),
        total(*len_prefix) <= usize::MAX && total(*len_prefix) > MAX_FRAME ==> result == Err::<usize, DecodeError>(DecodeError::TooLarge(total(*len_prefix) as usize)),
        KEEPER_HEADER <= total(*len_prefix) <= MAX_FRAME ==> result == Ok::<usize, DecodeError>(total(*len_prefix) as usize),
        match result { Ok(total) => KEEPER_HEADER <= total <= MAX_FRAME, Err(_) => true },
{
/* EXECUTABLE_BODY:keeper */
}

fn main() {
    proof {
        max_frame_is_one_mib();
        le32_value(0, 0, 0, 0); le32_value(9, 0, 0, 0); le32_value(10, 0, 0, 0); le32_value(0xfc, 0xff, 0x0f, 0);
        le32_value(0xfd, 0xff, 0x0f, 0); le32_value(0xff, 0xff, 0xff, 0xff); le32_value(2, 0, 0, 0);
    }
    let plain = frame_len(&[2, 0, 0, 0]);
    assert(plain == Ok::<usize, DecodeError>(6));
    let zero = keeper_frame_len(&[0, 0, 0, 0]);
    assert(zero == Err::<usize, DecodeError>(DecodeError::Truncated));
    let short = keeper_frame_len(&[9, 0, 0, 0]);
    assert(short == Err::<usize, DecodeError>(DecodeError::Truncated));
    let header_only = keeper_frame_len(&[10, 0, 0, 0]);
    assert(header_only == Ok::<usize, DecodeError>(KEEPER_HEADER));
    let largest = keeper_frame_len(&[0xfc, 0xff, 0x0f, 0]);
    assert(largest == Ok::<usize, DecodeError>(MAX_FRAME));
    let past = keeper_frame_len(&[0xfd, 0xff, 0x0f, 0]);
    assert(past == Err::<usize, DecodeError>(DecodeError::TooLarge(1048577)));
    let top = keeper_frame_len(&[0xff, 0xff, 0xff, 0xff]);
    assert(top is Err);
}

}
