use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// The UTF-8 bytes of `text` (what `str::as_bytes` returns).
spec fn utf8(text: &str) -> Seq<u8> {
    vstd::utf8::encode_utf8(text@)
}

spec fn letter(b: u8) -> bool {
    (b'A' <= b && b <= b'Z') || (b'a' <= b && b <= b'z')
}

// The spec starts with `\\?\` or `//?/`.
spec fn long_prefix(s: Seq<u8>) -> bool {
    s.len() >= 4 && s[2] == b'?'
        && ((s[0] == b'\\' && s[1] == b'\\' && s[3] == b'\\') || (s[0] == b'/' && s[1] == b'/' && s[3] == b'/'))
}

// An ASCII letter, `:` and `\` or `/` at offset k.
spec fn drive_at(s: Seq<u8>, k: int) -> bool {
    k + 3 <= s.len() && letter(s[k]) && s[k + 1] == b':' && (s[k + 2] == b'\\' || s[k + 2] == b'/')
}

// The length of the drive prefix: the letter and colon, after the long prefix if there is one.
spec fn prefix_len(s: Seq<u8>) -> int {
    let long: int = if long_prefix(s) { 4 } else { 0 };
    if drive_at(s, long) { long + 2 } else { 0 }
}

fn drive_prefix(spec: &str) -> (result: usize)
    ensures
        result == prefix_len(utf8(spec)),
        result == 0 || result == 2 || result == 6,
        result <= utf8(spec).len(),
        result > 0 ==> utf8(spec)[result - 1] == b':' && letter(utf8(spec)[result - 2]),
        result == 6 ==> long_prefix(utf8(spec)),
        result == 2 ==> drive_at(utf8(spec), 0),
{
/* EXECUTABLE_BODY */
}

fn main() {
    proof {
        reveal_strlit("C:\\src");
        vstd::utf8::is_ascii_chars_encode_utf8("C:\\src"@);
        reveal_strlit("c:/app");
        vstd::utf8::is_ascii_chars_encode_utf8("c:/app"@);
        reveal_strlit("\\\\?\\C:\\src");
        vstd::utf8::is_ascii_chars_encode_utf8("\\\\?\\C:\\src"@);
        reveal_strlit("//?/z:/x");
        vstd::utf8::is_ascii_chars_encode_utf8("//?/z:/x"@);
        reveal_strlit("C:");
        vstd::utf8::is_ascii_chars_encode_utf8("C:"@);
        reveal_strlit("C:x");
        vstd::utf8::is_ascii_chars_encode_utf8("C:x"@);
        reveal_strlit("1:/x");
        vstd::utf8::is_ascii_chars_encode_utf8("1:/x"@);
        reveal_strlit("\\\\?\\UNC\\server");
        vstd::utf8::is_ascii_chars_encode_utf8("\\\\?\\UNC\\server"@);
        reveal_strlit("\\\\.\\C:\\src");
        vstd::utf8::is_ascii_chars_encode_utf8("\\\\.\\C:\\src"@);
        reveal_strlit("");
        vstd::utf8::is_ascii_chars_encode_utf8(""@);
    }
    let backslash = drive_prefix("C:\\src");
    assert(backslash == 2);
    let slash = drive_prefix("c:/app");
    assert(slash == 2);
    let long = drive_prefix("\\\\?\\C:\\src");
    assert(long == 6);
    let long_slash = drive_prefix("//?/z:/x");
    assert(long_slash == 6);
    let bare = drive_prefix("C:");
    assert(bare == 0);
    let no_separator = drive_prefix("C:x");
    assert(no_separator == 0);
    let digit = drive_prefix("1:/x");
    assert(digit == 0);
    let unc = drive_prefix("\\\\?\\UNC\\server");
    assert(unc == 0);
    let device = drive_prefix("\\\\.\\C:\\src");
    assert(device == 0);
    let empty = drive_prefix("");
    assert(empty == 0);
}

}
