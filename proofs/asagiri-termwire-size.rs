use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// One side: the page's number, or the default when it gave none, kept to 2..=1000.
spec fn side(given: Option<u64>, default: u64) -> int {
    let n = match given { Some(n) => n as int, None => default as int };
    if n < 2 { 2 } else if n > 1000 { 1000 } else { n }
}

fn terminal_size(cols: Option<u64>, rows: Option<u64>) -> (result: (u16, u16))
    ensures
        result.0 as int == side(cols, 80),
        result.1 as int == side(rows, 24),
        2 <= result.0 <= 1000,
        2 <= result.1 <= 1000,
        cols == None::<u64> ==> result.0 == 80,
        rows == None::<u64> ==> result.1 == 24,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let kept = terminal_size(Some(120), Some(40));
    assert(kept == (120u16, 40u16));
    let clamped = terminal_size(Some(0), Some(99999));
    assert(clamped == (2u16, 1000u16));
    let defaults = terminal_size(None, None);
    assert(defaults == (80u16, 24u16));
    let edges = terminal_size(Some(1), Some(1001));
    assert(edges == (2u16, 1000u16));
    let exact = terminal_size(Some(2), Some(1000));
    assert(exact == (2u16, 1000u16));
    let far = terminal_size(Some(u64::MAX), Some(65538));
    assert(far == (1000u16, 1000u16));
}

}
