use vstd::prelude::*;

verus! {

// The UTF-8 bytes of `name` (what `str::as_bytes` returns).
spec fn utf8(name: &str) -> Seq<u8> {
    vstd::utf8::encode_utf8(name@)
}

// What a helper's name may hold: an ASCII letter or digit, `-`, `_` or `.`.
spec fn helper_byte(b: u8) -> bool {
    (b'0' <= b <= b'9') || (b'A' <= b <= b'Z') || (b'a' <= b <= b'z') || b == b'-' || b == b'_' || b == b'.'
}

// A name that `docker-credential-<name>` keeps one file name in the folder.
spec fn helper_file_part(b: Seq<u8>) -> bool {
    b.len() >= 1 && b[0] != b'.' && forall|i: int| 0 <= i < b.len() ==> helper_byte(#[trigger] b[i])
}

fn valid_helper(name: &str) -> (result: bool)
    ensures
        result == helper_file_part(utf8(name)),
        utf8(name).len() == 0 ==> !result,
        utf8(name).len() > 0 && utf8(name)[0] == b'.' ==> !result,
        result ==> forall|i: int| 0 <= i < utf8(name).len() ==> {
            let b = #[trigger] utf8(name)[i];
            b != b'/' && b != 0x5cu8 && b != 0u8 && b != b' ' && b != b':' && b < 0x80u8
        },
{
/* EXECUTABLE_BODY */
}

fn main() {
    let r = valid_helper("osxkeychain");
    proof {
        reveal_strlit("osxkeychain");
        vstd::utf8::is_ascii_chars_encode_utf8("osxkeychain"@);
        assert(helper_file_part(utf8("osxkeychain")));
    }
    assert(r);
    let r = valid_helper("ecr-login");
    proof {
        reveal_strlit("ecr-login");
        vstd::utf8::is_ascii_chars_encode_utf8("ecr-login"@);
        assert(helper_file_part(utf8("ecr-login")));
    }
    assert(r);
    let r = valid_helper("a..b");
    proof {
        reveal_strlit("a..b");
        vstd::utf8::is_ascii_chars_encode_utf8("a..b"@);
        assert(helper_file_part(utf8("a..b")));
    }
    assert(r);
    let r = valid_helper("A_9");
    proof {
        reveal_strlit("A_9");
        vstd::utf8::is_ascii_chars_encode_utf8("A_9"@);
        assert(helper_file_part(utf8("A_9")));
    }
    assert(r);
    let r = valid_helper("x");
    proof {
        reveal_strlit("x");
        vstd::utf8::is_ascii_chars_encode_utf8("x"@);
        assert(helper_file_part(utf8("x")));
    }
    assert(r);
    let r = valid_helper("");
    proof {
        reveal_strlit("");
        vstd::utf8::is_ascii_chars_encode_utf8(""@);
    }
    assert(!r);
    let r = valid_helper(".");
    proof {
        reveal_strlit(".");
        vstd::utf8::is_ascii_chars_encode_utf8("."@);
    }
    assert(!r);
    let r = valid_helper("..");
    proof {
        reveal_strlit("..");
        vstd::utf8::is_ascii_chars_encode_utf8(".."@);
    }
    assert(!r);
    let r = valid_helper("../evil");
    proof {
        reveal_strlit("../evil");
        vstd::utf8::is_ascii_chars_encode_utf8("../evil"@);
        assert(!helper_byte(utf8("../evil")[2]));
    }
    assert(!r);
    let r = valid_helper("a/b");
    proof {
        reveal_strlit("a/b");
        vstd::utf8::is_ascii_chars_encode_utf8("a/b"@);
        assert(!helper_byte(utf8("a/b")[1]));
    }
    assert(!r);
    let r = valid_helper("a\\b");
    proof {
        reveal_strlit("a\\b");
        vstd::utf8::is_ascii_chars_encode_utf8("a\\b"@);
        assert(!helper_byte(utf8("a\\b")[1]));
    }
    assert(!r);
    let r = valid_helper("pass ");
    proof {
        reveal_strlit("pass ");
        vstd::utf8::is_ascii_chars_encode_utf8("pass "@);
        assert(!helper_byte(utf8("pass ")[4]));
    }
    assert(!r);
}

}
