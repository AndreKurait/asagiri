use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// The four big-endian bytes of a u32 read back as a number.
spec fn be_value(a: u8, b: u8, c: u8, d: u8) -> int {
    a as int * 16777216 + b as int * 65536 + c as int * 256 + d as int
}

// Shifting and truncating to bytes splits a u32 into its base-256 digits.
proof fn lemma_be(n: u32)
    ensures
        ((n >> 24u32) as u8) as int == n as int / 16777216,
        ((n >> 16u32) as u8) as int == (n as int / 65536) % 256,
        ((n >> 8u32) as u8) as int == (n as int / 256) % 256,
        (n as u8) as int == n as int % 256,
        be_value((n >> 24u32) as u8, (n >> 16u32) as u8, (n >> 8u32) as u8, n as u8) == n as int,
{
    assert(((n >> 24u32) as u8) as u32 == n / 16777216u32) by (bit_vector);
    assert(((n >> 16u32) as u8) as u32 == (n / 65536u32) % 256u32) by (bit_vector);
    assert(((n >> 8u32) as u8) as u32 == (n / 256u32) % 256u32) by (bit_vector);
    assert((n as u8) as u32 == n % 256u32) by (bit_vector);
    assert(n == (n / 16777216u32) * 16777216u32 + ((n / 65536u32) % 256u32) * 65536u32
        + ((n / 256u32) % 256u32) * 256u32 + n % 256u32) by (bit_vector);
}

// Masking with 0xffff_ffff keeps the value modulo 2^32.
proof fn lemma_low_bits(len: u64)
    ensures
        (len & 0xffff_ffffu64) <= 0xffff_ffffu64,
        (len & 0xffff_ffffu64) as int == len as int % 4294967296,
{
    assert((len & 0xffff_ffffu64) <= 0xffff_ffffu64) by (bit_vector);
    assert((len & 0xffff_ffffu64) == len % 0x1_0000_0000u64) by (bit_vector);
}

fn mux_header(stream: u8, len: usize) -> (result: [u8; 8])
    ensures
        result@[0] == stream,
        result@[1] == 0u8,
        result@[2] == 0u8,
        result@[3] == 0u8,
        be_value(result@[4], result@[5], result@[6], result@[7]) == len as int % 4294967296,
        len <= u32::MAX ==> be_value(result@[4], result@[5], result@[6], result@[7]) == len as int,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let empty = mux_header(1, 0);
    assert(empty@[0] == 1u8 && empty@[4] == 0u8 && empty@[5] == 0u8 && empty@[6] == 0u8 && empty@[7] == 0u8);
    let small = mux_header(2, 0x0102);
    assert(small@[0] == 2u8 && small@[1] == 0u8 && small@[4] == 0u8 && small@[5] == 0u8 && small@[6] == 1u8 && small@[7] == 2u8);
    let big = mux_header(0, 0x0a0b0c0d);
    assert(big@[4] == 10u8 && big@[5] == 11u8 && big@[6] == 12u8 && big@[7] == 13u8);
    let full = mux_header(1, 0xffff_ffff);
    assert(full@[4] == 255u8 && full@[5] == 255u8 && full@[6] == 255u8 && full@[7] == 255u8);
}

}
