use vstd::prelude::*;

verus! {

/// A name read so far, `acc`, with one more label: the label alone for the
/// first one, otherwise after a dot.
spec fn joined(acc: Seq<u8>, label: Seq<u8>) -> Seq<u8> {
    if acc.len() == 0 { label } else { acc + seq![46u8] + label }
}

/// Walking the labels of a question name from offset `i` with `acc` read
/// before it: the whole name and the offset of the root label (the zero
/// byte), or `None` when a length byte is above 63 (a compression pointer
/// included) or a label or the root runs past the end.
spec fn labels(q: Seq<u8>, i: int, acc: Seq<u8>) -> Option<(Seq<u8>, int)>
    decreases q.len() - i,
{
    if i < 0 || i >= q.len() {
        None
    } else if q[i] == 0 {
        Some((acc, i))
    } else if q[i] > 63 || i + 1 + q[i] > q.len() {
        None
    } else {
        labels(q, i + 1 + q[i], joined(acc, q.subrange(i + 1, i + 1 + q[i])))
    }
}

/// The first question: QDCOUNT exactly 1, the name from offset 12, then
/// QTYPE (big-endian) and QCLASS inside the message; the name, QTYPE and the
/// offset just past QCLASS.
spec fn spec_question(q: Seq<u8>) -> Option<(Seq<u8>, int, int)> {
    if q.len() < 6 || q[4] != 0 || q[5] != 1 {
        None
    } else {
        match labels(q, 12, Seq::<u8>::empty()) {
            Some((name, root)) => if root + 5 <= q.len() {
                Some((name, q[root + 1] as int * 256 + q[root + 2] as int, root + 5))
            } else {
                None
            },
            None => None,
        }
    }
}

fn question_parts(q: &[u8]) -> (result: Option<(Vec<u8>, u16, usize)>)
    requires
        q@.len() <= isize::MAX,
    ensures
        result matches Some((name, qtype, end)) ==> spec_question(q@) == Some((name@, qtype as int, end as int)),
        result is None ==> spec_question(q@) is None,
        result matches Some((name, qtype, end)) ==> 17 <= end <= q@.len(),
{
/* EXECUTABLE_BODY */
}

fn main() {
    // Header, one label "www", the root, type A, class IN.
    let www: [u8; 21] = [0x12, 0x34, 1, 0, 0, 1, 0, 0, 0, 0, 0, 0, 3, 119, 119, 119, 0, 0, 1, 0, 1];
    let r = question_parts(&www);
    proof {
        reveal_with_fuel(labels, 3);
        assert(www@.subrange(13, 16) =~= seq![119u8, 119u8, 119u8]);
    }
    assert(r matches Some((name, qtype, end)) && name@ == seq![119u8, 119u8, 119u8] && qtype == 1 && end == 21);
    // "a.b", type AAAA: the labels are joined by one dot.
    let ab: [u8; 22] = [0x12, 0x34, 1, 0, 0, 1, 0, 0, 0, 0, 0, 0, 1, 97, 1, 98, 0, 0, 28, 0, 1, 9];
    let r = question_parts(&ab);
    proof {
        reveal_with_fuel(labels, 4);
        assert(ab@.subrange(13, 14) =~= seq![97u8]);
        assert(ab@.subrange(15, 16) =~= seq![98u8]);
        assert(seq![97u8] + seq![46u8] + seq![98u8] =~= seq![97u8, 46u8, 98u8]);
    }
    assert(r matches Some((name, qtype, end)) && name@ == seq![97u8, 46u8, 98u8] && qtype == 28 && end == 21);
    // The root name alone: the smallest question, the name empty.
    let root: [u8; 17] = [0x12, 0x34, 1, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 1, 2, 0, 1];
    let r = question_parts(&root);
    assert(r matches Some((name, qtype, end)) && name@.len() == 0 && qtype == 258 && end == 17);
    // QCLASS missing, or half of it.
    let r = question_parts(&www[..20]);
    proof { reveal_with_fuel(labels, 3); }
    assert(r is None);
    let r = question_parts(&www[..19]);
    proof { reveal_with_fuel(labels, 3); }
    assert(r is None);
    // A cut header; a header with no name.
    let r = question_parts(&www[..5]);
    assert(r is None);
    let r = question_parts(&www[..12]);
    assert(r is None);
    // QDCOUNT 0 or 2.
    let none: [u8; 17] = [0x12, 0x34, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 1];
    let r = question_parts(&none);
    assert(r is None);
    let two: [u8; 17] = [0x12, 0x34, 1, 0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 1];
    let r = question_parts(&two);
    assert(r is None);
    let high: [u8; 17] = [0x12, 0x34, 1, 0, 1, 1, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 1];
    let r = question_parts(&high);
    assert(r is None);
    // A compression pointer (0xc0) and a 64-byte label length are refused.
    let pointer: [u8; 18] = [0x12, 0x34, 1, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0xc0, 12, 0, 1, 0, 1];
    let r = question_parts(&pointer);
    assert(r is None);
    let label_64: [u8; 18] = [0x12, 0x34, 1, 0, 0, 1, 0, 0, 0, 0, 0, 0, 64, 97, 0, 1, 0, 1];
    let r = question_parts(&label_64);
    assert(r is None);
    // A label running past the end.
    let cut: [u8; 14] = [0x12, 0x34, 1, 0, 0, 1, 0, 0, 0, 0, 0, 0, 3, 119];
    let r = question_parts(&cut);
    assert(r is None);
}

}
