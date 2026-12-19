use vstd::prelude::*;

verus! {

// Kept by the trim: an ASCII letter, digit or '-'.
spec fn kept(b: u8) -> bool {
    (b'0' <= b <= b'9') || (b'A' <= b <= b'Z') || (b'a' <= b <= b'z') || b == b'-'
}

// What position `at` of a device code holds: '-' in the middle, else an
// uppercase letter or a digit.
spec fn code_byte(b: u8, at: int) -> bool {
    if at == 4 { b == b'-' } else { (b'0' <= b <= b'9') || (b'A' <= b <= b'Z') }
}

// Nothing in [from, to) survives the trim.
spec fn trimmed_away(w: Seq<u8>, from: int, to: int) -> bool {
    forall|i: int| from <= i < to ==> !kept(#[trigger] w[i])
}

// The nine bytes from `start` are a device code.
spec fn code_at(w: Seq<u8>, start: int) -> bool {
    0 <= start && start + 9 <= w.len() && forall|j: int| 0 <= j < 9 ==> code_byte(#[trigger] w[start + j], j)
}

// The word, trimmed at both ends, is the nine bytes from `start`, and they are a code.
spec fn trims_to_code(w: Seq<u8>, start: int) -> bool {
    code_at(w, start) && trimmed_away(w, 0, start) && trimmed_away(w, start + 9, w.len() as int)
}

// The trim leaves exactly [start, end): so a word that trims to a code at `s` has s == start, s + 9 == end.
proof fn only_candidate(w: Seq<u8>, start: int, end: int, s: int)
    requires
        0 <= start <= end <= w.len(),
        trimmed_away(w, 0, start),
        start == w.len() || kept(w[start]),
        trimmed_away(w, end, w.len() as int),
        end == start || kept(w[end - 1]),
        trims_to_code(w, s),
    ensures
        s == start,
        s + 9 == end,
{
    assert(code_byte(w[s + 0], 0));
    assert(code_byte(w[s + 8], 8));
    assert(w[s + 0] == w[s]);
    if s < start {
        assert(!kept(w[s]));
    } else if s > start {
        assert(!kept(w[start]));
    }
    if end > s + 9 {
        assert(!kept(w[end - 1]));
    } else if end < s + 9 {
        assert(!kept(w[s + 8]));
    }
}

// A byte that is not what position `at` must hold rules the code at `start` out.
proof fn wrong_byte(w: Seq<u8>, start: int, at: int)
    requires
        0 <= at < 9,
        0 <= start,
        start + 9 <= w.len(),
        !code_byte(w[start + at], at),
    ensures
        !code_at(w, start),
{
    if code_at(w, start) {
        assert(code_byte(w[start + at], at));
    }
}

fn device_code_range(word: &[u8]) -> (result: Option<(usize, usize)>)
    ensures
        match result {
            Some((start, end)) => end == start + 9 && trims_to_code(word@, start as int),
            None => forall|start: int| !trims_to_code(word@, start),
        },
{
/* EXECUTABLE_BODY */
}

fn main() {
    let framed: [u8; 12] = [b'(', b'W', b'D', b'J', b'B', b'-', b'M', b'J', b'H', b'T', b')', b'.'];
    assert forall|j: int| 0 <= j < 9 implies code_byte(#[trigger] framed@[1 + j], j) by {
        assert(0 <= j < 9);
    }
    assert(trimmed_away(framed@, 10, 12)) by {
        assert(!kept(framed@[10]) && !kept(framed@[11]));
    }
    assert(trims_to_code(framed@, 1));
    let found = device_code_range(&framed);
    match found {
        Some((start, end)) => {
            if start < 1 {
                assert(!code_byte(framed@[start as int + 0], 0));
            } else if start > 1 {
                assert(!kept(framed@[1]));
            }
            assert(start == 1 && end == 10);
        },
        None => {
            assert(!trims_to_code(framed@, 1));
        },
    }
    assert(found == Some((1usize, 10usize)));
    let lower: [u8; 9] = [b'a', b'b', b'c', b'd', b'-', b'e', b'f', b'g', b'h'];
    let found = device_code_range(&lower);
    if let Some((start, _)) = found {
        assert(start == 0);
        assert(!code_byte(lower@[0int + 0], 0));
    }
    assert(found == None::<(usize, usize)>);
    let moved: [u8; 9] = [b'A', b'B', b'C', b'D', b'E', b'-', b'F', b'G', b'H'];
    let found = device_code_range(&moved);
    if let Some((start, _)) = found {
        assert(start == 0);
        assert(!code_byte(moved@[0int + 4], 4));
    }
    assert(found == None::<(usize, usize)>);
    let long: [u8; 10] = [b'A', b'B', b'C', b'D', b'-', b'E', b'F', b'G', b'H', b'I'];
    let found = device_code_range(&long);
    if let Some((start, _)) = found {
        if start == 0 {
            assert(!trimmed_away(long@, 9, 10)) by {
                assert(kept(long@[9]));
            }
        } else {
            assert(start == 1);
            assert(!code_byte(long@[1int + 4], 4));
        }
    }
    assert(found == None::<(usize, usize)>);
    let empty: [u8; 0] = [];
    let found = device_code_range(&empty);
    assert(found == None::<(usize, usize)>);
}

}
