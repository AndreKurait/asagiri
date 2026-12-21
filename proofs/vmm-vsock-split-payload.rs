use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

fn split_payload(op: u16, payload: &mut Vec<u8>, max_payload: usize) -> (result: Option<Vec<u8>>)
    ensures
        // The data operation is virtio-vsock op 5.
        OP_RW == 5,
        // Only an OP_RW payload longer than the cap is split.
        result is Some <==> (op == OP_RW && old(payload)@.len() > max_payload),
        // A split keeps exactly the first max_payload bytes in the packet.
        result is Some ==> final(payload)@ == old(payload)@.subrange(0, max_payload as int),
        // ... and returns exactly the rest, in order.
        result matches Some(rest) ==> rest@ == old(payload)@.subrange(max_payload as int, old(payload)@.len() as int),
        // No byte is lost, duplicated or reordered.
        result matches Some(rest) ==> final(payload)@ + rest@ == old(payload)@,
        // Otherwise the payload is untouched.
        result is None ==> final(payload)@ == old(payload)@,
        // Afterwards an OP_RW payload fits the cap.
        op == OP_RW ==> final(payload)@.len() <= max_payload,
        // A split with a nonzero cap leaves a strictly shorter tail, so
        // repeating it on the tail terminates.
        result matches Some(rest) ==> max_payload > 0 ==> rest@.len() < old(payload)@.len(),
{
/* EXECUTABLE_BODY */
}

fn main() {
    let mut big: Vec<u8> = Vec::new();
    big.push(1);
    big.push(2);
    big.push(3);
    let tail = split_payload(5, &mut big, 2);
    assert(big@ == seq![1u8, 2]);
    match tail {
        Some(rest) => assert(rest@ == seq![3u8]),
        None => assert(false),
    }

    let mut exact: Vec<u8> = Vec::new();
    exact.push(7);
    exact.push(8);
    let none = split_payload(OP_RW, &mut exact, 2);
    assert(none is None);
    assert(exact@ == seq![7u8, 8]);

    let mut other: Vec<u8> = Vec::new();
    other.push(9);
    other.push(9);
    let not_rw = split_payload(4, &mut other, 1);
    assert(not_rw is None);
    assert(other@.len() == 2);

    let mut zero_cap: Vec<u8> = Vec::new();
    zero_cap.push(5);
    let all = split_payload(OP_RW, &mut zero_cap, 0);
    assert(zero_cap@.len() == 0);
    match all {
        Some(rest) => assert(rest@ == seq![5u8]),
        None => assert(false),
    }
}

}
