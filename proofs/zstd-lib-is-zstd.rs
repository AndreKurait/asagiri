use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

/// The first four bytes read as a little-endian 32-bit number.
spec fn le32(h: Seq<u8>) -> int {
    h[0] as int + 256 * (h[1] as int) + 65536 * (h[2] as int) + 16777216 * (h[3] as int)
}

/// A zstd data frame begins with the bytes 28 b5 2f fd.
spec fn data_frame(h: Seq<u8>) -> bool {
    h.len() >= 4 && h[0] == 0x28u8 && h[1] == 0xb5u8 && h[2] == 0x2fu8 && h[3] == 0xfdu8
}

/// A skippable frame begins with one of 50..5f, then 2a 4d 18.
spec fn skippable_frame(h: Seq<u8>) -> bool {
    h.len() >= 4 && 0x50u8 <= h[0] && h[0] <= 0x5fu8 && h[1] == 0x2au8 && h[2] == 0x4du8 && h[3] == 0x18u8
}

/// The little-endian composition of four bytes matches the data-frame magic,
/// and matches the skippable range under the low-nibble mask, exactly when the
/// bytes are the ones the byte-level specs name.
proof fn lemma_magic_bytes(a: u8, b: u8, c: u8, d: u8)
    ensures
        ((a as u32 | (b as u32) << 8 | (c as u32) << 16 | (d as u32) << 24) == 0xFD2F_B528u32)
            == (a == 0x28u8 && b == 0xb5u8 && c == 0x2fu8 && d == 0xfdu8),
        ((a as u32 | (b as u32) << 8 | (c as u32) << 16 | (d as u32) << 24) & 0xFFFF_FFF0u32 == 0x184D_2A50u32)
            == (0x50u8 <= a && a <= 0x5fu8 && b == 0x2au8 && c == 0x4du8 && d == 0x18u8),
{
    assert(((a as u32 | (b as u32) << 8 | (c as u32) << 16 | (d as u32) << 24) == 0xFD2F_B528u32)
        == (a == 0x28u8 && b == 0xb5u8 && c == 0x2fu8 && d == 0xfdu8)) by (bit_vector);
    assert(((a as u32 | (b as u32) << 8 | (c as u32) << 16 | (d as u32) << 24) & 0xFFFF_FFF0u32 == 0x184D_2A50u32)
        == (0x50u8 <= a && a <= 0x5fu8 && b == 0x2au8 && c == 0x4du8 && d == 0x18u8)) by (bit_vector);
}

/// The byte-level specs agree with the numeric value of the first four bytes.
proof fn lemma_le32(h: Seq<u8>)
    requires
        h.len() >= 4,
    ensures
        (le32(h) == 0xFD2F_B528) == data_frame(h),
        (0x184D_2A50 <= le32(h) && le32(h) <= 0x184D_2A5F) == skippable_frame(h),
{
}

fn is_zstd(head: &[u8]) -> (result: bool)
    ensures
        result == (data_frame(head@) || skippable_frame(head@)),
        head@.len() < 4 ==> !result,
        head@.len() >= 4 ==> (result == (le32(head@) == 0xFD2F_B528 || (0x184D_2A50 <= le32(head@) && le32(head@) <= 0x184D_2A5F))),
{
/* EXECUTABLE_BODY */
}

fn main() {
    assert(FRAME_MAGIC == 0xFD2F_B528u32);
    assert(SKIPPABLE_MAGIC == 0x184D_2A50u32);
    let empty: [u8; 0] = [];
    let r = is_zstd(&empty);
    assert(!r);
    let three = [0x28u8, 0xb5, 0x2f];
    let r = is_zstd(&three);
    assert(!r);
    let frame = [0x28u8, 0xb5, 0x2f, 0xfd];
    let r = is_zstd(&frame);
    assert(r);
    let frame_more = [0x28u8, 0xb5, 0x2f, 0xfd, 0x00];
    let r = is_zstd(&frame_more);
    assert(r);
    let first_skip = [0x50u8, 0x2a, 0x4d, 0x18];
    let r = is_zstd(&first_skip);
    assert(r);
    let last_skip = [0x5fu8, 0x2a, 0x4d, 0x18];
    let r = is_zstd(&last_skip);
    assert(r);
    let below_skip = [0x4fu8, 0x2a, 0x4d, 0x18];
    let r = is_zstd(&below_skip);
    assert(!r);
    let above_skip = [0x60u8, 0x2a, 0x4d, 0x18];
    let r = is_zstd(&above_skip);
    assert(!r);
    let gzip = [0x1fu8, 0x8b, 0x08, 0x00];
    let r = is_zstd(&gzip);
    assert(!r);
    let big_endian = [0xfdu8, 0x2f, 0xb5, 0x28];
    let r = is_zstd(&big_endian);
    assert(!r);
}

}
