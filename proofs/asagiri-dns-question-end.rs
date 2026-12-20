use vstd::prelude::*;

verus! {

/// Walking the labels of a question name from offset `i`: the offset of the
/// root label (the zero byte), or `None` when a length byte is above 63 (a
/// compression pointer included) or the name runs past the end.
spec fn labels_end(q: Seq<u8>, i: int) -> Option<int>
    decreases q.len() - i,
{
    if i < 0 || i >= q.len() {
        None
    } else if q[i] == 0 {
        Some(i)
    } else if q[i] > 63 || i + 1 + q[i] >= q.len() {
        None
    } else {
        labels_end(q, i + 1 + q[i])
    }
}

/// The offset just past the first question: a 12-byte header with a nonzero
/// QDCOUNT, the name, then the four bytes of QTYPE and QCLASS.
spec fn spec_question_end(q: Seq<u8>) -> Option<int> {
    if q.len() < 12 || q[4] as int * 256 + q[5] as int == 0 {
        None
    } else {
        match labels_end(q, 12) {
            Some(z) => if z + 5 <= q.len() { Some(z + 5) } else { None },
            None => None,
        }
    }
}

fn question_end(q: &[u8]) -> (result: Option<usize>)
    requires
        q@.len() <= isize::MAX,
    ensures
        result matches Some(e) ==> spec_question_end(q@) == Some(e as int),
        result is None ==> spec_question_end(q@) is None,
        result matches Some(e) ==> 17 <= e <= q@.len(),
{
/* EXECUTABLE_BODY */
}

fn main() {
    // A header alone, or shorter, has no question.
    let short: [u8; 11] = [0x12, 0x34, 1, 0, 0, 1, 0, 0, 0, 0, 0];
    let r = question_end(&short);
    assert(r is None);
    // "a." type A class IN: ends at 12 + 2 + 1 + 4.
    let one: [u8; 19] = [0x12, 0x34, 1, 0, 0, 1, 0, 0, 0, 0, 0, 0, 1, 97, 0, 0, 1, 0, 1];
    let r = question_end(&one);
    proof {
        reveal_with_fuel(labels_end, 3);
    }
    assert(r == Some(19usize));
    // The root name alone: the smallest question.
    let root: [u8; 17] = [0x12, 0x34, 1, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 1];
    let r = question_end(&root);
    assert(r == Some(17usize));
    // QDCOUNT 0.
    let none: [u8; 17] = [0x12, 0x34, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 1];
    let r = question_end(&none);
    assert(r is None);
    // QDCOUNT 256 still has a first question.
    let many: [u8; 17] = [0x12, 0x34, 1, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 1];
    let r = question_end(&many);
    assert(r == Some(17usize));
    // One byte of QCLASS missing.
    let cut: [u8; 18] = [0x12, 0x34, 1, 0, 0, 1, 0, 0, 0, 0, 0, 0, 1, 97, 0, 0, 1, 0];
    let r = question_end(&cut);
    assert(r is None);
    // A compression pointer (0xc0) is not a label.
    let pointer: [u8; 18] = [0x12, 0x34, 1, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0xc0, 12, 0, 1, 0, 1];
    let r = question_end(&pointer);
    assert(r is None);
    // A label of 63 bytes is allowed; its length byte is followed by 63 bytes.
    let label_63: [u8; 81] = [
        0x12, 0x34, 1, 0, 0, 1, 0, 0, 0, 0, 0, 0, 63,
        97, 97, 97, 97, 97, 97, 97, 97, 97, 97, 97, 97, 97, 97, 97, 97, 97, 97, 97, 97, 97,
        97, 97, 97, 97, 97, 97, 97, 97, 97, 97, 97, 97, 97, 97, 97, 97, 97, 97, 97, 97, 97,
        97, 97, 97, 97, 97, 97, 97, 97, 97, 97, 97, 97, 97, 97, 97, 97, 97, 97, 97, 97, 97,
        0, 0, 1, 0, 1,
    ];
    let r = question_end(&label_63);
    assert(r == Some(81usize));
    // A label of 64 bytes is refused.
    let label_64: [u8; 82] = [
        0x12, 0x34, 1, 0, 0, 1, 0, 0, 0, 0, 0, 0, 64,
        97, 97, 97, 97, 97, 97, 97, 97, 97, 97, 97, 97, 97, 97, 97, 97, 97, 97, 97, 97, 97,
        97, 97, 97, 97, 97, 97, 97, 97, 97, 97, 97, 97, 97, 97, 97, 97, 97, 97, 97, 97, 97,
        97, 97, 97, 97, 97, 97, 97, 97, 97, 97, 97, 97, 97, 97, 97, 97, 97, 97, 97, 97, 97,
        97,
        0, 0, 1, 0, 1,
    ];
    let r = question_end(&label_64);
    assert(r is None);
}

}
