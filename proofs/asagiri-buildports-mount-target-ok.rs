use vstd::prelude::*;

verus! {

// A byte that would split a mount line into another field or another line.
spec fn separator(b: u8) -> bool {
    b == 9u8 || b == 10u8
}

// A "/"-separated component equal to ".." starts at `start`: it is at the
// beginning or right after a slash, is two dots, and ends at the end or at a
// slash (what `target.split('/').any(|c| c == "..")` finds).
spec fn dotdot_at(s: Seq<u8>, start: int) -> bool {
    0 <= start && start + 2 <= s.len()
        && (start == 0 || s[start - 1] == 47u8)
        && s[start] == 46u8 && s[start + 1] == 46u8
        && (start + 2 == s.len() || s[start + 2] == 47u8)
}

spec fn acceptable(s: Seq<u8>) -> bool {
    s.len() > 0 && s[0] == 47u8
        && (forall|i: int| 0 <= i < s.len() ==> !separator(#[trigger] s[i]))
        && (forall|start: int| !dotdot_at(s, start))
}

fn mount_target_ok(target: &[u8]) -> (result: bool)
    ensures
        result == acceptable(target@),
        target@.len() == 0 ==> !result,
        (target@.len() > 0 && target@[0] != 47u8) ==> !result,
        (exists|i: int| 0 <= i < target@.len() && separator(#[trigger] target@[i])) ==> !result,
        (exists|start: int| dotdot_at(target@, start)) ==> !result,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let root: [u8; 1] = [b'/'];
    let ok = mount_target_ok(&root);
    assert(!dotdot_at(root@, 0));
    assert(ok);
    let dots_inside: [u8; 5] = [b'/', b'a', b'.', b'.', b'b'];
    let ok = mount_target_ok(&dots_inside);
    assert(ok) by {
        assert forall|start: int| !dotdot_at(dots_inside@, start) by {}
    }
    let three_dots: [u8; 7] = [b'/', b'a', b'/', b'.', b'.', b'.', b'/'];
    let ok = mount_target_ok(&three_dots);
    assert(ok) by {
        assert forall|start: int| !dotdot_at(three_dots@, start) by {}
    }
    let empty: [u8; 0] = [];
    let refused = mount_target_ok(&empty);
    assert(!refused);
    let relative: [u8; 1] = [b'a'];
    let refused = mount_target_ok(&relative);
    assert(!refused);
    let up: [u8; 3] = [b'/', b'.', b'.'];
    let refused = mount_target_ok(&up);
    assert(dotdot_at(up@, 1));
    assert(!refused);
    let through: [u8; 6] = [b'/', b'a', b'/', b'.', b'.', b'/'];
    let refused = mount_target_ok(&through);
    assert(dotdot_at(through@, 3));
    assert(!refused);
    let tab: [u8; 3] = [b'/', b'a', 9u8];
    let refused = mount_target_ok(&tab);
    assert(separator(tab@[2]));
    assert(!refused);
    let newline: [u8; 2] = [b'/', 10u8];
    let refused = mount_target_ok(&newline);
    assert(separator(newline@[1]));
    assert(!refused);
}

}
