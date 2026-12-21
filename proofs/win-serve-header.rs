use vstd::prelude::*;

verus! {

/// The u32 that the four bytes of `s` from `o` spell big-endian, as
/// `u32::from_be_bytes` (read_frame, crates/asagiri/src/bridge.rs) reads it.
spec fn be32(s: Seq<u8>, o: int) -> int {
    s[o] as int * 0x1000000 + s[o + 1] as int * 0x10000 + s[o + 2] as int * 0x100 + s[o + 3] as int
}

/// Shifting a u32 right by 24, 16, 8 and 0 and keeping the low byte gives
/// its big-endian bytes.
proof fn lemma_be32(x: u32)
    ensures
        ((x >> 24u32) as u8) as int == x as int / 0x1000000,
        ((x >> 16u32) as u8) as int == (x as int / 0x10000) % 0x100,
        ((x >> 8u32) as u8) as int == (x as int / 0x100) % 0x100,
        (x as u8) as int == x as int % 0x100,
        ((x >> 24u32) as u8) as int * 0x1000000 + ((x >> 16u32) as u8) as int * 0x10000
            + ((x >> 8u32) as u8) as int * 0x100 + (x as u8) as int == x as int,
{
    assert(((x >> 24u32) as u8) as u32 == x / 0x1000000) by (bit_vector);
    assert(((x >> 16u32) as u8) as u32 == (x / 0x10000) % 0x100) by (bit_vector);
    assert(((x >> 8u32) as u8) as u32 == (x / 0x100) % 0x100) by (bit_vector);
    assert((x as u8) as u32 == x % 0x100) by (bit_vector);
    assert((x / 0x1000000) * 0x1000000 + ((x / 0x10000) % 0x100) * 0x10000 + ((x / 0x100) % 0x100) * 0x100 + x % 0x100 == x)
        by (nonlinear_arith);
}

/// The low 32 bits of a length.
spec fn low32(len: usize) -> int {
    len as int % 0x1_0000_0000
}

/// `len as u32` keeps the low 32 bits.
proof fn lemma_low32(len: usize)
    ensures
        (len as u32) as int == low32(len),
{
    let w = len as u64;
    assert((w as u32) as u64 == w % 0x1_0000_0000) by (bit_vector);
    assert((len as u32) == (w as u32));
}

/* EXECUTABLE_ITEMS */

fn header(kind: u8, id: u32, len: usize) -> (result: [u8; 9])
    ensures
        result@.len() == 9,
        result@[0] == kind,
        result@[1] as int == id as int / 0x1000000,
        result@[2] as int == (id as int / 0x10000) % 0x100,
        result@[3] as int == (id as int / 0x100) % 0x100,
        result@[4] as int == id as int % 0x100,
        be32(result@, 1) == id as int,
        result@[5] as int == low32(len) / 0x1000000,
        result@[6] as int == (low32(len) / 0x10000) % 0x100,
        result@[7] as int == (low32(len) / 0x100) % 0x100,
        result@[8] as int == low32(len) % 0x100,
        be32(result@, 5) == low32(len),
        len <= u32::MAX ==> be32(result@, 5) == len as int,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let data = header(2, 7, 3);
    assert(data@ =~= seq![2u8, 0, 0, 0, 7, 0, 0, 0, 3]);
    let ack = header(5, 0, 0);
    assert(ack@ =~= seq![5u8, 0, 0, 0, 0, 0, 0, 0, 0]);
    let max_frame = header(2, 0x01020304, 0x10_0000);
    assert(max_frame@ =~= seq![2u8, 1, 2, 3, 4, 0, 0x10, 0, 0]);
    let largest = header(4, u32::MAX, 0xffff_ffff);
    assert(largest@ =~= seq![4u8, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff]);
}

}
