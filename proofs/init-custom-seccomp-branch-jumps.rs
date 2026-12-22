use vstd::prelude::*;

verus! {

// The instructions in front of the body: the conditional jump, and the
// unconditional one when there is one.
spec fn head_len(jumps: (u8, u8, Option<u32>)) -> int {
    if jumps.2 is Some { 2 } else { 1 }
}

// Where control goes from the conditional jump at position 0, as classic
// BPF runs it: 1 + jt when the comparison holds, 1 + jf when not, and from
// the unconditional jump at position 1 (when there is one) on to 2 + its k.
spec fn lands(jumps: (u8, u8, Option<u32>), holds: bool) -> int {
    let first = 1 + (if holds { jumps.0 } else { jumps.1 }) as int;
    match jumps.2 {
        Some(far) => if first == 1 { 2 + far as int } else { first },
        None => first,
    }
}

fn branch_jumps(then_len: usize) -> (result: (u8, u8, Option<u32>))
    ensures
        lands(result, true) == head_len(result),
        then_len <= u32::MAX ==> lands(result, false) == head_len(result) + then_len,
        (result.2 is None) == (then_len <= 255),
        result.2 is Some ==> result.0 == 1 && result.1 == 0,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let empty = branch_jumps(0);
    assert(empty == (0u8, 0u8, None::<u32>));
    let one = branch_jumps(1);
    assert(one == (0u8, 1u8, None::<u32>));
    let reach = branch_jumps(255);
    assert(reach == (0u8, 255u8, None::<u32>));
    let past = branch_jumps(256);
    assert(past == (1u8, 0u8, Some(256u32)));
    let long = branch_jumps(4096);
    assert(long == (1u8, 0u8, Some(4096u32)));
}

}
