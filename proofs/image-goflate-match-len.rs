use vstd::prelude::*;

verus! {

fn match_len(a: &[u8], b: &[u8], max: usize) -> (result: usize)
    requires
        max <= a.len(),
        max <= b.len(),
    ensures
        result <= max,
        forall|j: int| 0 <= j < result ==> a@[j] == b@[j],
        result < max ==> a@[result as int] != b@[result as int],
{
/* EXECUTABLE_BODY */
}

fn main() {
    let x: [u8; 4] = [1, 2, 3, 4];
    let y: [u8; 4] = [1, 2, 9, 4];
    let n = match_len(&x, &y, 4);
    assert(n == 2);
    let n = match_len(&x, &y, 2);
    assert(n == 2);
    let n = match_len(&x, &y, 0);
    assert(n == 0);
    let n = match_len(&x, &x, 4);
    assert(n == 4);
    let z: [u8; 5] = [7, 2, 3, 4, 5];
    let n = match_len(&x, &z, 4);
    assert(n == 0);
    let n = match_len(&z, &z, 3);
    assert(n == 3);
}

}
