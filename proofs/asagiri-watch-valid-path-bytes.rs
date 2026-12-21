use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

/// A byte that would end or corrupt the guest's line: newline, carriage return, NUL.
spec fn bad_byte(b: u8) -> bool {
    b == 10u8 || b == 13u8 || b == 0u8
}

/// The component of `s` starting at `i` is exactly `..`: it begins the path
/// or follows a '/', and ends the path or is followed by a '/'.
spec fn dotdot_at(s: Seq<u8>, i: int) -> bool {
    0 <= i && i + 2 <= s.len()
        && s[i] == 46u8 && s[i + 1] == 46u8
        && (i == 0 || s[i - 1] == 47u8)
        && (i + 2 == s.len() || s[i + 2] == 47u8)
}

spec fn has_dotdot(s: Seq<u8>) -> bool {
    exists|i: int| #[trigger] dotdot_at(s, i)
}

spec fn has_bad_byte(s: Seq<u8>) -> bool {
    exists|i: int| 0 <= i < s.len() && #[trigger] bad_byte(s[i])
}

spec fn accepted(s: Seq<u8>, prefix_len: int) -> bool {
    s.len() > 0 && s[0] == 47u8 && !has_bad_byte(s) && !has_dotdot(s) && prefix_len + s.len() < 4096
}

fn valid_path_bytes(path: &[u8], prefix_len: usize) -> (result: bool)
    ensures
        result == accepted(path@, prefix_len as int),
        result ==> path@.len() > 0 && path@[0] == 47u8,
        result ==> forall|i: int| 0 <= i < path@.len() ==> !bad_byte(#[trigger] path@[i]),
        result ==> forall|i: int| !(#[trigger] dotdot_at(path@, i)),
        result ==> prefix_len + path@.len() < GUEST_PATH_LIMIT,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let ok: [u8; 6] = [b'/', b'a', b'/', b'.', b'b', b'.'];
    assert forall|i: int| 0 <= i < 6 implies !bad_byte(#[trigger] ok@[i]) by {}
    assert forall|i: int| !(#[trigger] dotdot_at(ok@, i)) by {}
    let r = valid_path_bytes(&ok, 8);
    assert(r);
    let root: [u8; 1] = [b'/'];
    assert forall|i: int| 0 <= i < 1 implies !bad_byte(#[trigger] root@[i]) by {}
    assert forall|i: int| !(#[trigger] dotdot_at(root@, i)) by {}
    let r = valid_path_bytes(&root, 8);
    assert(r);
    let dots3: [u8; 4] = [b'/', b'.', b'.', b'.'];
    assert forall|i: int| 0 <= i < 4 implies !bad_byte(#[trigger] dots3@[i]) by {}
    assert forall|i: int| !(#[trigger] dotdot_at(dots3@, i)) by {}
    let r = valid_path_bytes(&dots3, 8);
    assert(r);
    let empty: [u8; 0] = [];
    let r = valid_path_bytes(&empty, 8);
    assert(!r);
    let relative: [u8; 1] = [b'a'];
    let r = valid_path_bytes(&relative, 8);
    assert(!r);
    let up_end: [u8; 5] = [b'/', b'a', b'/', b'.', b'.'];
    assert(dotdot_at(up_end@, 3));
    let r = valid_path_bytes(&up_end, 8);
    assert(!r);
    let up_mid: [u8; 5] = [b'/', b'.', b'.', b'/', b'a'];
    assert(dotdot_at(up_mid@, 1));
    let r = valid_path_bytes(&up_mid, 8);
    assert(!r);
    let newline: [u8; 3] = [b'/', b'\n', b'M'];
    assert(bad_byte(newline@[1]));
    let r = valid_path_bytes(&newline, 8);
    assert(!r);
    let cr: [u8; 3] = [b'/', b'a', b'\r'];
    assert(bad_byte(cr@[2]));
    let r = valid_path_bytes(&cr, 8);
    assert(!r);
    let nul: [u8; 2] = [b'/', 0u8];
    assert(bad_byte(nul@[1]));
    let r = valid_path_bytes(&nul, 8);
    assert(!r);
    let r = valid_path_bytes(&root, 4094);
    assert(r);
    let r = valid_path_bytes(&root, 4095);
    assert(!r);
    let r = valid_path_bytes(&root, usize::MAX);
    assert(!r);
}

}
