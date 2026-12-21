use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// ',', TAB, LF or NUL.
spec fn forbidden(b: u8) -> bool {
    b == 44u8 || b == 9u8 || b == 10u8 || b == 0u8
}

// A `..` segment starts at `i`: a '/'-separated piece that is exactly "..".
spec fn dotdot_at(s: Seq<u8>, i: int) -> bool {
    0 <= i && i + 1 < s.len() && s[i] == 46u8 && s[i + 1] == 46u8
        && (i == 0 || s[i - 1] == 47u8)
        && (i + 2 == s.len() || s[i + 2] == 47u8)
}

spec fn acceptable(s: Seq<u8>) -> bool {
    s.len() <= 1024
        && (forall|j: int| 0 <= j < s.len() ==> !forbidden(#[trigger] s[j]))
        && (forall|j: int| 0 <= j < s.len() ==> !dotdot_at(s, j))
}

fn sub_path_ok(p: &[u8]) -> (result: bool)
    ensures
        result == acceptable(p@),
        result ==> p@.len() <= 1024,
        result ==> forall|j: int| 0 <= j < p@.len() ==> p@[j] != 44u8,
        result ==> forall|j: int| 0 <= j < p@.len() ==> !dotdot_at(p@, j),
{
/* EXECUTABLE_BODY */
}

fn main() {
    let empty: [u8; 0] = [];
    let r = sub_path_ok(&empty);
    assert(r);
    // "etc"
    let etc: [u8; 3] = [101, 116, 99];
    let r = sub_path_ok(&etc);
    assert(r);
    // ".."
    let up: [u8; 2] = [46, 46];
    let r = sub_path_ok(&up);
    assert(dotdot_at(up@, 0));
    assert(!r);
    // "../etc"
    let up_etc: [u8; 6] = [46, 46, 47, 101, 116, 99];
    let r = sub_path_ok(&up_etc);
    assert(dotdot_at(up_etc@, 0));
    assert(!r);
    // "a/../../b"
    let mid: [u8; 9] = [97, 47, 46, 46, 47, 46, 46, 47, 98];
    let r = sub_path_ok(&mid);
    assert(dotdot_at(mid@, 2));
    assert(!r);
    // "a/.."
    let tail: [u8; 4] = [97, 47, 46, 46];
    let r = sub_path_ok(&tail);
    assert(dotdot_at(tail@, 2));
    assert(!r);
    // "a..b", "..a", "a..", "...": names, not `..`
    let inner: [u8; 4] = [97, 46, 46, 98];
    let r = sub_path_ok(&inner);
    assert(r);
    let lead: [u8; 3] = [46, 46, 97];
    let r = sub_path_ok(&lead);
    assert(r);
    let trail: [u8; 3] = [97, 46, 46];
    let r = sub_path_ok(&trail);
    assert(r);
    let three: [u8; 3] = [46, 46, 46];
    let r = sub_path_ok(&three);
    assert(r);
    // "./x" and "a//b" pass the check (the caller drops "." and empty segments)
    let dot: [u8; 3] = [46, 47, 120];
    let r = sub_path_ok(&dot);
    assert(r);
    // "a,b", "a\tb", "a\nb", "a\0b"
    let comma: [u8; 3] = [97, 44, 98];
    let r = sub_path_ok(&comma);
    assert(forbidden(comma@[1]));
    assert(!r);
    let tab: [u8; 3] = [97, 9, 98];
    let r = sub_path_ok(&tab);
    assert(forbidden(tab@[1]));
    assert(!r);
    let lf: [u8; 3] = [97, 10, 98];
    let r = sub_path_ok(&lf);
    assert(forbidden(lf@[1]));
    assert(!r);
    let nul: [u8; 3] = [97, 0, 98];
    let r = sub_path_ok(&nul);
    assert(forbidden(nul@[1]));
    assert(!r);
    let longest = [97u8; 1024];
    let r = sub_path_ok(&longest);
    assert(r);
    let too_long = [97u8; 1025];
    let r = sub_path_ok(&too_long);
    assert(!r);
}

}
