use vstd::prelude::*;

verus! {

/// An ASCII letter, as `u8::is_ascii_alphabetic` decides.
spec fn letter(b: u8) -> bool {
    (0x41 <= b && b <= 0x5a) || (0x61 <= b && b <= 0x7a)
}

/// `p` is `\\?\` (bytes 5c 5c 3f 5c), a drive letter, `:` and `\` or `/`:
/// an extended-length path to a drive.
spec fn extended_drive(p: Seq<u8>) -> bool {
    p.len() >= 7
        && p[0] == 0x5c && p[1] == 0x5c && p[2] == 0x3f && p[3] == 0x5c
        && letter(p[4]) && p[5] == 0x3a && (p[6] == 0x5c || p[6] == 0x2f)
}

/* EXECUTABLE_ITEMS */

fn win32_prefix_len(path: &[u8]) -> (result: usize)
    ensures
        extended_drive(path@) ==> result == 4,
        !extended_drive(path@) ==> result == 0,
        result <= path@.len(),
        result == 4 ==> path@.subrange(0, 4) =~= seq![0x5cu8, 0x5c, 0x3f, 0x5c],
{
/* EXECUTABLE_BODY */
}

fn main() {
    let drive = [0x5cu8, 0x5c, 0x3f, 0x5c, 0x43, 0x3a, 0x5c, 0x78];
    let n = win32_prefix_len(&drive);
    assert(n == 4);
    let shortest = [0x5cu8, 0x5c, 0x3f, 0x5c, 0x7a, 0x3a, 0x2f];
    let n = win32_prefix_len(&shortest);
    assert(n == 4);
    let no_separator = [0x5cu8, 0x5c, 0x3f, 0x5c, 0x43, 0x3a];
    let n = win32_prefix_len(&no_separator);
    assert(n == 0);
    // \\?\UNC\s
    let unc = [0x5cu8, 0x5c, 0x3f, 0x5c, 0x55, 0x4e, 0x43, 0x5c, 0x73];
    let n = win32_prefix_len(&unc);
    assert(n == 0);
    // \\?\1:\ (a digit is no drive letter)
    let digit = [0x5cu8, 0x5c, 0x3f, 0x5c, 0x31, 0x3a, 0x5c];
    let n = win32_prefix_len(&digit);
    assert(n == 0);
    // \\.\C:\ (device namespace, not extended-length)
    let device = [0x5cu8, 0x5c, 0x2e, 0x5c, 0x43, 0x3a, 0x5c];
    let n = win32_prefix_len(&device);
    assert(n == 0);
    // C:\x (already plain)
    let plain = [0x43u8, 0x3a, 0x5c, 0x78];
    let n = win32_prefix_len(&plain);
    assert(n == 0);
    // `@` and `[` sit just outside the uppercase letters, '`' and `{` outside the lowercase.
    let at = [0x5cu8, 0x5c, 0x3f, 0x5c, 0x40, 0x3a, 0x5c];
    let n = win32_prefix_len(&at);
    assert(n == 0);
    let brace = [0x5cu8, 0x5c, 0x3f, 0x5c, 0x7b, 0x3a, 0x5c];
    let n = win32_prefix_len(&brace);
    assert(n == 0);
    let empty: [u8; 0] = [];
    let n = win32_prefix_len(&empty);
    assert(n == 0);
}

}
