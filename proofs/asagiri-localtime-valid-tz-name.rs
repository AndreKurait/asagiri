use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// A byte a zone name may hold: ASCII letters, digits, _ + - . and the separator /.
spec fn name_byte(b: u8) -> bool {
    (b'A' <= b <= b'Z') || (b'a' <= b <= b'z') || (b'0' <= b <= b'9')
        || b == b'_' || b == b'+' || b == b'-' || b == b'.' || b == b'/'
}

// A component "." starts at s: a dot with a separator or the end on each side.
spec fn dot1(b: Seq<u8>, s: int) -> bool {
    0 <= s < b.len() && b[s] == b'.'
        && (s == 0 || b[s - 1] == b'/')
        && (s + 1 == b.len() || b[s + 1] == b'/')
}

// A component ".." starts at s.
spec fn dot2(b: Seq<u8>, s: int) -> bool {
    0 <= s && s + 1 < b.len() && b[s] == b'.' && b[s + 1] == b'.'
        && (s == 0 || b[s - 1] == b'/')
        && (s + 2 == b.len() || b[s + 2] == b'/')
}

// What splitting on '/' says: 1..=255 allowed bytes, no empty component
// (no leading, trailing or doubled '/'), and no "." or ".." component.
spec fn zone_name(b: Seq<u8>) -> bool {
    1 <= b.len() <= 255
        && (forall|i: int| 0 <= i < b.len() ==> name_byte(#[trigger] b[i]))
        && b[0] != b'/'
        && b[b.len() - 1] != b'/'
        && (forall|i: int| 0 <= i && i + 1 < b.len() ==> !(#[trigger] b[i] == b'/' && b[i + 1] == b'/'))
        && (forall|s: int| !dot1(b, s))
        && (forall|s: int| !dot2(b, s))
}

// The UTF-8 bytes of `tz` (what `str::as_bytes` returns).
spec fn utf8(tz: &str) -> Seq<u8> {
    vstd::utf8::encode_utf8(tz@)
}

fn valid_tz_name(tz: &str) -> (result: bool)
    ensures
        result == zone_name(utf8(tz)),
        result ==> 1 <= utf8(tz).len() <= 255,
        result ==> utf8(tz)[0] != b'/',
        result ==> forall|i: int| 0 <= i < utf8(tz).len() ==> {
            let b = #[trigger] utf8(tz)[i];
            b != b'\\' && b != 0u8 && b != b':' && b != b'\n' && b != b' ' && b < 0x80u8
        },
        result ==> forall|s: int| !dot2(utf8(tz), s),
{
/* EXECUTABLE_BODY */
}

fn main() {
    let ok = valid_tz_name("Asia/Shanghai");
    proof {
        reveal_strlit("Asia/Shanghai");
        vstd::utf8::is_ascii_chars_encode_utf8("Asia/Shanghai"@);
    }
    assert(ok);
    let ok = valid_tz_name("Etc/GMT+5");
    proof {
        reveal_strlit("Etc/GMT+5");
        vstd::utf8::is_ascii_chars_encode_utf8("Etc/GMT+5"@);
    }
    assert(ok);
    let ok = valid_tz_name("U");
    proof {
        reveal_strlit("U");
        vstd::utf8::is_ascii_chars_encode_utf8("U"@);
    }
    assert(ok);
    let ok = valid_tz_name("a/.../.b");
    proof {
        reveal_strlit("a/.../.b");
        vstd::utf8::is_ascii_chars_encode_utf8("a/.../.b"@);
    }
    assert(ok);
    let refused = valid_tz_name("");
    proof {
        reveal_strlit("");
        vstd::utf8::is_ascii_chars_encode_utf8(""@);
    }
    assert(!refused);
    let refused = valid_tz_name("/etc");
    proof {
        reveal_strlit("/etc");
        vstd::utf8::is_ascii_chars_encode_utf8("/etc"@);
    }
    assert(!refused);
    let refused = valid_tz_name("UTC/");
    proof {
        reveal_strlit("UTC/");
        vstd::utf8::is_ascii_chars_encode_utf8("UTC/"@);
    }
    assert(!refused);
    let refused = valid_tz_name("a//b");
    proof {
        reveal_strlit("a//b");
        vstd::utf8::is_ascii_chars_encode_utf8("a//b"@);
        assert(utf8("a//b")[1] == b'/' && utf8("a//b")[2] == b'/');
    }
    assert(!refused);
    let refused = valid_tz_name("..");
    proof {
        reveal_strlit("..");
        vstd::utf8::is_ascii_chars_encode_utf8(".."@);
        assert(dot2(utf8(".."), 0));
    }
    assert(!refused);
    let refused = valid_tz_name("a/./b");
    proof {
        reveal_strlit("a/./b");
        vstd::utf8::is_ascii_chars_encode_utf8("a/./b"@);
        assert(dot1(utf8("a/./b"), 2));
    }
    assert(!refused);
    let refused = valid_tz_name("a/..");
    proof {
        reveal_strlit("a/..");
        vstd::utf8::is_ascii_chars_encode_utf8("a/.."@);
        assert(dot2(utf8("a/.."), 2));
    }
    assert(!refused);
    let refused = valid_tz_name("a\\b");
    proof {
        reveal_strlit("a\\b");
        vstd::utf8::is_ascii_chars_encode_utf8("a\\b"@);
        assert(!name_byte(utf8("a\\b")[1]));
    }
    assert(!refused);
}

}
