use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// Together these pin the result to min(first newline + 1, rest.len(), MAX_LINE):
// no newline before the last byte of the piece, and the piece stops at the
// end of the input, at MAX_LINE, or right after a newline.
fn piece_len(rest: &[u8]) -> (result: usize)
    ensures
        result <= rest@.len(),
        result <= MAX_LINE,
        rest@.len() > 0 ==> result >= 1,
        forall|i: int| 0 <= i && i + 1 < result ==> #[trigger] rest@[i] != b'\n',
        result == rest@.len() || result == MAX_LINE || rest@[result - 1] == b'\n',
{
/* EXECUTABLE_BODY */
}

fn main() {
    assert(MAX_LINE == 16384);
    let empty: [u8; 0] = [];
    let n = piece_len(&empty);
    assert(n == 0);
    let lines: [u8; 4] = [b'a', b'\n', b'b', b'b'];
    let n = piece_len(&lines);
    assert(lines@[1] == b'\n');
    assert(n == 2);
    let newline: [u8; 2] = [b'\n', b'\n'];
    let n = piece_len(&newline);
    assert(n == 1);
    let tail: [u8; 3] = [b'c', b'c', b'c'];
    let n = piece_len(&tail);
    assert(tail@[0] != b'\n' && tail@[1] != b'\n');
    assert(n == 3);
    let long = [b'x'; 16394];
    let n = piece_len(&long);
    assert(n <= 16384);
    assert(long@[n - 1] == b'x');
    assert(n == 16384);
}

}
