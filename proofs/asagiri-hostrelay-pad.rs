use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// How many zero bytes bring a length to the next multiple of 4.
spec fn padding(len: int) -> int {
    (4 - len % 4) % 4
}

fn pad(buf: &mut Vec<u8>)
    ensures
        final(buf)@.len() == old(buf)@.len() + padding(old(buf)@.len() as int),
        final(buf)@.len() % 4 == 0,
        old(buf)@.len() <= final(buf)@.len() < old(buf)@.len() + 4,
        final(buf)@.subrange(0, old(buf)@.len() as int) == old(buf)@,
        forall|i: int| old(buf)@.len() <= i < final(buf)@.len() ==> #[trigger] final(buf)@[i] == 0u8,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let mut empty: Vec<u8> = Vec::new();
    pad(&mut empty);
    assert(empty@.len() == 0);

    let mut one: Vec<u8> = Vec::new();
    one.push(7);
    pad(&mut one);
    assert(one@.len() == 4);
    assert(one@.subrange(0, 1)[0] == 7u8);
    assert(one@[1] == 0u8 && one@[2] == 0u8 && one@[3] == 0u8);

    let mut three: Vec<u8> = Vec::new();
    three.push(1);
    three.push(2);
    three.push(3);
    pad(&mut three);
    assert(three@.len() == 4);
    assert(three@[3] == 0u8);

    let mut four: Vec<u8> = Vec::new();
    four.push(1);
    four.push(2);
    four.push(3);
    four.push(4);
    pad(&mut four);
    assert(four@.len() == 4);

    let mut five: Vec<u8> = Vec::new();
    five.push(1);
    five.push(2);
    five.push(3);
    five.push(4);
    five.push(5);
    pad(&mut five);
    assert(five@.len() == 8);
}

}
