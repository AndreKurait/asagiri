use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// The eight ASCII bytes of "trusted." (t r u s t e d .).
spec fn trusted() -> Seq<u8> {
    seq![0x74u8, 0x72u8, 0x75u8, 0x73u8, 0x74u8, 0x65u8, 0x64u8, 0x2eu8]
}

// What `starts_with(b"trusted.")` means: at least eight bytes, the first
// eight exactly those (case-sensitive).
spec fn in_trusted(name: Seq<u8>) -> bool {
    name.len() >= 8 && forall|i: int| 0 <= i < 8 ==> #[trigger] name[i] == trusted()[i]
}

fn xattr_from_input(name: &[u8]) -> (result: bool)
    ensures
        result == !in_trusted(name@),
        name@.len() < 8 ==> result,
        !result ==> name@.len() >= 8 && name@[7] == 0x2eu8,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let empty: [u8; 0] = [];
    let r1 = xattr_from_input(&empty);
    assert(r1);
    // "trusted." alone: refused.
    let exact: [u8; 8] = [0x74, 0x72, 0x75, 0x73, 0x74, 0x65, 0x64, 0x2e];
    proof { assert(exact@ =~= trusted()); }
    let r2 = xattr_from_input(&exact);
    assert(!r2);
    // "trusted.x": refused.
    let longer: [u8; 9] = [0x74, 0x72, 0x75, 0x73, 0x74, 0x65, 0x64, 0x2e, 0x78];
    proof { assert(longer@.subrange(0, 8) =~= trusted()); assert(forall|i: int| 0 <= i < 8 ==> longer@[i] == #[trigger] trusted()[i]); }
    let r3 = xattr_from_input(&longer);
    assert(!r3);
    // "trusted" without the dot: kept.
    let no_dot: [u8; 7] = [0x74, 0x72, 0x75, 0x73, 0x74, 0x65, 0x64];
    let r4 = xattr_from_input(&no_dot);
    assert(r4);
    // "Trusted.": case matters, kept.
    let upper: [u8; 8] = [0x54, 0x72, 0x75, 0x73, 0x74, 0x65, 0x64, 0x2e];
    proof { assert(upper@[0] != trusted()[0]); }
    let r5 = xattr_from_input(&upper);
    assert(r5);
    // "trustedXy": the dot is checked.
    let no_dot_long: [u8; 9] = [0x74, 0x72, 0x75, 0x73, 0x74, 0x65, 0x64, 0x58, 0x79];
    proof { assert(no_dot_long@[7] != trusted()[7]); }
    let r6 = xattr_from_input(&no_dot_long);
    assert(r6);
    // "user.x": kept.
    let user: [u8; 6] = [0x75, 0x73, 0x65, 0x72, 0x2e, 0x78];
    let r7 = xattr_from_input(&user);
    assert(r7);
}

}
