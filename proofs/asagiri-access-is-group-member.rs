use vstd::prelude::*;

verus! {

// The group record lists the user's name, byte for byte.
pub open spec fn listed(user: Seq<u8>, members: Seq<&[u8]>) -> bool {
    exists|i: int| 0 <= i < members.len() && (#[trigger] members[i])@ == user
}

fn is_group_member(primary_gid: u32, group_gid: u32, user: &[u8], members: &[&[u8]]) -> (result: bool)
    ensures
        result == (primary_gid == group_gid || listed(user@, members@)),
        primary_gid == group_gid ==> result,
        members@.len() == 0 ==> result == (primary_gid == group_gid),
{
/* EXECUTABLE_BODY */
}

fn main() {
    let alice: [u8; 5] = [b'a', b'l', b'i', b'c', b'e'];
    let bob: [u8; 3] = [b'b', b'o', b'b'];
    let ali: [u8; 3] = [b'a', b'l', b'i'];
    let empty: [u8; 0] = [];
    let none: [&[u8]; 0] = [];
    let listed_alice: [&[u8]; 1] = [&alice];
    let r = is_group_member(1, 100, &alice, &listed_alice);
    assert(listed_alice@[0]@ == alice@);
    assert(r);
    let r = is_group_member(100, 100, &bob, &listed_alice);
    assert(r);
    let r = is_group_member(1, 100, &bob, &listed_alice);
    assert(listed_alice@[0]@ != bob@) by { assert(listed_alice@[0]@[0] != bob@[0]); }
    assert(!r);
    let r = is_group_member(1, 100, &ali, &listed_alice);
    assert(listed_alice@[0]@ != ali@) by { assert(listed_alice@[0]@.len() != ali@.len()); }
    assert(!r);
    let r = is_group_member(1, 100, &alice, &none);
    assert(!r);
    let r = is_group_member(1, 100, &empty, &listed_alice);
    assert(listed_alice@[0]@ != empty@) by { assert(listed_alice@[0]@.len() != empty@.len()); }
    assert(!r);
    let both: [&[u8]; 2] = [&bob, &alice];
    let r = is_group_member(1, 100, &alice, &both);
    assert(both@[1]@ == alice@);
    assert(r);
}

}
