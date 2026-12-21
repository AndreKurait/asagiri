use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

fn piece_len(file_off: u64, left: usize) -> (result: usize)
    ensures
        // Up to the next 64 KiB boundary of the file, or the rest of the read if that is shorter.
        result as int == if 65536 - file_off as int % 65536 <= left as int {
            65536 - file_off as int % 65536
        } else {
            left as int
        },
        result <= left,
        1 <= result <= 65536 || left == 0,
        // The piece ends exactly on a boundary, or at the end of the read.
        (file_off as int + result as int) % 65536 == 0 || result == left,
        // It never crosses a boundary: its first and last byte share a block.
        result > 0 ==> file_off as int / 65536 == (file_off as int + result as int - 1) / 65536,
{
/* EXECUTABLE_BODY */
}

fn main() {
    assert((64usize << 10usize) == 65536usize) by (bit_vector);
    assert(BLOCK == 65536usize);
    let aligned = piece_len(0, 1_048_576);
    assert(aligned == 65536usize);
    let inside = piece_len(65535, 1_048_576);
    assert(inside == 1usize);
    let next = piece_len(65536, 1_048_576);
    assert(next == 65536usize);
    let short = piece_len(10, 100);
    assert(short == 100usize);
    let exact = piece_len(10, 65526);
    assert(exact == 65526usize);
    let nothing = piece_len(123, 0);
    assert(nothing == 0usize);
    let far = piece_len(u64::MAX, 1_048_576);
    assert(far == 1usize);
}

}
