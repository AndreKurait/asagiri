// The runner inserts the production body of crates/asagiri/src/share/ct_diff.rs,
// adding only the loop invariant and proof steps from asagiri-share-ct-diff-*.txt.
use vstd::prelude::*;

verus! {

fn ct_diff(a: &[u8], b: &[u8]) -> (result: usize)
    ensures
        (result == 0) == (a@ == b@),
{
/* EXECUTABLE_BODY */
}

fn main() {
    let secret: [u8; 6] = [115, 101, 99, 114, 101, 116];
    let same: [u8; 6] = [115, 101, 99, 114, 101, 116];
    let shorter: [u8; 5] = [115, 101, 99, 114, 101];
    let longer: [u8; 7] = [115, 101, 99, 114, 101, 116, 115];
    let last_differs: [u8; 6] = [115, 101, 99, 114, 101, 88];
    let empty: [u8; 0] = [];
    let r = ct_diff(&secret, &same);
    assert(secret@ =~= same@);
    assert(r == 0);
    let r = ct_diff(&secret, &shorter);
    assert(secret@.len() != shorter@.len());
    assert(r != 0);
    let r = ct_diff(&secret, &longer);
    assert(secret@.len() != longer@.len());
    assert(r != 0);
    let r = ct_diff(&shorter, &secret);
    assert(r != 0);
    let r = ct_diff(&secret, &last_differs);
    assert(secret@[5] != last_differs@[5]);
    assert(r != 0);
    let r = ct_diff(&empty, &empty);
    assert(empty@ =~= empty@);
    assert(r == 0);
    let r = ct_diff(&empty, &secret);
    assert(empty@.len() != secret@.len());
    assert(r != 0);
}

}
