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

/// A standard query with one well-formed question: a header that is a
/// query (QR 0) with OPCODE QUERY (so byte 2 is below 8), QDCOUNT 1,
/// ANCOUNT 0, and a first question that ends inside the message.
spec fn spec_is_query(q: Seq<u8>) -> bool {
    &&& q.len() >= 12
    &&& q[2] < 8
    &&& q[4] == 0 && q[5] == 1
    &&& q[6] == 0 && q[7] == 0
    &&& spec_question_end(q) is Some
}

/// QR is the top bit of byte 2 and OPCODE the four below it: both zero
/// exactly when the byte is below 8.
proof fn lemma_query_bits(x: u8)
    ensures
        ((x & 0x80u8) == 0 && ((x >> 3u8) & 0x0fu8) == 0) == (x < 8u8),
{
    assert(((x & 0x80u8) == 0 && ((x >> 3u8) & 0x0fu8) == 0) == (x < 8u8)) by (bit_vector);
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

fn standard_query(q: &[u8], question_end: impl Fn(&[u8]) -> Option<usize>) -> (result: bool)
    requires
        q@.len() <= isize::MAX,
        forall|x: &[u8]| x@.len() <= isize::MAX ==> question_end.requires((x,)),
        forall|x: &[u8], r: Option<usize>| question_end.ensures((x,), r) ==> (r is Some <==> spec_question_end(x@) is Some),
    ensures
        result == spec_is_query(q@),
        result ==> (spec_question_end(q@) matches Some(e) && 17 <= e <= q@.len()),
{
/* EXECUTABLE_BODY:standard_query */
}

fn main() {
    // "a." type A class IN, as the agent sends it.
    let q: [u8; 19] = [0x12, 0x34, 1, 0, 0, 1, 0, 0, 0, 0, 0, 0, 1, 97, 0, 0, 1, 0, 1];
    let r = standard_query(&q, question_end);
    proof {
        reveal_with_fuel(labels_end, 3);
    }
    assert(r);
    let end = question_end(&q);
    assert(end == Some(19usize));
    // A response.
    let reply: [u8; 19] = [0x12, 0x34, 0x81, 0, 0, 1, 0, 0, 0, 0, 0, 0, 1, 97, 0, 0, 1, 0, 1];
    let r = standard_query(&reply, question_end);
    assert(!r);
    // OPCODE 5 (UPDATE), and OPCODE 15 with RD.
    let update: [u8; 19] = [0x12, 0x34, 40, 0, 0, 1, 0, 0, 0, 0, 0, 0, 1, 97, 0, 0, 1, 0, 1];
    let r = standard_query(&update, question_end);
    assert(!r);
    let opcode_15: [u8; 19] = [0x12, 0x34, 0x79, 0, 0, 1, 0, 0, 0, 0, 0, 0, 1, 97, 0, 0, 1, 0, 1];
    let r = standard_query(&opcode_15, question_end);
    assert(!r);
    // RD, TC and AA are not the opcode: byte 2 of 7 is still a query.
    let flags: [u8; 19] = [0x12, 0x34, 7, 0, 0, 1, 0, 0, 0, 0, 0, 0, 1, 97, 0, 0, 1, 0, 1];
    let r = standard_query(&flags, question_end);
    assert(r);
    // Two questions, 256 questions, and an answer.
    let two: [u8; 19] = [0x12, 0x34, 1, 0, 0, 2, 0, 0, 0, 0, 0, 0, 1, 97, 0, 0, 1, 0, 1];
    let r = standard_query(&two, question_end);
    assert(!r);
    let many: [u8; 19] = [0x12, 0x34, 1, 0, 1, 1, 0, 0, 0, 0, 0, 0, 1, 97, 0, 0, 1, 0, 1];
    let r = standard_query(&many, question_end);
    assert(!r);
    let answered: [u8; 19] = [0x12, 0x34, 1, 0, 0, 1, 0, 1, 0, 0, 0, 0, 1, 97, 0, 0, 1, 0, 1];
    let r = standard_query(&answered, question_end);
    assert(!r);
    // Cut short by one byte, a compression pointer, and a bare header.
    let cut: [u8; 18] = [0x12, 0x34, 1, 0, 0, 1, 0, 0, 0, 0, 0, 0, 1, 97, 0, 0, 1, 0];
    let r = standard_query(&cut, question_end);
    assert(!r);
    let pointer: [u8; 18] = [0x12, 0x34, 1, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0xc0, 12, 0, 1, 0, 1];
    let r = standard_query(&pointer, question_end);
    assert(!r);
    let header: [u8; 12] = [0x12, 0x34, 1, 0, 0, 1, 0, 0, 0, 0, 0, 0];
    let r = standard_query(&header, question_end);
    assert(!r);
    let short: [u8; 11] = [0x12, 0x34, 1, 0, 0, 1, 0, 0, 0, 0, 0];
    let r = standard_query(&short, question_end);
    assert(!r);
}

}
