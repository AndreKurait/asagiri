use vstd::prelude::*;

verus! {

// The UTF-8 bytes of `name` (what `str::as_bytes` returns).
spec fn utf8(name: &str) -> Seq<u8> {
    vstd::utf8::encode_utf8(name@)
}

// What a registry host key may hold: an ASCII letter or digit, `.`, `-`, `:`, `[`, `]` or `_`.
spec fn key_byte(b: u8) -> bool {
    (b'0' <= b <= b'9') || (b'A' <= b <= b'Z') || (b'a' <= b <= b'z')
        || b == b'.' || b == b'-' || b == b':' || b == b'[' || b == b']' || b == b'_'
}

// A host (and port) of 1 to 253 such bytes.
spec fn host_key(b: Seq<u8>) -> bool {
    1 <= b.len() <= 253 && forall|i: int| 0 <= i < b.len() ==> key_byte(#[trigger] b[i])
}

fn plain_registry_key(key: &str, hub: &str) -> (result: bool)
    ensures
        result == (key@ == hub@ || host_key(utf8(key))),
        key@ == hub@ ==> result,
        key@ != hub@ && utf8(key).len() == 0 ==> !result,
        key@ != hub@ && utf8(key).len() > 253 ==> !result,
        result && key@ != hub@ ==> forall|i: int| 0 <= i < utf8(key).len() ==> {
            let b = #[trigger] utf8(key)[i];
            b != 10u8 && b != 13u8 && b != b' ' && b != b'/' && b != b'@' && b != b'%' && b != 0u8 && b < 0x80u8
        },
{
/* EXECUTABLE_BODY */
}

fn main() {
    let r = plain_registry_key("https://index.docker.io/v1/", "https://index.docker.io/v1/");
    proof {
        reveal_strlit("https://index.docker.io/v1/");
        reveal_strlit("https://index.docker.io/v1/");
        vstd::utf8::is_ascii_chars_encode_utf8("https://index.docker.io/v1/"@);
    }
    assert(r);
    let r = plain_registry_key("localhost:5000", "https://index.docker.io/v1/");
    proof {
        reveal_strlit("localhost:5000");
        reveal_strlit("https://index.docker.io/v1/");
        vstd::utf8::is_ascii_chars_encode_utf8("localhost:5000"@);
        assert(host_key(utf8("localhost:5000")));
    }
    assert(r);
    let r = plain_registry_key("ghcr.io", "https://index.docker.io/v1/");
    proof {
        reveal_strlit("ghcr.io");
        reveal_strlit("https://index.docker.io/v1/");
        vstd::utf8::is_ascii_chars_encode_utf8("ghcr.io"@);
        assert(host_key(utf8("ghcr.io")));
    }
    assert(r);
    let r = plain_registry_key("[::1]:5000", "https://index.docker.io/v1/");
    proof {
        reveal_strlit("[::1]:5000");
        reveal_strlit("https://index.docker.io/v1/");
        vstd::utf8::is_ascii_chars_encode_utf8("[::1]:5000"@);
        assert(host_key(utf8("[::1]:5000")));
    }
    assert(r);
    let r = plain_registry_key("my_reg.example-1.io", "https://index.docker.io/v1/");
    proof {
        reveal_strlit("my_reg.example-1.io");
        reveal_strlit("https://index.docker.io/v1/");
        vstd::utf8::is_ascii_chars_encode_utf8("my_reg.example-1.io"@);
        assert(host_key(utf8("my_reg.example-1.io")));
    }
    assert(r);
    let r = plain_registry_key("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa", "https://index.docker.io/v1/");
    proof {
        reveal_strlit("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa");
        reveal_strlit("https://index.docker.io/v1/");
        vstd::utf8::is_ascii_chars_encode_utf8("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"@);
        assert(host_key(utf8("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa")));
    }
    assert(r);
    let r = plain_registry_key("", "https://index.docker.io/v1/");
    proof {
        reveal_strlit("");
        reveal_strlit("https://index.docker.io/v1/");
        vstd::utf8::is_ascii_chars_encode_utf8(""@);
    }
    assert(!r);
    let r = plain_registry_key("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa", "https://index.docker.io/v1/");
    proof {
        reveal_strlit("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa");
        reveal_strlit("https://index.docker.io/v1/");
        vstd::utf8::is_ascii_chars_encode_utf8("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"@);
    }
    assert(!r);
    let r = plain_registry_key("ghcr.io\nget", "https://index.docker.io/v1/");
    proof {
        reveal_strlit("ghcr.io\nget");
        reveal_strlit("https://index.docker.io/v1/");
        vstd::utf8::is_ascii_chars_encode_utf8("ghcr.io\nget"@);
        assert(!key_byte(utf8("ghcr.io\nget")[7]));
    }
    assert(!r);
    let r = plain_registry_key("a b", "https://index.docker.io/v1/");
    proof {
        reveal_strlit("a b");
        reveal_strlit("https://index.docker.io/v1/");
        vstd::utf8::is_ascii_chars_encode_utf8("a b"@);
        assert(!key_byte(utf8("a b")[1]));
    }
    assert(!r);
    let r = plain_registry_key("https://ghcr.io", "https://index.docker.io/v1/");
    proof {
        reveal_strlit("https://ghcr.io");
        reveal_strlit("https://index.docker.io/v1/");
        vstd::utf8::is_ascii_chars_encode_utf8("https://ghcr.io"@);
        assert(!key_byte(utf8("https://ghcr.io")[6]));
    }
    assert(!r);
    let r = plain_registry_key("me@ghcr.io", "https://index.docker.io/v1/");
    proof {
        reveal_strlit("me@ghcr.io");
        reveal_strlit("https://index.docker.io/v1/");
        vstd::utf8::is_ascii_chars_encode_utf8("me@ghcr.io"@);
        assert(!key_byte(utf8("me@ghcr.io")[2]));
    }
    assert(!r);
    let r = plain_registry_key("a%0a", "https://index.docker.io/v1/");
    proof {
        reveal_strlit("a%0a");
        reveal_strlit("https://index.docker.io/v1/");
        vstd::utf8::is_ascii_chars_encode_utf8("a%0a"@);
        assert(!key_byte(utf8("a%0a")[1]));
    }
    assert(!r);
}

}
