use vstd::prelude::*;

verus! {

/// A Windows path separator: `\` or `/`.
spec fn sep(b: u8) -> bool {
    b == 0x5cu8 || b == 0x2fu8
}

/// An ASCII letter.
spec fn letter(b: u8) -> bool {
    (0x41u8 <= b && b <= 0x5au8) || (0x61u8 <= b && b <= 0x7au8)
}

/// A whole `..` segment starts at `i`: preceded by the start or a separator,
/// followed by the end or a separator (what `split(['\\', '/'])` yields as "..").
spec fn dotdot_at(s: Seq<u8>, i: int) -> bool {
    0 <= i && i + 1 < s.len() && s[i] == 0x2eu8 && s[i + 1] == 0x2eu8
        && (i == 0 || sep(s[i - 1])) && (i + 2 == s.len() || sep(s[i + 2]))
}

/// `X:\` or `X:/` in front and no `..` segment anywhere.
spec fn local_drive(s: Seq<u8>) -> bool {
    s.len() >= 3 && letter(s[0]) && s[1] == 0x3au8 && sep(s[2]) && !(exists|i: int| dotdot_at(s, i))
}

/* EXECUTABLE_ITEMS */

fn local_drive_path(s: &[u8]) -> (result: bool)
    ensures
        result == local_drive(s@),
        s@.len() >= 2 && sep(s@[0]) && sep(s@[1]) ==> !result,
        s@.len() < 3 ==> !result,
        (exists|i: int| dotdot_at(s@, i)) ==> !result,
{
/* EXECUTABLE_BODY */
}

fn main() {
    // D:\Asagiri
    let a: [u8; 10] = [b'D', b':', b'\\', b'A', b's', b'a', b'g', b'i', b'r', b'i'];
    let r = local_drive_path(&a);
    assert(r);
    // e:/x
    let b: [u8; 4] = [b'e', b':', b'/', b'x'];
    let r = local_drive_path(&b);
    assert(r);
    // z:\ (a drive root)
    let root: [u8; 3] = [b'z', b':', b'\\'];
    let r = local_drive_path(&root);
    assert(r);
    // D:\a\..\b
    let up: [u8; 9] = [b'D', b':', b'\\', b'a', b'\\', b'.', b'.', b'\\', b'b'];
    assert(dotdot_at(up@, 5));
    let r = local_drive_path(&up);
    assert(!r);
    // D:\a\.. (at the end)
    let up_end: [u8; 7] = [b'D', b':', b'\\', b'a', b'\\', b'.', b'.'];
    assert(dotdot_at(up_end@, 5));
    let r = local_drive_path(&up_end);
    assert(!r);
    // D:\..a and D:\a..\b are names, not parent traversal
    let name: [u8; 6] = [b'D', b':', b'\\', b'.', b'.', b'a'];
    let r = local_drive_path(&name);
    assert(r);
    let name2: [u8; 8] = [b'D', b':', b'\\', b'a', b'.', b'.', b'\\', b'b'];
    let r = local_drive_path(&name2);
    assert(r);
    // \\nas\share
    let unc: [u8; 11] = [b'\\', b'\\', b'n', b'a', b's', b'\\', b's', b'h', b'a', b'r', b'e'];
    let r = local_drive_path(&unc);
    assert(!r);
    // C:foo, C:, 1:\x, @:\x, [:\x
    let rel: [u8; 5] = [b'C', b':', b'f', b'o', b'o'];
    let r = local_drive_path(&rel);
    assert(!r);
    let short: [u8; 2] = [b'C', b':'];
    let r = local_drive_path(&short);
    assert(!r);
    let digit: [u8; 4] = [b'1', b':', b'\\', b'x'];
    let r = local_drive_path(&digit);
    assert(!r);
    let at: [u8; 4] = [b'@', b':', b'\\', b'x'];
    let r = local_drive_path(&at);
    assert(!r);
    let bracket: [u8; 4] = [b'[', b':', b'\\', b'x'];
    let r = local_drive_path(&bracket);
    assert(!r);
    let empty: [u8; 0] = [];
    let r = local_drive_path(&empty);
    assert(!r);
}

}
