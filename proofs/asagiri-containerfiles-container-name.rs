use vstd::prelude::*;

verus! {

// The UTF-8 bytes of `name` (what `str::as_bytes` returns).
spec fn utf8(name: &str) -> Seq<u8> {
    vstd::utf8::encode_utf8(name@)
}

// What a name may hold: an ASCII letter or digit, `_`, `.` or `-`.
spec fn name_byte(b: u8) -> bool {
    (b'0' <= b <= b'9') || (b'A' <= b <= b'Z') || (b'a' <= b <= b'z') || b == b'_' || b == b'.' || b == b'-'
}

// What a name may not begin with: `.` (a `..` path part) or `-` (a flag).
spec fn name_lead(b: u8) -> bool {
    b == b'.' || b == b'-'
}

// A container name or ID the engine's URL can carry as it is.
spec fn engine_name(b: Seq<u8>) -> bool {
    b.len() >= 1 && !name_lead(b[0]) && forall|i: int| 0 <= i < b.len() ==> name_byte(#[trigger] b[i])
}

fn container_name(name: &str) -> (result: bool)
    ensures
        result == engine_name(utf8(name)),
        utf8(name).len() == 0 ==> !result,
        utf8(name).len() > 0 && name_lead(utf8(name)[0]) ==> !result,
        result ==> forall|i: int| 0 <= i < utf8(name).len() ==> {
            let b = #[trigger] utf8(name)[i];
            b != b'/' && b != b'?' && b != b'%' && b != b'#' && b != b'&' && b != b' ' && b >= 0x21u8 && b < 0x7fu8
        },
{
/* EXECUTABLE_BODY */
}

fn main() {
    let r = container_name("web-1");
    proof {
        reveal_strlit("web-1");
        vstd::utf8::is_ascii_chars_encode_utf8("web-1"@);
        assert(engine_name(utf8("web-1")));
    }
    assert(r);
    let r = container_name("3f2a9c");
    proof {
        reveal_strlit("3f2a9c");
        vstd::utf8::is_ascii_chars_encode_utf8("3f2a9c"@);
        assert(engine_name(utf8("3f2a9c")));
    }
    assert(r);
    let r = container_name("A_b.c-9");
    proof {
        reveal_strlit("A_b.c-9");
        vstd::utf8::is_ascii_chars_encode_utf8("A_b.c-9"@);
        assert(engine_name(utf8("A_b.c-9")));
    }
    assert(r);
    let r = container_name("x");
    proof {
        reveal_strlit("x");
        vstd::utf8::is_ascii_chars_encode_utf8("x"@);
        assert(engine_name(utf8("x")));
    }
    assert(r);
    let r = container_name("");
    proof {
        reveal_strlit("");
        vstd::utf8::is_ascii_chars_encode_utf8(""@);
    }
    assert(!r);
    let r = container_name("-x");
    proof {
        reveal_strlit("-x");
        vstd::utf8::is_ascii_chars_encode_utf8("-x"@);
    }
    assert(!r);
    let r = container_name(".x");
    proof {
        reveal_strlit(".x");
        vstd::utf8::is_ascii_chars_encode_utf8(".x"@);
    }
    assert(!r);
    let r = container_name("../x");
    proof {
        reveal_strlit("../x");
        vstd::utf8::is_ascii_chars_encode_utf8("../x"@);
    }
    assert(!r);
    let r = container_name("a/b");
    proof {
        reveal_strlit("a/b");
        vstd::utf8::is_ascii_chars_encode_utf8("a/b"@);
        assert(!name_byte(utf8("a/b")[1]));
    }
    assert(!r);
    let r = container_name("a?b");
    proof {
        reveal_strlit("a?b");
        vstd::utf8::is_ascii_chars_encode_utf8("a?b"@);
        assert(!name_byte(utf8("a?b")[1]));
    }
    assert(!r);
    let r = container_name("a b");
    proof {
        reveal_strlit("a b");
        vstd::utf8::is_ascii_chars_encode_utf8("a b"@);
        assert(!name_byte(utf8("a b")[1]));
    }
    assert(!r);
    let r = container_name("a%b");
    proof {
        reveal_strlit("a%b");
        vstd::utf8::is_ascii_chars_encode_utf8("a%b"@);
        assert(!name_byte(utf8("a%b")[1]));
    }
    assert(!r);
    let r = container_name("ab~");
    proof {
        reveal_strlit("ab~");
        vstd::utf8::is_ascii_chars_encode_utf8("ab~"@);
        assert(!name_byte(utf8("ab~")[2]));
    }
    assert(!r);
}

}
