use vstd::prelude::*;

verus! {

// A question end comes from question_parts: past the header, inside the
// query.
fn refused(q: &[u8], end: usize) -> (result: Vec<u8>)
    requires
        12 <= end <= q@.len(),
    ensures
        result@.len() == end,
        result@[2] == 0x80 + q@[2] % 2,
        result@[3] == 0x85,
        forall|j: int| 6 <= j < 12 ==> result@[j] == 0,
        forall|j: int| 0 <= j < end && (j < 2 || 4 <= j < 6 || 12 <= j) ==> result@[j] == q@[j],
{
/* EXECUTABLE_BODY */
}

fn main() {
    // A whole question: "a." type A class IN, RD set and opcode bits on.
    let q: [u8; 19] = [0x12, 0x34, 0x7f, 0x30, 0, 1, 0, 2, 0, 3, 0, 4, 1, 97, 0, 0, 1, 0, 1];
    let r = refused(&q, 19);
    assert(r@.len() == 19);
    assert(r@[0] == 0x12 && r@[1] == 0x34);
    assert(r@[2] == 0x81 && r@[3] == 0x85);
    assert(r@[4] == 0 && r@[5] == 1);
    assert(r@[7] == 0 && r@[9] == 0 && r@[11] == 0);
    assert(r@[13] == 97 && r@[18] == 1);
    // RD clear; the header alone.
    let h: [u8; 12] = [0xff, 0xff, 0xfe, 0xff, 0, 1, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff];
    let r = refused(&h, 12);
    assert(r@.len() == 12);
    assert(r@[2] == 0x80 && r@[3] == 0x85);
    assert(r@[6] == 0 && r@[10] == 0);
    // Bytes past the end are left out.
    let r = refused(&q, 17);
    assert(r@.len() == 17);
}

}
