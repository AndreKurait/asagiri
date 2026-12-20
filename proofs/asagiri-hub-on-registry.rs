use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// The UTF-8 bytes of `name` (what `str::as_bytes` returns).
spec fn utf8(name: &str) -> Seq<u8> {
    vstd::utf8::encode_utf8(name@)
}

// No `/` among the first `p` bytes.
spec fn no_slash_before(b: Seq<u8>, p: int) -> bool {
    forall|j: int| 0 <= j < p ==> #[trigger] b[j] != b'/'
}

// A `.` or a `:` among the first `p` bytes.
spec fn mark_before(b: Seq<u8>, p: int) -> bool {
    exists|j: int| 0 <= j < p && (#[trigger] b[j] == b'.' || b[j] == b':')
}

spec fn localhost_bytes() -> Seq<u8> {
    seq![b'l', b'o', b'c', b'a', b'l', b'h', b'o', b's', b't']
}

// `p` is the position of the first `/`.
spec fn first_slash(b: Seq<u8>, p: int) -> bool {
    0 <= p < b.len() && b[p] == b'/' && no_slash_before(b, p)
}

// The first `p` bytes are those of `localhost`, every one.
spec fn is_localhost(b: Seq<u8>, p: int) -> bool {
    p == 9 && forall|j: int| 0 <= j < 9 ==> #[trigger] b[j] == localhost_bytes()[j]
}

// The text before the first `/` names a host: it holds `.` or `:`, or it is `localhost`.
spec fn host_first(b: Seq<u8>, p: int) -> bool {
    mark_before(b, p) || is_localhost(b, p)
}

fn on_registry(name: &str) -> (result: bool)
    ensures
        forall|p: int| first_slash(utf8(name), p) ==> (result == host_first(utf8(name), p)),
        no_slash_before(utf8(name), utf8(name).len() as int) ==> !result,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let ghcr = on_registry("ghcr.io/home-assistant/home-assistant");
    proof {
        reveal_strlit("ghcr.io/home-assistant/home-assistant");
        vstd::utf8::is_ascii_chars_encode_utf8("ghcr.io/home-assistant/home-assistant"@);
        assert(first_slash(utf8("ghcr.io/home-assistant/home-assistant"), 7));
        assert(utf8("ghcr.io/home-assistant/home-assistant")[4] == b'.');
    }
    assert(ghcr);
    let local = on_registry("localhost/app");
    proof {
        reveal_strlit("localhost/app");
        vstd::utf8::is_ascii_chars_encode_utf8("localhost/app"@);
        assert(first_slash(utf8("localhost/app"), 9));
        assert(is_localhost(utf8("localhost/app"), 9));
    }
    assert(local);
    let port = on_registry("localhost:5000/app");
    proof {
        reveal_strlit("localhost:5000/app");
        vstd::utf8::is_ascii_chars_encode_utf8("localhost:5000/app"@);
        assert(first_slash(utf8("localhost:5000/app"), 14));
        assert(utf8("localhost:5000/app")[9] == b':');
    }
    assert(port);
    let hub = on_registry("bitnami/nginx");
    proof {
        reveal_strlit("bitnami/nginx");
        vstd::utf8::is_ascii_chars_encode_utf8("bitnami/nginx"@);
        assert(first_slash(utf8("bitnami/nginx"), 7));
    }
    assert(!hub);
    let plain = on_registry("nginx");
    proof {
        reveal_strlit("nginx");
        vstd::utf8::is_ascii_chars_encode_utf8("nginx"@);
    }
    assert(!plain);
    // A dot after the first `/` is not a host.
    let later = on_registry("org/repo.x");
    proof {
        reveal_strlit("org/repo.x");
        vstd::utf8::is_ascii_chars_encode_utf8("org/repo.x"@);
        assert(first_slash(utf8("org/repo.x"), 3));
    }
    assert(!later);
    // Almost `localhost`, one letter short.
    let short = on_registry("localhos/app");
    proof {
        reveal_strlit("localhos/app");
        vstd::utf8::is_ascii_chars_encode_utf8("localhos/app"@);
        assert(first_slash(utf8("localhos/app"), 8));
    }
    assert(!short);
    let host_only = on_registry("ghcr.io");
    proof {
        reveal_strlit("ghcr.io");
        vstd::utf8::is_ascii_chars_encode_utf8("ghcr.io"@);
    }
    assert(!host_only);
    let empty = on_registry("");
    proof {
        reveal_strlit("");
        vstd::utf8::is_ascii_chars_encode_utf8(""@);
    }
    assert(!empty);
}

}
