use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

/// The number four bytes stand for, least significant first.
spec fn le_value(b0: u8, b1: u8, b2: u8, b3: u8) -> int {
    b0 as int + 256 * (b1 as int) + 65536 * (b2 as int) + 16777216 * (b3 as int)
}

/// The number four bytes of a message stand for in its byte order.
spec fn word(fixed: [u8; 16], at: int, le: bool) -> int {
    if le {
        le_value(fixed[at], fixed[at + 1], fixed[at + 2], fixed[at + 3])
    } else {
        le_value(fixed[at + 3], fixed[at + 2], fixed[at + 1], fixed[at])
    }
}

/// The header field array padded to the next multiple of 8.
spec fn padded(fields: int) -> int {
    if fields % 8 == 0 { fields } else { fields + 8 - fields % 8 }
}

proof fn lemma_words(b0: u8, b1: u8, b2: u8, b3: u8)
    ensures
        ((b0 as u32) | ((b1 as u32) << 8u32) | ((b2 as u32) << 16u32) | ((b3 as u32) << 24u32)) as int
            == le_value(b0, b1, b2, b3),
        (((b0 as u32) << 24u32) | ((b1 as u32) << 16u32) | ((b2 as u32) << 8u32) | (b3 as u32)) as int
            == le_value(b3, b2, b1, b0),
{
    let (x0, x1, x2, x3) = (b0 as u32, b1 as u32, b2 as u32, b3 as u32);
    assert(x0 < 256 && x1 < 256 && x2 < 256 && x3 < 256);
    assert(x0 < 256u32 && x1 < 256u32 && x2 < 256u32 && x3 < 256u32 ==>
        (x0 | (x1 << 8u32) | (x2 << 16u32) | (x3 << 24u32)) == x0 + 256u32 * x1 + 65536u32 * x2 + 16777216u32 * x3) by (bit_vector);
    assert(x0 < 256u32 && x1 < 256u32 && x2 < 256u32 && x3 < 256u32 ==>
        ((x0 << 24u32) | (x1 << 16u32) | (x2 << 8u32) | x3) == x3 + 256u32 * x2 + 65536u32 * x1 + 16777216u32 * x0) by (bit_vector);
}

// The body start the code computes for `fields` bytes of header fields: the
// padded length, a multiple of 8 less than 8 past the fields. Stated apart
// so that the body does not search for these facts about `%` itself.
proof fn lemma_padded(fields: int)
    requires
        0 <= fields,
    ensures
        fields + (8 - fields % 8) % 8 == padded(fields),
        (fields + (8 - fields % 8) % 8) % 8 == 0,
        fields <= fields + (8 - fields % 8) % 8 < fields + 8,
        fields <= 65536 ==> fields + (8 - fields % 8) % 8 <= 65536,
{
    let r = fields % 8;
    assert(0 <= r < 8);
    assert(fields == 8 * (fields / 8) + r);
    if r == 0 {
        assert((8 - r) % 8 == 0);
    } else {
        assert((8 - r) % 8 == 8 - r);
        assert(fields + 8 - r == 8 * (fields / 8 + 1));
    }
}

fn header_lengths(fixed: &[u8; 16]) -> (result: Result<(bool, usize, usize, usize), HeaderFault>)
    ensures
        // The byte order comes first; nothing else is read under an unknown one.
        fixed[0] != 108u8 && fixed[0] != 66u8 ==> result == Err::<(bool, usize, usize, usize), HeaderFault>(HeaderFault::Endian(fixed[0])),
        (fixed[0] == 108u8 || fixed[0] == 66u8) && fixed[3] != 1u8
            ==> result == Err::<(bool, usize, usize, usize), HeaderFault>(HeaderFault::Version(fixed[3])),
        // Oversized lengths are refused, with the lengths read.
        (fixed[0] == 108u8 || fixed[0] == 66u8) && fixed[3] == 1u8
            && (word(*fixed, 12, fixed[0] == 108u8) > 65536 || word(*fixed, 4, fixed[0] == 108u8) > 4194304)
            ==> result == Err::<(bool, usize, usize, usize), HeaderFault>(HeaderFault::TooLarge(
                word(*fixed, 12, fixed[0] == 108u8) as usize, word(*fixed, 4, fixed[0] == 108u8) as usize)),
        // Otherwise the byte order and the exact lengths, the body at the
        // fields padded to 8 bytes, and the whole rest of the message.
        (fixed[0] == 108u8 || fixed[0] == 66u8) && fixed[3] == 1u8
            && word(*fixed, 12, fixed[0] == 108u8) <= 65536 && word(*fixed, 4, fixed[0] == 108u8) <= 4194304
            ==> result == Ok::<(bool, usize, usize, usize), HeaderFault>((fixed[0] == 108u8,
                word(*fixed, 12, fixed[0] == 108u8) as usize,
                padded(word(*fixed, 12, fixed[0] == 108u8)) as usize,
                (padded(word(*fixed, 12, fixed[0] == 108u8)) + word(*fixed, 4, fixed[0] == 108u8)) as usize)),
        // What the reader relies on: no oversize allocation, an 8-aligned body inside the rest.
        match result {
            Ok((_, fields, start, total)) => fields <= start && start % 8 == 0 && start < fields + 8
                && start <= total && total <= 65536 + 4194304,
            Err(_) => true,
        },
{
/* EXECUTABLE_BODY */
}

fn main() {
    // A little-endian reply: body 4 bytes, fields 0x2d = 45 bytes.
    let little: [u8; 16] = [108, 2, 1, 1, 4, 0, 0, 0, 7, 0, 0, 0, 45, 0, 0, 0];
    let read = header_lengths(&little);
    assert(read == Ok::<(bool, usize, usize, usize), HeaderFault>((true, 45usize, 48usize, 52usize)));
    // The same lengths big-endian.
    let big: [u8; 16] = [66, 2, 1, 1, 0, 0, 0, 4, 0, 0, 0, 7, 0, 0, 0, 45];
    let read_big = header_lengths(&big);
    assert(read_big == Ok::<(bool, usize, usize, usize), HeaderFault>((false, 45usize, 48usize, 52usize)));
    // Exactly the limits, and an aligned field array.
    let limits: [u8; 16] = [108, 1, 0, 1, 0, 0, 64, 0, 1, 0, 0, 0, 0, 0, 1, 0];
    let at_limits = header_lengths(&limits);
    assert(at_limits == Ok::<(bool, usize, usize, usize), HeaderFault>((true, 65536usize, 65536usize, 4259840usize)));
    // One more field byte than accepted.
    let fields_over: [u8; 16] = [108, 1, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 1, 0, 1, 0];
    let too_many = header_lengths(&fields_over);
    assert(too_many == Err::<(bool, usize, usize, usize), HeaderFault>(HeaderFault::TooLarge(65537usize, 0usize)));
    // One more body byte than accepted.
    let body_over: [u8; 16] = [108, 1, 0, 1, 1, 0, 64, 0, 1, 0, 0, 0, 0, 0, 0, 0];
    let too_long = header_lengths(&body_over);
    assert(too_long == Err::<(bool, usize, usize, usize), HeaderFault>(HeaderFault::TooLarge(0usize, 4194305usize)));
    // The largest lengths a message can claim.
    let huge: [u8; 16] = [66, 1, 0, 1, 255, 255, 255, 255, 1, 0, 0, 0, 255, 255, 255, 255];
    let refused = header_lengths(&huge);
    assert(refused == Err::<(bool, usize, usize, usize), HeaderFault>(HeaderFault::TooLarge(4294967295usize, 4294967295usize)));
    let bad_order: [u8; 16] = [0, 1, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0];
    let unknown = header_lengths(&bad_order);
    assert(unknown == Err::<(bool, usize, usize, usize), HeaderFault>(HeaderFault::Endian(0u8)));
    let version_two: [u8; 16] = [108, 1, 0, 2, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0];
    let version = header_lengths(&version_two);
    assert(version == Err::<(bool, usize, usize, usize), HeaderFault>(HeaderFault::Version(2u8)));
}

}
