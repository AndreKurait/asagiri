use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// The bytes a symlink target may never hold: NUL, LF and CR.
spec fn forbidden(b: u8) -> bool {
    b == 0u8 || b == 10u8 || b == 13u8
}

spec fn has_forbidden(s: Seq<u8>) -> bool {
    exists|i: int| 0 <= i < s.len() && forbidden(#[trigger] s[i])
}

fn check_target(bytes: &[u8]) -> (result: Result<(), TargetFault>)
    ensures
        (bytes@.len() == 0 || has_forbidden(bytes@)) ==> result == Err::<(), TargetFault>(TargetFault::InvalidCharacters),
        (bytes@.len() > 0 && !has_forbidden(bytes@) && bytes@[0] != 47u8) ==> result == Err::<(), TargetFault>(TargetFault::NotAbsolute),
        result == Ok::<(), TargetFault>(()) <==> (bytes@.len() > 0 && !has_forbidden(bytes@) && bytes@[0] == 47u8),
{
/* EXECUTABLE_BODY */
}

fn main() {
    let good: [u8; 3] = [b'/', b'a', b'b'];
    assert(!forbidden(good@[0]) && !forbidden(good@[1]) && !forbidden(good@[2]));
    assert(!has_forbidden(good@));
    let ok = check_target(&good);
    assert(ok == Ok::<(), TargetFault>(()));
    let root: [u8; 1] = [b'/'];
    assert(!has_forbidden(root@));
    let ok = check_target(&root);
    assert(ok == Ok::<(), TargetFault>(()));
    let empty: [u8; 0] = [];
    let refused = check_target(&empty);
    assert(refused == Err::<(), TargetFault>(TargetFault::InvalidCharacters));
    let relative: [u8; 3] = [b'a', b'/', b'b'];
    assert(!forbidden(relative@[0]) && !forbidden(relative@[1]) && !forbidden(relative@[2]));
    assert(!has_forbidden(relative@));
    let refused = check_target(&relative);
    assert(refused == Err::<(), TargetFault>(TargetFault::NotAbsolute));
    let newline: [u8; 3] = [b'/', b'\n', b'b'];
    assert(forbidden(newline@[1]));
    let refused = check_target(&newline);
    assert(refused == Err::<(), TargetFault>(TargetFault::InvalidCharacters));
    let carriage: [u8; 3] = [b'/', b'a', b'\r'];
    assert(forbidden(carriage@[2]));
    let refused = check_target(&carriage);
    assert(refused == Err::<(), TargetFault>(TargetFault::InvalidCharacters));
    let nul: [u8; 2] = [b'/', 0u8];
    assert(forbidden(nul@[1]));
    let refused = check_target(&nul);
    assert(refused == Err::<(), TargetFault>(TargetFault::InvalidCharacters));
    let relative_nul: [u8; 2] = [b'a', 0u8];
    assert(forbidden(relative_nul@[1]));
    let refused = check_target(&relative_nul);
    assert(refused == Err::<(), TargetFault>(TargetFault::InvalidCharacters));
}

}
