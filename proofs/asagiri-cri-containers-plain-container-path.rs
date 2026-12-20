use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// A byte that would end or split a guest mount line: TAB, LF, CR or NUL.
spec fn line_byte(b: u8) -> bool {
    b == 9u8 || b == 10u8 || b == 13u8 || b == 0u8
}

// The UTF-8 bytes of `p` (what `str::as_bytes` returns).
spec fn utf8(p: &str) -> Seq<u8> {
    vstd::utf8::encode_utf8(p@)
}

// An absolute path of at most 4096 bytes without a line byte.
spec fn plain(p: &str) -> bool {
    &&& utf8(p).len() > 0
    &&& utf8(p)[0] == b'/'
    &&& utf8(p).len() <= 4096
    &&& forall|i: int| 0 <= i < utf8(p).len() ==> !line_byte(#[trigger] utf8(p)[i])
}

fn plain_container_path(p: &str) -> (result: bool)
    ensures
        result == plain(p),
        result ==> utf8(p).len() > 0 && utf8(p)[0] == b'/',
        result ==> utf8(p).len() <= 4096,
        (exists|i: int| 0 <= i < utf8(p).len() && line_byte(#[trigger] utf8(p)[i])) ==> !result,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let data = plain_container_path("/data");
    proof {
        reveal_strlit("/data");
        vstd::utf8::is_ascii_chars_encode_utf8("/data"@);
    }
    assert(data);
    let root = plain_container_path("/");
    proof {
        reveal_strlit("/");
        vstd::utf8::is_ascii_chars_encode_utf8("/"@);
    }
    assert(root);
    let tab = plain_container_path("/data\tx\trw");
    proof {
        reveal_strlit("/data\tx\trw");
        vstd::utf8::is_ascii_chars_encode_utf8("/data\tx\trw"@);
        assert(utf8("/data\tx\trw")[5] == 9u8);
    }
    assert(!tab);
    let newline = plain_container_path("/a\nb");
    proof {
        reveal_strlit("/a\nb");
        vstd::utf8::is_ascii_chars_encode_utf8("/a\nb"@);
        assert(utf8("/a\nb")[2] == 10u8);
    }
    assert(!newline);
    let cr = plain_container_path("/a\r");
    proof {
        reveal_strlit("/a\r");
        vstd::utf8::is_ascii_chars_encode_utf8("/a\r"@);
        assert(utf8("/a\r")[2] == 13u8);
    }
    assert(!cr);
    let nul = plain_container_path("/a\0");
    proof {
        reveal_strlit("/a\0");
        vstd::utf8::is_ascii_chars_encode_utf8("/a\0"@);
        assert(utf8("/a\0")[2] == 0u8);
    }
    assert(!nul);
    let relative = plain_container_path("rel");
    proof {
        reveal_strlit("rel");
        vstd::utf8::is_ascii_chars_encode_utf8("rel"@);
    }
    assert(!relative);
    let empty = plain_container_path("");
    proof {
        reveal_strlit("");
        vstd::utf8::is_ascii_chars_encode_utf8(""@);
    }
    assert(!empty);
}

}
