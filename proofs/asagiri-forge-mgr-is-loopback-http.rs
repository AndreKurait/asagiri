use vstd::prelude::*;
use vstd::utf8::*;

verus! {

/* EXECUTABLE_ITEMS */

/// `b` begins with `http://`.
spec fn http_scheme(b: Seq<u8>) -> bool {
    b.len() >= 7 && b[0] == 0x68u8 && b[1] == 0x74u8 && b[2] == 0x74u8 && b[3] == 0x70u8 && b[4] == 0x3au8
        && b[5] == 0x2fu8 && b[6] == 0x2fu8
}

/// `/` ends the authority.
spec fn ends_authority(c: u8) -> bool {
    c == 0x2fu8
}

/// The authority after `http://` is `b[7..e]`: no ending byte inside, and an
/// ending byte (or the end of the URL) at `e`.
spec fn authority_end(b: Seq<u8>, e: int) -> bool {
    7 <= e <= b.len() && (forall|k: int| 7 <= k < e ==> !ends_authority(#[trigger] b[k]))
        && (e == b.len() || ends_authority(b[e]))
}

/// `127.0.0.1` at `s`.
spec fn v4_at(b: Seq<u8>, s: int) -> bool {
    b[s] == 0x31u8 && b[s + 1] == 0x32u8 && b[s + 2] == 0x37u8 && b[s + 3] == 0x2eu8 && b[s + 4] == 0x30u8
        && b[s + 5] == 0x2eu8 && b[s + 6] == 0x30u8 && b[s + 7] == 0x2eu8 && b[s + 8] == 0x31u8
}

/// `[::1]` at `s`.
spec fn v6_at(b: Seq<u8>, s: int) -> bool {
    b[s] == 0x5bu8 && b[s + 1] == 0x3au8 && b[s + 2] == 0x3au8 && b[s + 3] == 0x31u8 && b[s + 4] == 0x5du8
}

/// `b[from..to]` is a nonempty run of decimal digits.
spec fn port(b: Seq<u8>, from: int, to: int) -> bool {
    from < to && forall|k: int| from <= k < to ==> 0x30u8 <= #[trigger] b[k] <= 0x39u8
}

/// The authority `b[s..e]` is a loopback host, alone or with `:port`.
spec fn loopback_authority(b: Seq<u8>, s: int, e: int) -> bool {
    (e - s == 9 && v4_at(b, s))
        || (e - s == 5 && v6_at(b, s))
        || (e - s > 9 && v4_at(b, s) && b[s + 9] == 0x3au8 && port(b, s + 10, e))
        || (e - s > 5 && v6_at(b, s) && b[s + 5] == 0x3au8 && port(b, s + 6, e))
}

spec fn loopback_http(b: Seq<u8>) -> bool {
    http_scheme(b) && exists|e: int| authority_end(b, e) && loopback_authority(b, 7, e)
}

/// The authority holds no `@`, so it has no user info before the host.
spec fn no_user_info(b: Seq<u8>) -> bool {
    forall|e: int, k: int| #![trigger authority_end(b, e), b[k]] authority_end(b, e) && 7 <= k < e ==> b[k] != 0x40u8
}

proof fn authority_end_unique(b: Seq<u8>, e: int, f: int)
    requires
        authority_end(b, e),
        authority_end(b, f),
    ensures
        e == f,
{
    if e < f {
        assert(!ends_authority(b[e]));
    } else if f < e {
        assert(!ends_authority(b[f]));
    }
}

fn is_loopback_http(url: &str) -> (result: bool)
    ensures
        result == loopback_http(encode_utf8(url@)),
        result ==> http_scheme(encode_utf8(url@)),
        result ==> no_user_info(encode_utf8(url@)),
{
/* EXECUTABLE_BODY */
}

fn main() {
    proof {
        reveal_strlit("http://127.0.0.1:8080/feed.json");
        is_ascii_chars_encode_utf8("http://127.0.0.1:8080/feed.json"@);
        reveal_strlit("http://[::1]/x");
        is_ascii_chars_encode_utf8("http://[::1]/x"@);
        reveal_strlit("http://127.0.0.1");
        is_ascii_chars_encode_utf8("http://127.0.0.1"@);
        reveal_strlit("http://127.0.0.1:1@evil.example/forge.tgz");
        is_ascii_chars_encode_utf8("http://127.0.0.1:1@evil.example/forge.tgz"@);
        reveal_strlit("http://[::1]:x@evil.example/");
        is_ascii_chars_encode_utf8("http://[::1]:x@evil.example/"@);
        reveal_strlit("http://127.0.0.1?@evil.example/");
        is_ascii_chars_encode_utf8("http://127.0.0.1?@evil.example/"@);
        reveal_strlit("http://127.0.0.1:/");
        is_ascii_chars_encode_utf8("http://127.0.0.1:/"@);
        reveal_strlit("http://127.0.0.10/");
        is_ascii_chars_encode_utf8("http://127.0.0.10/"@);
        reveal_strlit("https://127.0.0.1/");
        is_ascii_chars_encode_utf8("https://127.0.0.1/"@);
        reveal_strlit("http://example.com/");
        is_ascii_chars_encode_utf8("http://example.com/"@);
    }
    let ok = is_loopback_http("http://127.0.0.1:8080/feed.json");
    assert(authority_end(encode_utf8("http://127.0.0.1:8080/feed.json"@), 21));
    assert(ok);
    let ok6 = is_loopback_http("http://[::1]/x");
    assert(authority_end(encode_utf8("http://[::1]/x"@), 12));
    assert(ok6);
    let bare = is_loopback_http("http://127.0.0.1");
    assert(authority_end(encode_utf8("http://127.0.0.1"@), 16));
    assert(bare);
    // The host of these is evil.example: refused.
    let userinfo = is_loopback_http("http://127.0.0.1:1@evil.example/forge.tgz");
    proof {
        let b = encode_utf8("http://127.0.0.1:1@evil.example/forge.tgz"@);
        assert(authority_end(b, 31));
        assert(b[18] == 0x40u8);
        assert forall|f: int| authority_end(b, f) implies !loopback_authority(b, 7, f) by {
            authority_end_unique(b, 31, f);
        }
    }
    assert(!userinfo);
    let userinfo6 = is_loopback_http("http://[::1]:x@evil.example/");
    proof {
        let b = encode_utf8("http://[::1]:x@evil.example/"@);
        assert(authority_end(b, 27));
        assert(b[13] == 0x78u8);
        assert forall|f: int| authority_end(b, f) implies !loopback_authority(b, 7, f) by {
            authority_end_unique(b, 27, f);
        }
    }
    assert(!userinfo6);
    let query = is_loopback_http("http://127.0.0.1?@evil.example/");
    proof {
        let b = encode_utf8("http://127.0.0.1?@evil.example/"@);
        assert(authority_end(b, 30));
        assert(b[16] == 0x3fu8);
        assert forall|f: int| authority_end(b, f) implies !loopback_authority(b, 7, f) by {
            authority_end_unique(b, 30, f);
        }
    }
    assert(!query);
    let empty_port = is_loopback_http("http://127.0.0.1:/");
    proof {
        let b = encode_utf8("http://127.0.0.1:/"@);
        assert(authority_end(b, 17));
        assert forall|f: int| authority_end(b, f) implies !loopback_authority(b, 7, f) by {
            authority_end_unique(b, 17, f);
        }
    }
    assert(!empty_port);
    let longer = is_loopback_http("http://127.0.0.10/");
    proof {
        let b = encode_utf8("http://127.0.0.10/"@);
        assert(authority_end(b, 17));
        assert(b[16] == 0x30u8);
        assert forall|f: int| authority_end(b, f) implies !loopback_authority(b, 7, f) by {
            authority_end_unique(b, 17, f);
        }
    }
    assert(!longer);
    let tls = is_loopback_http("https://127.0.0.1/");
    assert(!tls);
    let remote = is_loopback_http("http://example.com/");
    assert(!remote);
}

}
