use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

/// The number four bytes stand for, least significant first.
spec fn le_value(b0: u8, b1: u8, b2: u8, b3: u8) -> int {
    b0 as int + 256 * (b1 as int) + 65536 * (b2 as int) + 16777216 * (b3 as int)
}

/// `p` rounded up to a multiple of 4.
spec fn aligned4(p: int) -> int {
    if p % 4 == 0 { p } else { p + 4 - p % 4 }
}

/// Where the text starts: after the 4-aligned 32-bit length, or after the one-byte length.
spec fn text_start(pos: int, wide: bool) -> int {
    if wide { aligned4(pos) + 4 } else { pos + 1 }
}

/// The length the buffer gives, once the length bytes are inside it.
spec fn text_size(buf: Seq<u8>, pos: int, le: bool, wide: bool) -> int {
    if wide {
        wide_length(buf, pos, le) as int
    } else {
        buf[pos] as int
    }
}

/// The 32-bit length of a string (never negative, so the `as nat` changes nothing).
/// Opaque: the body relates it to the word it reads once, in
/// asagiri-systemd-text-span-words.txt; elsewhere only its sign matters.
#[verifier::opaque]
spec fn wide_length(buf: Seq<u8>, pos: int, le: bool) -> nat {
    let a = aligned4(pos);
    if le { le_value(buf[a], buf[a + 1], buf[a + 2], buf[a + 3]) as nat } else { le_value(buf[a + 3], buf[a + 2], buf[a + 1], buf[a]) as nat }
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

fn text_span(buf: &[u8], pos: usize, le: bool, wide: bool) -> (result: Result<(usize, usize), ReadFault>)
    ensures
        // The length itself does not fit: truncated.
        text_start(pos as int, wide) > buf@.len() ==> result == Err::<(usize, usize), ReadFault>(ReadFault::Truncated),
        // The text or its NUL does not fit: truncated.
        text_start(pos as int, wide) <= buf@.len()
            && text_start(pos as int, wide) + text_size(buf@, pos as int, le, wide) + 1 > buf@.len()
            ==> result == Err::<(usize, usize), ReadFault>(ReadFault::Truncated),
        // It fits: the exact span, or unterminated when the byte after it is not NUL.
        text_start(pos as int, wide) + text_size(buf@, pos as int, le, wide) + 1 <= buf@.len()
            ==> {
                let start = text_start(pos as int, wide);
                let end = start + text_size(buf@, pos as int, le, wide);
                if buf@[end] == 0u8 {
                    result == Ok::<(usize, usize), ReadFault>((start as usize, end as usize))
                } else {
                    result == Err::<(usize, usize), ReadFault>(ReadFault::Unterminated)
                }
            },
        // What the reader relies on: the span and its NUL lie inside the buffer, after `pos`.
        match result {
            Ok((start, end)) => pos < start && start <= end && end < buf@.len() && buf@[end as int] == 0u8,
            Err(_) => true,
        },
{
/* EXECUTABLE_BODY */
}

fn main() {
    proof {
        reveal(wide_length);
    }
    // "ab" as a string at offset 1 (length aligned to 4), little- and big-endian.
    let little: [u8; 11] = [9, 0, 0, 0, 2, 0, 0, 0, 97, 98, 0];
    let read = text_span(&little, 1, true, true);
    assert(read == Ok::<(usize, usize), ReadFault>((8usize, 10usize)));
    let big: [u8; 11] = [9, 0, 0, 0, 0, 0, 0, 2, 97, 98, 0];
    let read_big = text_span(&big, 4, false, true);
    assert(read_big == Ok::<(usize, usize), ReadFault>((8usize, 10usize)));
    // The NUL is missing, or replaced.
    let read_short = text_span(&little[..10], 0, true, true);
    assert(read_short == Err::<(usize, usize), ReadFault>(ReadFault::Truncated));
    let open: [u8; 7] = [1, 0, 0, 0, 97, 98, 0];
    let unterminated = text_span(&open, 0, true, true);
    assert(unterminated == Err::<(usize, usize), ReadFault>(ReadFault::Unterminated));
    // A length that claims nearly 4 GiB.
    let huge: [u8; 8] = [255, 255, 255, 255, 0, 0, 0, 0];
    let refused = text_span(&huge, 0, true, true);
    assert(refused == Err::<(usize, usize), ReadFault>(ReadFault::Truncated));
    // Alignment runs off the end.
    let tail: [u8; 3] = [0, 0, 0];
    let off_end = text_span(&tail, 1, true, true);
    assert(off_end == Err::<(usize, usize), ReadFault>(ReadFault::Truncated));
    // A signature "s" right at the start, and the empty signature.
    let sig: [u8; 3] = [1, 115, 0];
    let read_sig = text_span(&sig, 0, true, false);
    assert(read_sig == Ok::<(usize, usize), ReadFault>((1usize, 2usize)));
    let none: [u8; 2] = [0, 0];
    let empty_sig = text_span(&none, 0, true, false);
    assert(empty_sig == Ok::<(usize, usize), ReadFault>((1usize, 1usize)));
    let empty: [u8; 0] = [];
    let nothing = text_span(&empty, 0, true, false);
    assert(nothing == Err::<(usize, usize), ReadFault>(ReadFault::Truncated));
    let past = text_span(&sig, usize::MAX, true, true);
    assert(past == Err::<(usize, usize), ReadFault>(ReadFault::Truncated));
}

}
