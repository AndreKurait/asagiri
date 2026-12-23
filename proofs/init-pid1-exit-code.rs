use vstd::prelude::*;

verus! {

// The low seven bits of a Linux wait status: 0 for a normal exit, 0x7f for
// a stopped or continued child, the terminating signal otherwise.
spec fn low_bits(status: i32) -> int {
    (status & 0x7f) as int
}

// The exit code a normal exit carries: bits 8 to 15 of the status.
spec fn exit_byte(status: i32) -> int {
    (((status as u32) >> 8u32) & 0xffu32) as int
}

fn exit_code(status: i32) -> (result: i32)
    ensures
        low_bits(status) == 0 ==> result as int == exit_byte(status),
        1 <= low_bits(status) <= 0x7e ==> result as int == 128 + low_bits(status),
        low_bits(status) == 0x7f ==> result == 1,
        0 <= result <= 255,
        low_bits(status) != 0 ==> 1 <= result <= 254,
{
/* EXECUTABLE_BODY */
}

fn main() {
    assert(768i32 & 0x7f == 0i32) by (bit_vector);
    assert((((768i32 as u32) >> 8u32) & 0xffu32) == 3u32) by (bit_vector);
    let exited = exit_code(768);
    assert(exited == 3);
    assert(0xff00i32 & 0x7f == 0i32) by (bit_vector);
    assert((((0xff00i32 as u32) >> 8u32) & 0xffu32) == 255u32) by (bit_vector);
    let max_exit = exit_code(0xff00);
    assert(max_exit == 255);
    assert(0i32 & 0x7f == 0i32) by (bit_vector);
    assert((((0i32 as u32) >> 8u32) & 0xffu32) == 0u32) by (bit_vector);
    let zero = exit_code(0);
    assert(zero == 0);
    // The sign bit is above the exit byte and does not change it.
    assert(-2147481856i32 & 0x7f == 0i32) by (bit_vector);
    assert((((-2147481856i32 as u32) >> 8u32) & 0xffu32) == 7u32) by (bit_vector);
    let high_bits = exit_code(-2147481856);
    assert(high_bits == 7);
    assert(15i32 & 0x7f == 15i32) by (bit_vector);
    let term = exit_code(15);
    assert(term == 143);
    assert(0x7ei32 & 0x7f == 0x7ei32) by (bit_vector);
    let highest_signal = exit_code(0x7e);
    assert(highest_signal == 254);
    // A core dump sets bit 7, which is not part of the signal number.
    assert(0x8bi32 & 0x7f == 11i32) by (bit_vector);
    let core_dumped = exit_code(0x8b);
    assert(core_dumped == 139);
    assert(0x137fi32 & 0x7f == 0x7fi32) by (bit_vector);
    let stopped = exit_code(0x137f);
    assert(stopped == 1);
    assert(0xffffi32 & 0x7f == 0x7fi32) by (bit_vector);
    let continued = exit_code(0xffff);
    assert(continued == 1);
    assert(-1i32 & 0x7f == 0x7fi32) by (bit_vector);
    let negative = exit_code(-1);
    assert(negative == 1);
}

}
