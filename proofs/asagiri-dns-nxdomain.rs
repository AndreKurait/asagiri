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

/// How much of the query the reply copies: through the first question, or
/// the header alone when there is none.
spec fn reply_end(q: Seq<u8>) -> int {
    match spec_question_end(q) {
        Some(e) => e,
        None => 12,
    }
}

/// The label walk only moves forward and stops inside the message.
proof fn lemma_labels_end_bounds(q: Seq<u8>, i: int)
    ensures
        labels_end(q, i) matches Some(z) ==> i <= z < q.len(),
    decreases q.len() - i,
{
    if 0 <= i < q.len() && q[i] != 0 && !(q[i] > 63 || i + 1 + q[i] >= q.len()) {
        lemma_labels_end_bounds(q, i + 1 + q[i]);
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
/* EXECUTABLE_BODY:question_end */
}

fn nxdomain_reply(query: &[u8], question_end: impl Fn(&[u8]) -> Option<usize>) -> (r: Vec<u8>)
    requires
        12 <= query@.len() <= isize::MAX,
        forall|x: &[u8]| x@.len() <= isize::MAX ==> question_end.requires((x,)),
        forall|x: &[u8], e: Option<usize>| question_end.ensures((x,), e) ==> (e matches Some(n) ==> spec_question_end(x@) == Some(n as int)) && (e is None ==> spec_question_end(x@) is None),
    ensures
        r@.len() == reply_end(query@),
        r@[0] == query@[0] && r@[1] == query@[1],
        r@[2] == 0x80 | (query@[2] & 0x79),
        r@[3] == 0x83,
        r@[4] == 0,
        r@[5] == (if reply_end(query@) > 12 { 1u8 } else { 0u8 }),
        forall|j: int| 6 <= j < 12 ==> r@[j] == 0,
        forall|j: int| 12 <= j < r@.len() ==> r@[j] == query@[j],
{
/* EXECUTABLE_BODY:nxdomain_reply */
}

fn main() {
    // "a." type A class IN: the question is copied, QDCOUNT is 1.
    let q: [u8; 19] = [0x12, 0x34, 1, 0, 0, 1, 0, 0, 0, 0, 0, 0, 1, 97, 0, 0, 1, 0, 1];
    let end = question_end(&q);
    proof {
        reveal_with_fuel(labels_end, 3);
    }
    assert(end == Some(19usize));
    let r = nxdomain_reply(&q, question_end);
    assert(r@.len() == 19);
    assert(r@[0] == 0x12 && r@[1] == 0x34);
    let ghost flags_in = q@[2];
    assert((0x80u8 | (flags_in & 0x79u8)) == 0x81u8) by (bit_vector)
        requires
            flags_in == 1u8,
    ;
    assert(r@[2] == 0x81);
    assert(r@[3] == 0x83 && r@[4] == 0 && r@[5] == 1 && r@[7] == 0);
    assert(r@[13] == 97 && r@[18] == 1);
    // QDCOUNT 256 with a first question: the reply claims exactly one.
    let many: [u8; 17] = [0x12, 0x34, 1, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 1];
    let r = nxdomain_reply(&many, question_end);
    assert(r@.len() == 17);
    assert(r@[4] == 0 && r@[5] == 1);
    // A header alone with counts set: the header, all counts zero.
    let header: [u8; 12] = [0x12, 0x34, 1, 0, 0, 0, 0, 2, 0, 3, 0, 4];
    let r = nxdomain_reply(&header, question_end);
    assert(r@.len() == 12);
    assert(r@[3] == 0x83 && r@[4] == 0 && r@[5] == 0 && r@[7] == 0 && r@[9] == 0 && r@[11] == 0);
    // A truncated question: the header alone.
    let cut: [u8; 18] = [0x12, 0x34, 1, 0, 0, 1, 0, 0, 0, 0, 0, 0, 1, 97, 0, 0, 1, 0];
    let r = nxdomain_reply(&cut, question_end);
    assert(r@.len() == 12);
    assert(r@[5] == 0);
    // OPCODE 2 with AA, TC and RD: opcode and RD kept, AA and TC cleared.
    let flags: [u8; 19] = [0x12, 0x34, 0x17, 0, 0, 1, 0, 0, 0, 0, 0, 0, 1, 97, 0, 0, 1, 0, 1];
    let r = nxdomain_reply(&flags, question_end);
    let ghost flags_in = flags@[2];
    assert((0x80u8 | (flags_in & 0x79u8)) == 0x91u8) by (bit_vector)
        requires
            flags_in == 0x17u8,
    ;
    assert(r@[2] == 0x91);
}

}
