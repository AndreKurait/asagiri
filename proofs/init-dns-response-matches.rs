use vstd::prelude::*;

verus! {

// A response (QR set) whose question section, from byte 12, is `question`.
spec fn answers(msg: Seq<u8>, question: Seq<u8>) -> bool {
    &&& msg.len() >= 12 + question.len()
    &&& msg[2] & 0x80 != 0
    &&& msg.subrange(12, 12 + question.len() as int) =~= question
}

fn response_matches_question(msg: &[u8], question: &[u8]) -> (result: bool)
    ensures
        result == answers(msg@, question@),
        msg@.len() < 12 + question@.len() ==> !result,
        msg@.len() > 2 && msg@[2] & 0x80 == 0 ==> !result,
        (exists|i: int| 0 <= i < question@.len() && 12 + i < msg@.len() && msg@[12 + i] != #[trigger] question@[i]) ==> !result,
{
/* EXECUTABLE_BODY */
}

fn main() {
    proof {
        assert(0x81u8 & 0x80 != 0) by (bit_vector);
        assert(0x01u8 & 0x80 == 0) by (bit_vector);
    }
    let question: [u8; 3] = [3, b'w', 1];
    let echo: [u8; 15] = [0x12, 0x34, 0x81, 0x80, 0, 1, 0, 1, 0, 0, 0, 0, 3, b'w', 1];
    let r = response_matches_question(&echo, &question);
    assert(echo@.subrange(12, 15) =~= question@);
    assert(r);
    // Answers after the question do not matter.
    let longer: [u8; 16] = [0x12, 0x34, 0x81, 0x80, 0, 1, 0, 1, 0, 0, 0, 0, 3, b'w', 1, 9];
    let r = response_matches_question(&longer, &question);
    assert(longer@.subrange(12, 15) =~= question@);
    assert(r);
    let wrong_name: [u8; 15] = [0x12, 0x34, 0x81, 0x80, 0, 1, 0, 1, 0, 0, 0, 0, 3, b'x', 1];
    let r = response_matches_question(&wrong_name, &question);
    assert(wrong_name@[13] != question@[1]);
    assert(!r);
    let wrong_type: [u8; 15] = [0x12, 0x34, 0x81, 0x80, 0, 1, 0, 1, 0, 0, 0, 0, 3, b'w', 6];
    let r = response_matches_question(&wrong_type, &question);
    assert(wrong_type@[14] != question@[2]);
    assert(!r);
    let query: [u8; 15] = [0x12, 0x34, 0x01, 0x80, 0, 1, 0, 1, 0, 0, 0, 0, 3, b'w', 1];
    let r = response_matches_question(&query, &question);
    assert(!r);
    let cut: [u8; 14] = [0x12, 0x34, 0x81, 0x80, 0, 1, 0, 1, 0, 0, 0, 0, 3, b'w'];
    let r = response_matches_question(&cut, &question);
    assert(!r);
    // A bare header answers an empty question; a shorter message nothing.
    let none: [u8; 0] = [];
    let header: [u8; 12] = [0x12, 0x34, 0x81, 0x80, 0, 1, 0, 1, 0, 0, 0, 0];
    let r = response_matches_question(&header, &none);
    assert(header@.subrange(12, 12) =~= none@);
    assert(r);
    let short: [u8; 11] = [0x12, 0x34, 0x81, 0x80, 0, 1, 0, 1, 0, 0, 0];
    let r = response_matches_question(&short, &none);
    assert(!r);
}

}
