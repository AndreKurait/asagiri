use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// The value `u32::from_le_bytes` reads from four bytes.
spec fn le32(b0: u8, b1: u8, b2: u8, b3: u8) -> u32 {
    (b0 as u32) | ((b1 as u32) << 8u32) | ((b2 as u32) << 16u32) | ((b3 as u32) << 24u32)
}

// The value `u16::from_le_bytes` reads from two bytes.
spec fn le16(b0: u8, b1: u8) -> u16 {
    (b0 as u16) | ((b1 as u16) << 8u16)
}

proof fn le32_of_shifts(x: u32)
    ensures le32(x as u8, (x >> 8u32) as u8, (x >> 16u32) as u8, (x >> 24u32) as u8) == x,
{
    assert(((x as u8) as u32) | ((((x >> 8u32) as u8) as u32) << 8u32) | ((((x >> 16u32) as u8) as u32) << 16u32)
        | ((((x >> 24u32) as u8) as u32) << 24u32) == x) by (bit_vector);
}

// `as u32` keeps the low 32 bits.
proof fn truncate32(x: u64)
    ensures (x as u32) as int == x as int % 0x1_0000_0000,
{
    assert((x as u32) as u64 == x % 0x1_0000_0000u64) by (bit_vector);
}

proof fn le16_of_shifts(x: u16)
    ensures le16(x as u8, (x >> 8u16) as u8) == x,
{
    assert(((x as u8) as u16) | ((((x >> 8u16) as u8) as u16) << 8u16) == x) by (bit_vector);
}

fn data_header_bytes(stream: u32, len: usize, kind: u16) -> (result: [u8; 10])
    requires
        len as int + 6 <= usize::MAX as int,
    ensures
        le32(result[0], result[1], result[2], result[3]) as int == (len as int + 6) % 0x1_0000_0000,
        len as int + 6 <= u32::MAX as int ==> le32(result[0], result[1], result[2], result[3]) as int == len as int + 6,
        le16(result[4], result[5]) == kind,
        le32(result[6], result[7], result[8], result[9]) == stream,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let h = data_header_bytes(3, 5, 5);
    assert(le32(h[0], h[1], h[2], h[3]) == 11u32);
    assert(le16(h[4], h[5]) == 5u16);
    assert(le32(h[6], h[7], h[8], h[9]) == 3u32);
    let empty = data_header_bytes(0, 0, 5);
    assert(le32(empty[0], empty[1], empty[2], empty[3]) == 6u32);
    let full = data_header_bytes(u32::MAX, 32768, 0xabcd);
    assert(le32(full[0], full[1], full[2], full[3]) == 32774u32);
    assert(le16(full[4], full[5]) == 0xabcdu16);
    assert(le32(full[6], full[7], full[8], full[9]) == u32::MAX);
    let top = data_header_bytes(0, 0xffff_fff9, 5);
    assert(le32(top[0], top[1], top[2], top[3]) == u32::MAX);
}

}
