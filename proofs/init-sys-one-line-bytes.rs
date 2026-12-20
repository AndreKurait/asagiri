use vstd::prelude::*;

verus! {

spec fn is_break(b: u8) -> bool {
    b == 10u8 || b == 13u8
}

// The one-line form of `s` from byte `i` on, read from the left: a CR LF
// pair is one space, any other CR or LF is one space, any other byte stays.
spec fn flat_from(s: Seq<u8>, i: int) -> Seq<u8>
    decreases s.len() - i,
{
    if i < 0 || i >= s.len() {
        Seq::empty()
    } else if s[i] == 13u8 && i + 1 < s.len() && s[i + 1] == 10u8 {
        seq![32u8] + flat_from(s, i + 2)
    } else if is_break(s[i]) {
        seq![32u8] + flat_from(s, i + 1)
    } else {
        seq![s[i]] + flat_from(s, i + 1)
    }
}

fn one_line_bytes(s: &[u8]) -> (result: Vec<u8>)
    ensures
        result@ == flat_from(s@, 0),
        forall|k: int| 0 <= k < result@.len() ==> !is_break(#[trigger] result@[k]),
        result@.len() <= s@.len(),
        (forall|k: int| 0 <= k < s@.len() ==> !is_break(#[trigger] s@[k])) ==> result@ == s@,
{
/* EXECUTABLE_BODY */
}

fn main() {
    proof {
        reveal_with_fuel(flat_from, 8);
    }
    // LF, CR LF and a lone CR each become one space.
    let a: [u8; 6] = [120, 10, 121, 13, 10, 122];
    let got = one_line_bytes(&a);
    assert(got@ =~= seq![120u8, 32u8, 121u8, 32u8, 122u8]);
    let b: [u8; 3] = [120, 13, 122];
    let lone = one_line_bytes(&b);
    assert(lone@ =~= seq![120u8, 32u8, 122u8]);
    // LF CR is two breaks; CR CR LF is a lone CR then a pair.
    let c: [u8; 2] = [10, 13];
    let two = one_line_bytes(&c);
    assert(two@ =~= seq![32u8, 32u8]);
    let d: [u8; 3] = [13, 13, 10];
    let mixed = one_line_bytes(&d);
    assert(mixed@ =~= seq![32u8, 32u8]);
    // A CR at the very end has no pair.
    let e: [u8; 2] = [97, 13];
    let end = one_line_bytes(&e);
    assert(end@ =~= seq![97u8, 32u8]);
    // A backslash and an `n` stay as they are.
    let f: [u8; 2] = [92, 110];
    let literal = one_line_bytes(&f);
    assert(literal@ =~= seq![92u8, 110u8]);
    let empty: [u8; 0] = [];
    let none = one_line_bytes(&empty);
    assert(none@.len() == 0);
}

}
