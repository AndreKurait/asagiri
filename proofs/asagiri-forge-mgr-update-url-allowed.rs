use vstd::prelude::*;
use vstd::utf8::*;

verus! {

/* EXECUTABLE_ITEMS:loopback */

/* EXECUTABLE_ITEMS:allowed */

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
/* EXECUTABLE_BODY:loopback */
}

/// `b` begins with `https://`.
spec fn https_scheme(b: Seq<u8>) -> bool {
    b.len() >= 8 && b[0] == 0x68u8 && b[1] == 0x74u8 && b[2] == 0x74u8 && b[3] == 0x70u8 && b[4] == 0x73u8
        && b[5] == 0x3au8 && b[6] == 0x2fu8 && b[7] == 0x2fu8
}

/// What an update URL may be: HTTPS, or loopback HTTP behind a loopback
/// feed override and a public key or the explicit opt-in.
spec fn allowed(url: Seq<u8>, feed_override: Option<Seq<u8>>, key_or_opt_in: bool) -> bool {
    https_scheme(url) || (match feed_override {
        Some(feed) => key_or_opt_in && loopback_http(feed) && loopback_http(url),
        None => false,
    })
}

fn update_url_allowed(url: &str, feed_override: Option<&str>, key_or_opt_in: bool, is_loopback_http: impl Fn(&str) -> bool) -> (result: bool)
    requires
        forall|x: &str| is_loopback_http.requires((x,)),
        forall|x: &str, r: bool| is_loopback_http.ensures((x,), r) ==> r == loopback_http(encode_utf8(x@)),
    ensures
        result == allowed(encode_utf8(url@), match feed_override { Some(f) => Some(encode_utf8(f@)), None => None }, key_or_opt_in),
        result && !https_scheme(encode_utf8(url@)) ==> feed_override is Some && key_or_opt_in,
        result && !https_scheme(encode_utf8(url@)) ==> http_scheme(encode_utf8(url@)) && no_user_info(encode_utf8(url@)),
        result && !https_scheme(encode_utf8(url@)) ==> loopback_http(encode_utf8(feed_override->0@)),
{
/* EXECUTABLE_BODY:allowed */
}

fn main() {
    proof {
        reveal_strlit("https://example.com/forge.json");
        is_ascii_chars_encode_utf8("https://example.com/forge.json"@);
        reveal_strlit("http://127.0.0.1:8080/feed.json");
        is_ascii_chars_encode_utf8("http://127.0.0.1:8080/feed.json"@);
        reveal_strlit("http://[::1]/forge.tgz");
        is_ascii_chars_encode_utf8("http://[::1]/forge.tgz"@);
        reveal_strlit("http://example.com/forge.tgz");
        is_ascii_chars_encode_utf8("http://example.com/forge.tgz"@);
        reveal_strlit("http://127.0.0.1:1@evil.example/forge.tgz");
        is_ascii_chars_encode_utf8("http://127.0.0.1:1@evil.example/forge.tgz"@);
        reveal_strlit("httpx://127.0.0.1/");
        is_ascii_chars_encode_utf8("httpx://127.0.0.1/"@);
    }
    let feed = "http://127.0.0.1:8080/feed.json";
    let tgz = "http://[::1]/forge.tgz";
    let ok = is_loopback_http(feed);
    assert(authority_end(encode_utf8(feed@), 21));
    assert(ok);
    proof {
        assert(authority_end(encode_utf8(tgz@), 12));
        assert(loopback_http(encode_utf8(tgz@)));
    }
    // HTTPS: always, with or without an override.
    let r = update_url_allowed("https://example.com/forge.json", None, false, is_loopback_http);
    assert(r);
    // Loopback HTTP behind a loopback override with a key or the opt-in.
    let r = update_url_allowed(tgz, Some(feed), true, is_loopback_http);
    assert(r);
    let r = update_url_allowed(feed, Some(feed), true, is_loopback_http);
    assert(r);
    // Without the key or opt-in, or without an override: refused.
    let r = update_url_allowed(tgz, Some(feed), false, is_loopback_http);
    assert(!r);
    let r = update_url_allowed(tgz, None, true, is_loopback_http);
    assert(!r);
    // A remote plain-HTTP URL, even behind a loopback override: refused.
    let remote = "http://example.com/forge.tgz";
    proof {
        assert(!loopback_http(encode_utf8(remote@))) by {
            assert(encode_utf8(remote@)[7] == 0x65u8);
        }
    }
    let r = update_url_allowed(remote, Some(feed), true, is_loopback_http);
    assert(!r);
    // A remote override does not make a loopback URL acceptable.
    let r = update_url_allowed(tgz, Some(remote), true, is_loopback_http);
    assert(!r);
    // User info before the host: the host is evil.example.
    let userinfo = "http://127.0.0.1:1@evil.example/forge.tgz";
    proof {
        let b = encode_utf8(userinfo@);
        assert(authority_end(b, 31));
        assert(b[18] == 0x40u8);
        assert forall|f: int| authority_end(b, f) implies !loopback_authority(b, 7, f) by {
            authority_end_unique(b, 31, f);
        }
    }
    let r = update_url_allowed(userinfo, Some(feed), true, is_loopback_http);
    assert(!r);
    // Not the https scheme, and not http either.
    let other = "httpx://127.0.0.1/";
    proof {
        assert(!https_scheme(encode_utf8(other@)));
        assert(!http_scheme(encode_utf8(other@)));
    }
    let r = update_url_allowed(other, Some(feed), true, is_loopback_http);
    assert(!r);
}

}
