use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// A UTF-8 continuation byte, 10xxxxxx: never the first byte of a character.
spec fn continuation(b: u8) -> bool {
    0x80 <= b <= 0xbf
}

// The smallest index at or above i that is the end or holds no continuation byte.
spec fn start_at_or_above(text: Seq<u8>, i: int) -> int
    decreases text.len() - i,
{
    if i >= text.len() {
        text.len() as int
    } else if continuation(text[i]) {
        start_at_or_above(text, i + 1)
    } else {
        i
    }
}

// The first index at or above i that holds a newline, or the end.
spec fn newline_at_or_above(text: Seq<u8>, i: int) -> int
    decreases text.len() - i,
{
    if i >= text.len() {
        text.len() as int
    } else if text[i] == 10 {
        i
    } else {
        newline_at_or_above(text, i + 1)
    }
}

// Where the kept end of the text starts: all of it when it fits; else, for the
// window that starts at the first character at or after len - max, just past
// the first newline from the byte before the window on (so a line the window
// starts is kept whole), or the window's start when there is none.
spec fn tail_start(text: Seq<u8>, max: int) -> int {
    if text.len() <= max {
        0
    } else {
        let from = start_at_or_above(text, text.len() - max);
        let newline = newline_at_or_above(text, from - 1);
        if newline < text.len() { newline + 1 } else { from }
    }
}

fn last_start(text: &[u8], max: usize) -> (result: usize)
    ensures
        result == tail_start(text@, max as int),
        result <= text@.len(),
        // At most max bytes are kept.
        text@.len() - result <= max,
        // The kept part starts at the start of the text, right after a newline,
        // at a character start, or is empty.
        result == 0 || result == text@.len() || text@[result - 1] == 10 || !continuation(text@[result as int]),
        // A cut text drops only the line it cut in the middle: no newline is
        // skipped from the byte before the window's start to the kept part.
        text@.len() > max ==> forall|k: int| start_at_or_above(text@, text@.len() - max) - 1 <= k < result - 1 ==> #[trigger] text@[k] != 10,
{
/* EXECUTABLE_BODY */
}

fn main() {
    // "first\nsecond\n" (13 bytes), as the log tail test reads it.
    let log = [b'f', b'i', b'r', b's', b't', 10u8, b's', b'e', b'c', b'o', b'n', b'd', 10u8];
    let whole = last_start(&log, 13);
    assert(whole == 0);
    reveal_with_fuel(start_at_or_above, 2);
    reveal_with_fuel(newline_at_or_above, 8);
    // The window "second\n" starts its line, so the line is kept.
    let seven = last_start(&log, 7);
    assert(seven == 6);
    // The window "econd\n" cuts "second": nothing whole is left.
    let six = last_start(&log, 6);
    assert(six == 13);
    // The window "t\nsecond\n" cuts "first": the part after its newline is kept.
    let nine = last_start(&log, 9);
    assert(nine == 6);
    // max 0 keeps nothing.
    let zero = last_start(&log, 0);
    assert(zero == 13);
    // "a\u{e9}b": c3 a9; a window that starts inside the character moves past it.
    let accent = [b'a', 0xc3u8, 0xa9u8, b'b'];
    let inside = last_start(&accent, 2);
    assert(inside == 3);
}

}
