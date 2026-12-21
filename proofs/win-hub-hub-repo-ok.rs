use vstd::prelude::*;

verus! {

/// An ASCII letter or digit, or one of `_ . - /`.
spec fn hub_byte(b: u8) -> bool {
    (b'0' <= b <= b'9') || (b'A' <= b <= b'Z') || (b'a' <= b <= b'z') || b == b'_' || b == b'.' || b == b'-' || b == b'/'
}

/// Bytes `i` and `i + 1` are both `.`.
spec fn dot_pair(s: Seq<u8>, i: int) -> bool {
    0 <= i && i + 1 < s.len() && s[i] == b'.' && s[i + 1] == b'.'
}

fn hub_repo_ok(repo: &[u8]) -> (result: bool)
    ensures
        result == (repo@.len() > 0 && repo@[0] != b'-' && (forall|i: int| 0 <= i < repo@.len() ==> hub_byte(#[trigger] repo@[i])) && !(exists|i: int| #[trigger] dot_pair(repo@, i))),
        repo@.len() == 0 ==> !result,
        result ==> repo@[0] != b'-',
        (exists|i: int| 0 <= i < repo@.len() && !hub_byte(#[trigger] repo@[i])) ==> !result,
        (exists|i: int| #[trigger] dot_pair(repo@, i)) ==> !result,
        result ==> forall|i: int| 0 <= i < repo@.len() ==> (#[trigger] repo@[i]) != b'?' && repo@[i] != b'&' && repo@[i] != b'#' && repo@[i] != b':' && repo@[i] != b'@' && repo@[i] != b'%' && repo@[i] != b' ',
{
/* EXECUTABLE_BODY */
}

fn main() {
    let good: [u8; 8] = [b'l', b'i', b'b', b'r', b'a', b'r', b'y', b'/'];
    assert forall|i: int| 0 <= i < 8 implies hub_byte(#[trigger] good@[i]) by {
        assert(0 <= i < 8);
    }
    assert forall|i: int| !(#[trigger] dot_pair(good@, i)) by {}
    let ok = hub_repo_ok(&good);
    assert(ok);
    let one: [u8; 1] = [b'.'];
    assert forall|i: int| !(#[trigger] dot_pair(one@, i)) by {}
    let ok = hub_repo_ok(&one);
    assert(ok);
    let all: [u8; 9] = [b'A', b'z', b'0', b'9', b'_', b'.', b'-', b'/', b'Z'];
    assert forall|i: int| 0 <= i < 9 implies hub_byte(#[trigger] all@[i]) by {
        assert(0 <= i < 9);
    }
    assert forall|i: int| !(#[trigger] dot_pair(all@, i)) by {}
    let ok = hub_repo_ok(&all);
    assert(ok);
    let empty: [u8; 0] = [];
    let refused = hub_repo_ok(&empty);
    assert(!refused);
    let option: [u8; 2] = [b'-', b'o'];
    let refused = hub_repo_ok(&option);
    assert(!refused);
    let space: [u8; 3] = [b'a', b' ', b'b'];
    assert(!hub_byte(space@[1]));
    let refused = hub_repo_ok(&space);
    assert(!refused);
    let query: [u8; 5] = [b'x', b'?', b'y', b'=', b'1'];
    assert(!hub_byte(query@[1]));
    let refused = hub_repo_ok(&query);
    assert(!refused);
    let up: [u8; 4] = [b'.', b'.', b'/', b'z'];
    assert(dot_pair(up@, 0));
    let refused = hub_repo_ok(&up);
    assert(!refused);
    let late: [u8; 4] = [b'a', b'/', b'.', b'.'];
    assert(dot_pair(late@, 2));
    let refused = hub_repo_ok(&late);
    assert(!refused);
    let amp: [u8; 3] = [b'a', b'&', b'b'];
    assert(!hub_byte(amp@[1]));
    let refused = hub_repo_ok(&amp);
    assert(!refused);
    let colon: [u8; 3] = [b'a', b':', b'b'];
    assert(!hub_byte(colon@[1]));
    let refused = hub_repo_ok(&colon);
    assert(!refused);
    let high: [u8; 2] = [b'a', 0xc3u8];
    assert(!hub_byte(high@[1]));
    let refused = hub_repo_ok(&high);
    assert(!refused);
}

}
