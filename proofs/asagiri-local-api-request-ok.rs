use vstd::prelude::*;

verus! {

// The UTF-8 bytes of `s` (what `str::as_bytes` returns).
spec fn utf8(s: &str) -> Seq<u8> {
    vstd::utf8::encode_utf8(s@)
}

// A visible ASCII byte: not a space, control byte, DEL or non-ASCII.
spec fn visible(b: u8) -> bool {
    0x21u8 <= b <= 0x7eu8
}

// A request target the request line can carry: `/`, then visible ASCII only.
spec fn request_path(b: Seq<u8>) -> bool {
    1 <= b.len() && b[0] == b'/' && forall|i: int| 0 <= i < b.len() ==> visible(#[trigger] b[i])
}

fn request_ok(method: &str, path: &str) -> (result: bool)
    ensures
        result == ((method@ == "GET"@ || method@ == "POST"@) && request_path(utf8(path))),
        !(method@ == "GET"@ || method@ == "POST"@) ==> !result,
        utf8(path).len() == 0 ==> !result,
        utf8(path).len() > 0 && utf8(path)[0] != b'/' ==> !result,
        result ==> forall|i: int| 0 <= i < utf8(path).len() ==> {
            let b = #[trigger] utf8(path)[i];
            b != b' ' && b != b'\r' && b != b'\n' && b != 0u8 && b != 0x7fu8 && b < 0x80u8
        },
{
/* EXECUTABLE_BODY */
}

fn main() {
    let get = request_ok("GET", "/info");
    proof {
        reveal_strlit("GET");
        reveal_strlit("/info");
        vstd::utf8::is_ascii_chars_encode_utf8("/info"@);
        assert(request_path(utf8("/info")));
    }
    assert(get);
    let post = request_ok("POST", "/containers/x/start?t=1");
    proof {
        reveal_strlit("POST");
        reveal_strlit("/containers/x/start?t=1");
        vstd::utf8::is_ascii_chars_encode_utf8("/containers/x/start?t=1"@);
        assert(request_path(utf8("/containers/x/start?t=1")));
    }
    assert(post);
    let root = request_ok("GET", "/");
    proof {
        reveal_strlit("/");
        vstd::utf8::is_ascii_chars_encode_utf8("/"@);
        assert(request_path(utf8("/")));
    }
    assert(root);
    let tilde = request_ok("GET", "/~");
    proof {
        reveal_strlit("/~");
        vstd::utf8::is_ascii_chars_encode_utf8("/~"@);
        assert(request_path(utf8("/~")));
    }
    assert(tilde);
    let delete = request_ok("DELETE", "/info");
    proof {
        reveal_strlit("DELETE");
        assert("DELETE"@ != "GET"@ && "DELETE"@ != "POST"@) by {
            assert("DELETE"@.len() != "GET"@.len());
            assert("DELETE"@.len() != "POST"@.len());
        }
    }
    assert(!delete);
    let lower = request_ok("get", "/info");
    proof {
        reveal_strlit("get");
        assert("get"@ != "GET"@) by { assert("get"@[0] != "GET"@[0]); }
        assert("get"@ != "POST"@) by { assert("get"@.len() != "POST"@.len()); }
    }
    assert(!lower);
    let empty = request_ok("GET", "");
    proof {
        reveal_strlit("");
        vstd::utf8::is_ascii_chars_encode_utf8(""@);
    }
    assert(!empty);
    let relative = request_ok("GET", "info");
    proof {
        reveal_strlit("info");
        vstd::utf8::is_ascii_chars_encode_utf8("info"@);
    }
    assert(!relative);
    let space = request_ok("GET", "/a b");
    proof {
        reveal_strlit("/a b");
        vstd::utf8::is_ascii_chars_encode_utf8("/a b"@);
        assert(!visible(utf8("/a b")[2]));
    }
    assert(!space);
    let newline = request_ok("POST", "/a\r\nX: y");
    proof {
        reveal_strlit("/a\r\nX: y");
        vstd::utf8::is_ascii_chars_encode_utf8("/a\r\nX: y"@);
        assert(!visible(utf8("/a\r\nX: y")[2]));
    }
    assert(!newline);
    let del = request_ok("GET", "/\x7f");
    proof {
        reveal_strlit("/\x7f");
        vstd::utf8::is_ascii_chars_encode_utf8("/\x7f"@);
        assert(!visible(utf8("/\x7f")[1]));
    }
    assert(!del);
}

}
