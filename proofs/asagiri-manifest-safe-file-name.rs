use vstd::prelude::*;
use vstd::utf8::*;

verus! {

/* EXECUTABLE_ITEMS */

// The UTF-8 bytes of `s` (what `str::as_bytes` returns).
spec fn utf8(s: &str) -> Seq<u8> {
    encode_utf8(s@)
}

// A byte a plain file name may hold: an ASCII letter or digit, `.`, `_` or `-`.
spec fn name_byte(b: u8) -> bool {
    (b'a' <= b <= b'z') || (b'A' <= b <= b'Z') || (b'0' <= b <= b'9') || b == b'.' || b == b'_' || b == b'-'
}

// A plain file name: 1 to 64 name bytes, the first not a dot.
spec fn plain_name(n: Seq<u8>) -> bool {
    1 <= n.len() <= 64 && n[0] != b'.' && forall|i: int| 0 <= i < n.len() ==> name_byte(#[trigger] n[i])
}

fn safe_file_name(s: &str) -> (result: bool)
    ensures
        result == plain_name(utf8(s)),
        result ==> 1 <= utf8(s).len() <= 64,
        result ==> utf8(s)[0] != b'.',
        result ==> utf8(s) != seq![b'.'] && utf8(s) != seq![b'.', b'.'],
        result ==> forall|i: int| 0 <= i < utf8(s).len() ==> {
            let b = #[trigger] utf8(s)[i];
            b != b'/' && b != b'\\' && b != 0u8 && b != b' ' && b != b':' && b < 0x80u8
        },
{
/* EXECUTABLE_BODY */
}

fn accepted_witnesses() {
    proof {
        reveal_strlit("icon.png");
        is_ascii_chars_encode_utf8("icon.png"@);
        reveal_strlit("a");
        is_ascii_chars_encode_utf8("a"@);
        reveal_strlit("A-Z_0.9");
        is_ascii_chars_encode_utf8("A-Z_0.9"@);
        reveal_strlit("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa");
        is_ascii_chars_encode_utf8("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"@);
    }
    let icon = safe_file_name("icon.png");
    assert(icon);
    let one = safe_file_name("a");
    assert(one);
    let mixed = safe_file_name("A-Z_0.9");
    assert(mixed);
    // 64 bytes: the longest accepted.
    let longest = safe_file_name("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa");
    assert(longest);
}

fn refused_witnesses() {
    proof {
        reveal_strlit("");
        is_ascii_chars_encode_utf8(""@);
        reveal_strlit("..");
        is_ascii_chars_encode_utf8(".."@);
        reveal_strlit(".hidden");
        is_ascii_chars_encode_utf8(".hidden"@);
        reveal_strlit("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa");
        is_ascii_chars_encode_utf8("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"@);
        reveal_strlit("a/b");
        is_ascii_chars_encode_utf8("a/b"@);
        reveal_strlit("a b");
        is_ascii_chars_encode_utf8("a b"@);
    }
    let empty = safe_file_name("");
    assert(!empty);
    let up = safe_file_name("..");
    assert(!up);
    let hidden = safe_file_name(".hidden");
    assert(!hidden);
    // 65 bytes: one too many.
    let long = safe_file_name("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa");
    assert(!long);
    let folder = safe_file_name("a/b");
    assert(utf8("a/b")[1] == b'/');
    assert(!folder);
    let space = safe_file_name("a b");
    assert(utf8("a b")[1] == b' ');
    assert(!space);
}

fn main() {
    accepted_witnesses();
    refused_witnesses();
    let wasm = safe_file_name("plugin.wasm");
    proof {
        reveal_strlit("plugin.wasm");
        is_ascii_chars_encode_utf8("plugin.wasm"@);
    }
    assert(wasm);
}

}
