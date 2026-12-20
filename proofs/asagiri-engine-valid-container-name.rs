use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// An ASCII letter or digit.
spec fn alnum(b: u8) -> bool {
    (b'0' <= b <= b'9') || (b'A' <= b <= b'Z') || (b'a' <= b <= b'z')
}

// A byte a container name may hold: an ASCII letter or digit, `_`, `.` or `-`.
spec fn name_byte(b: u8) -> bool {
    alnum(b) || b == b'_' || b == b'.' || b == b'-'
}

// The UTF-8 bytes of `s` (what `str::as_bytes` returns).
spec fn utf8(s: &str) -> Seq<u8> {
    vstd::utf8::encode_utf8(s@)
}

// Docker's `[a-zA-Z0-9][a-zA-Z0-9_.-]*` over the bytes.
spec fn container_name(s: Seq<u8>) -> bool {
    s.len() >= 1 && alnum(s[0]) && (forall|i: int| 0 <= i < s.len() ==> name_byte(#[trigger] s[i]))
}

fn valid_container_name(n: &str) -> (result: bool)
    ensures
        result == container_name(utf8(n)),
        utf8(n).len() == 0 ==> !result,
        result ==> utf8(n)[0] != b'.' && utf8(n)[0] != b'-' && utf8(n)[0] != b'_',
        result ==> forall|i: int| 0 <= i < utf8(n).len() ==> {
            let b = #[trigger] utf8(n)[i];
            b != b'/' && b != b' ' && b != b':' && b >= 0x20u8 && b < 0x7fu8
        },
{
/* EXECUTABLE_BODY */
}

fn main() {
    let one = valid_container_name("a");
    proof {
        reveal_strlit("a");
        vstd::utf8::is_ascii_chars_encode_utf8("a"@);
        let s = utf8("a");
        assert(forall|i: int| 0 <= i < s.len() ==> name_byte(#[trigger] s[i]));
    }
    assert(one);
    let mixed = valid_container_name("my_db-1.x");
    proof {
        reveal_strlit("my_db-1.x");
        vstd::utf8::is_ascii_chars_encode_utf8("my_db-1.x"@);
        let s = utf8("my_db-1.x");
        assert(forall|i: int| 0 <= i < s.len() ==> name_byte(#[trigger] s[i]));
    }
    assert(mixed);
    let digit = valid_container_name("0DB");
    proof {
        reveal_strlit("0DB");
        vstd::utf8::is_ascii_chars_encode_utf8("0DB"@);
        let s = utf8("0DB");
        assert(forall|i: int| 0 <= i < s.len() ==> name_byte(#[trigger] s[i]));
    }
    assert(digit);
    let empty = valid_container_name("");
    proof {
        reveal_strlit("");
        vstd::utf8::is_ascii_chars_encode_utf8(""@);
    }
    assert(!empty);
    let dot = valid_container_name(".db");
    proof {
        reveal_strlit(".db");
        vstd::utf8::is_ascii_chars_encode_utf8(".db"@);
        assert(utf8(".db")[0] == b'.');
    }
    assert(!dot);
    let under = valid_container_name("_db");
    proof {
        reveal_strlit("_db");
        vstd::utf8::is_ascii_chars_encode_utf8("_db"@);
        assert(utf8("_db")[0] == b'_');
    }
    assert(!under);
    let space = valid_container_name("d b");
    proof {
        reveal_strlit("d b");
        vstd::utf8::is_ascii_chars_encode_utf8("d b"@);
        assert(!name_byte(utf8("d b")[1]));
    }
    assert(!space);
    let slash = valid_container_name("d/b");
    proof {
        reveal_strlit("d/b");
        vstd::utf8::is_ascii_chars_encode_utf8("d/b"@);
        assert(!name_byte(utf8("d/b")[1]));
    }
    assert(!slash);
}

}
