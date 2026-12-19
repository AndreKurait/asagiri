use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

fn take_bytes(buf: &[u8], pos: usize, n: usize) -> (result: Option<(&[u8], usize)>)
    ensures
        pos as int + n as int <= buf@.len() ==> result is Some,
        pos as int + n as int > buf@.len() ==> result is None,
        match result {
            Some((bytes, end)) => end as int == pos as int + n as int && end <= buf@.len()
                && bytes@ == buf@.subrange(pos as int, end as int),
            None => true,
        },
{
/* EXECUTABLE_BODY */
}

fn main() {
    let buf: [u8; 4] = [1, 2, 3, 4];
    let all = take_bytes(&buf, 0, 4);
    assert(all is Some);
    let (bytes, end) = all.unwrap();
    assert(end == 4 && bytes@.len() == 4 && bytes@[0] == 1u8 && bytes@[3] == 4u8);
    let none = take_bytes(&buf, 4, 0);
    assert(none is Some);
    let past = take_bytes(&buf, 2, 3);
    assert(past is None);
    let huge = take_bytes(&buf, 1, usize::MAX);
    assert(huge is None);
    let beyond = take_bytes(&buf, usize::MAX, 1);
    assert(beyond is None);
    let empty: [u8; 0] = [];
    let nothing = take_bytes(&empty, 0, 0);
    assert(nothing is Some);
    let one = take_bytes(&empty, 0, 1);
    assert(one is None);
}

}
