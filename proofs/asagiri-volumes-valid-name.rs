use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// The UTF-8 bytes of a string (what `str::as_bytes` returns).
spec fn utf8(s: &str) -> Seq<u8> {
    vstd::utf8::encode_utf8(s@)
}

spec fn alnum(b: u8) -> bool {
    (b'0' <= b <= b'9') || (b'A' <= b <= b'Z') || (b'a' <= b <= b'z')
}

// A byte Docker allows after the first: a letter, a digit, `_`, `.` or `-`.
spec fn name_byte(b: u8) -> bool {
    alnum(b) || b == b'_' || b == b'.' || b == b'-'
}

// `[a-zA-Z0-9][a-zA-Z0-9_.-]*` over the bytes of the name.
spec fn docker_name(s: Seq<u8>) -> bool {
    s.len() > 0 && alnum(s[0]) && forall|k: int| 0 <= k < s.len() ==> name_byte(#[trigger] s[k])
}

fn valid_name(name: &str) -> (result: bool)
    ensures
        result == docker_name(utf8(name)),
        result ==> utf8(name).len() > 0,
        result ==> utf8(name)[0] != b'.',
        result ==> forall|k: int| 0 <= k < utf8(name).len() ==> #[trigger] utf8(name)[k] != b'/',
        result ==> forall|k: int| 0 <= k < utf8(name).len() ==> #[trigger] utf8(name)[k] != 0u8,
        result ==> forall|k: int| 0 <= k < utf8(name).len() ==> #[trigger] utf8(name)[k] < 0x80u8,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let plain = valid_name("reuse");
    proof {
        reveal_strlit("reuse");
        vstd::utf8::is_ascii_chars_encode_utf8("reuse"@);
    }
    assert(plain);
    let every_class = valid_name("Az09_.-");
    proof {
        reveal_strlit("Az09_.-");
        vstd::utf8::is_ascii_chars_encode_utf8("Az09_.-"@);
    }
    assert(every_class);
    let one = valid_name("9");
    proof {
        reveal_strlit("9");
        vstd::utf8::is_ascii_chars_encode_utf8("9"@);
    }
    assert(one);
    let empty = valid_name("");
    proof {
        reveal_strlit("");
        vstd::utf8::is_ascii_chars_encode_utf8(""@);
    }
    assert(!empty);
    let dot = valid_name(".");
    proof {
        reveal_strlit(".");
        vstd::utf8::is_ascii_chars_encode_utf8("."@);
    }
    assert(!dot);
    let climb = valid_name("../reuse");
    proof {
        reveal_strlit("../reuse");
        vstd::utf8::is_ascii_chars_encode_utf8("../reuse"@);
    }
    assert(!climb);
    let removing = valid_name(".removing-1-0");
    proof {
        reveal_strlit(".removing-1-0");
        vstd::utf8::is_ascii_chars_encode_utf8(".removing-1-0"@);
    }
    assert(!removing);
    let leading_dash = valid_name("-v");
    proof {
        reveal_strlit("-v");
        vstd::utf8::is_ascii_chars_encode_utf8("-v"@);
    }
    assert(!leading_dash);
    let slash = valid_name("a/b");
    proof {
        reveal_strlit("a/b");
        vstd::utf8::is_ascii_chars_encode_utf8("a/b"@);
        assert(utf8("a/b")[1] == b'/');
    }
    assert(!slash);
    let last = valid_name("ab ");
    proof {
        reveal_strlit("ab ");
        vstd::utf8::is_ascii_chars_encode_utf8("ab "@);
        assert(utf8("ab ")[2] == b' ');
    }
    assert(!last);
}

}
