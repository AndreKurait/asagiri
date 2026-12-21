use vstd::prelude::*;

verus! {

// The bytes a part of a plain name may hold: ASCII letters, digits, `-` and `_`.
spec fn label_byte(b: u8) -> bool {
    (b'0' <= b <= b'9') || (b'A' <= b <= b'Z') || (b'a' <= b <= b'z') || b == b'-' || b == b'_'
}

// The length of the dot-separated part that the first `i` bytes end in.
spec fn run(s: Seq<u8>, i: int) -> int
    decreases i,
{
    if i <= 0 {
        0
    } else if s[i - 1] == b'.' {
        0
    } else {
        run(s, i - 1) + 1
    }
}

// A plain name: 1 to 253 bytes, not starting or ending with `.` or `-`, only
// label bytes and dots, no empty part (no dot right after a dot), and no part
// longer than 63 bytes.
spec fn plain(s: Seq<u8>) -> bool {
    1 <= s.len() <= 253
        && s[0] != b'.' && s[0] != b'-'
        && s[s.len() - 1] != b'.' && s[s.len() - 1] != b'-'
        && (forall|i: int| 0 <= i < s.len() ==> #[trigger] s[i] == b'.' || label_byte(s[i]))
        && (forall|i: int| 0 <= i < s.len() && #[trigger] s[i] == b'.' ==> run(s, i) >= 1)
        && (forall|i: int| 1 <= i <= s.len() ==> #[trigger] run(s, i) <= 63)
}

fn plain_name_bytes(name: &[u8]) -> (result: bool)
    ensures
        result == plain(name@),
        result ==> 1 <= name@.len() <= 253,
        result ==> forall|i: int| 0 <= i < name@.len() ==> #[trigger] name@[i] == b'.' || label_byte(name@[i]),
        result ==> forall|i: int| 0 < i < name@.len() && #[trigger] name@[i] == b'.' ==> name@[i - 1] != b'.',
{
/* EXECUTABLE_BODY */
}

fn main() {
    let web: [u8; 3] = [b'w', b'e', b'b'];
    let r = plain_name_bytes(&web);
    assert(r) by {
        reveal_with_fuel(run, 4);
    }
    let dotted: [u8; 5] = [b'a', b'1', b'.', b'b', b'_'];
    let r = plain_name_bytes(&dotted);
    assert(r) by {
        reveal_with_fuel(run, 6);
    }
    let empty: [u8; 0] = [];
    let r = plain_name_bytes(&empty);
    assert(!r);
    let lead_dash: [u8; 2] = [b'-', b'w'];
    let r = plain_name_bytes(&lead_dash);
    assert(!r);
    let trail_dot: [u8; 2] = [b'w', b'.'];
    let r = plain_name_bytes(&trail_dot);
    assert(!r);
    let double_dot: [u8; 4] = [b'a', b'.', b'.', b'b'];
    let r = plain_name_bytes(&double_dot);
    assert(!r) by {
        reveal_with_fuel(run, 3);
    }
    let slash: [u8; 3] = [b'w', b'/', b'x'];
    let r = plain_name_bytes(&slash);
    assert(!r) by {
        assert(!label_byte(slash@[1]));
    }
    let utf8: [u8; 3] = [b'w', 0xd0u8, 0xb5u8];
    let r = plain_name_bytes(&utf8);
    assert(!r) by {
        assert(!label_byte(utf8@[1]));
    }
    let label63: [u8; 63] = [b'a'; 63];
    let r = plain_name_bytes(&label63);
    assert(r) by {
        assert forall|i: int| 1 <= i <= 63 implies #[trigger] run(label63@, i) <= 63 by {
            run_of_letters(label63@, i);
        }
    }
    let label64: [u8; 64] = [b'a'; 64];
    let r = plain_name_bytes(&label64);
    assert(!r) by {
        run_of_letters(label64@, 64);
    }
    let long: [u8; 254] = [b'a'; 254];
    let r = plain_name_bytes(&long);
    assert(!r);
}

// In a run of non-dot bytes from the start, the part length is the position.
proof fn run_of_letters(s: Seq<u8>, i: int)
    requires
        0 <= i <= s.len(),
        forall|j: int| 0 <= j < s.len() ==> #[trigger] s[j] != b'.',
    ensures
        run(s, i) == i,
    decreases i,
{
    if i > 0 {
        run_of_letters(s, i - 1);
    }
}

}
