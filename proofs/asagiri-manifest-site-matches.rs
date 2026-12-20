use vstd::prelude::*;
use vstd::utf8::*;

verus! {

/* EXECUTABLE_ITEMS */

// The UTF-8 bytes of `s` (what `str::as_bytes` returns).
spec fn utf8(s: &str) -> Seq<u8> {
    encode_utf8(s@)
}

// A wildcard entry: it starts with the two bytes `*.`.
spec fn wildcard(p: Seq<u8>) -> bool {
    p.len() >= 2 && p[0] == b'*' && p[1] == b'.'
}

// The `domain.tld` of a wildcard entry `*.domain.tld`.
spec fn suffix(p: Seq<u8>) -> Seq<u8> {
    p.subrange(2, p.len() as int)
}

// `h` is some nonempty name, a dot, then `s`.
spec fn below(s: Seq<u8>, h: Seq<u8>) -> bool {
    h.len() > s.len() + 1
        && h[h.len() - s.len() - 1] == b'.'
        && h.subrange(h.len() - s.len(), h.len() as int) == s
}

// What an entry allows: below its suffix for a wildcard, the same string otherwise.
spec fn allows(pattern: &str, host: &str) -> bool {
    if wildcard(utf8(pattern)) { below(suffix(utf8(pattern)), utf8(host)) } else { pattern@ == host@ }
}

// `below` is exactly "h = a nonempty label prefix, then `.`, then the suffix",
// so for a wildcard entry the first ensures clause of `site_matches` says that:
// a host below the suffix is its own front, a dot and the suffix ...
proof fn below_splits(s: Seq<u8>, h: Seq<u8>)
    requires
        below(s, h),
    ensures
        h.len() - s.len() - 1 >= 1,
        h =~= h.subrange(0, h.len() - s.len() - 1) + seq![b'.'] + s,
{
    assert(h =~= h.subrange(0, h.len() - s.len() - 1) + seq![b'.'] + s);
}

// ... and every nonempty front, a dot and the suffix is below the suffix.
proof fn front_dot_suffix_is_below(front: Seq<u8>, s: Seq<u8>)
    requires
        front.len() >= 1,
    ensures
        below(s, front + seq![b'.'] + s),
{
    let h = front + seq![b'.'] + s;
    assert(h[h.len() - s.len() - 1] == b'.');
    assert(h.subrange(h.len() - s.len(), h.len() as int) =~= s);
}

fn site_matches(pattern: &str, host: &str) -> (result: bool)
    ensures
        result == allows(pattern, host),
        !wildcard(utf8(pattern)) ==> (result <==> pattern@ == host@),
        wildcard(utf8(pattern)) && utf8(host) == suffix(utf8(pattern)) ==> !result,
{
/* EXECUTABLE_BODY */
}

// Wildcard entries.
fn wildcard_witnesses() {
    proof {
        reveal_strlit("*.example.com");
        is_ascii_chars_encode_utf8("*.example.com"@);
        reveal_strlit("api.example.com");
        is_ascii_chars_encode_utf8("api.example.com"@);
        reveal_strlit("a.b.example.com");
        is_ascii_chars_encode_utf8("a.b.example.com"@);
    }
    // A sub-domain at any depth matches the wildcard.
    let one = site_matches("*.example.com", "api.example.com");
    assert(one) by {
        assert(utf8("api.example.com").subrange(4, 15) =~= suffix(utf8("*.example.com")));
    }
    let two = site_matches("*.example.com", "a.b.example.com");
    assert(two) by {
        assert(utf8("a.b.example.com").subrange(4, 15) =~= suffix(utf8("*.example.com")));
    }
}

// The bare suffix, an empty label, a name glued to the suffix and another domain do not match.
fn refused_witnesses() {
    proof {
        reveal_strlit("*.example.com");
        is_ascii_chars_encode_utf8("*.example.com"@);
        reveal_strlit("example.com");
        is_ascii_chars_encode_utf8("example.com"@);
        reveal_strlit(".example.com");
        is_ascii_chars_encode_utf8(".example.com"@);
        reveal_strlit("apiexample.com");
        is_ascii_chars_encode_utf8("apiexample.com"@);
        reveal_strlit("api.example.org");
        is_ascii_chars_encode_utf8("api.example.org"@);
    }
    let bare = site_matches("*.example.com", "example.com");
    assert(!bare);
    let empty_label = site_matches("*.example.com", ".example.com");
    assert(!empty_label);
    let glued = site_matches("*.example.com", "apiexample.com");
    assert(utf8("apiexample.com")[3] != b'.');
    assert(!glued);
    let other = site_matches("*.example.com", "api.example.org");
    assert(utf8("api.example.org").subrange(4, 15)[10] != suffix(utf8("*.example.com"))[10]);
    assert(!other);
}

// `*.` alone matches any name of two or more bytes ending in a dot.
fn star_dot_witnesses() {
    proof {
        reveal_strlit("*.");
        is_ascii_chars_encode_utf8("*."@);
        reveal_strlit("x.");
        is_ascii_chars_encode_utf8("x."@);
        reveal_strlit(".");
        is_ascii_chars_encode_utf8("."@);
    }
    let dot = site_matches("*.", "x.");
    assert(dot) by {
        assert(utf8("x.").subrange(2, 2) =~= suffix(utf8("*.")));
    }
    let lone = site_matches("*.", ".");
    assert(!lone);
}

// Exact entries: the same string only; `*x` and `*` are not wildcards.
fn exact_witnesses() {
    proof {
        reveal_strlit("api.example.com");
        is_ascii_chars_encode_utf8("api.example.com"@);
        reveal_strlit("*x");
        is_ascii_chars_encode_utf8("*x"@);
        reveal_strlit("*");
        is_ascii_chars_encode_utf8("*"@);
        reveal_strlit("a");
        reveal_strlit("");
        is_ascii_chars_encode_utf8(""@);
    }
    let exact = site_matches("api.example.com", "api.example.com");
    assert(exact);
    let not_exact = site_matches("api.example.com", "api.example.co");
    assert(!not_exact) by {
        reveal_strlit("api.example.co");
        assert("api.example.com"@.len() != "api.example.co"@.len());
    }
    let star_x = site_matches("*x", "*x");
    assert(star_x);
    let star = site_matches("*", "a");
    assert(!star) by {
        assert("*"@[0] != "a"@[0]);
    }
    let empty = site_matches("", "");
    assert(empty);
}

fn main() {
    wildcard_witnesses();
    refused_witnesses();
    star_dot_witnesses();
    exact_witnesses();
    let bare = site_matches("*.example.com", "example.com");
    proof {
        reveal_strlit("*.example.com");
        is_ascii_chars_encode_utf8("*.example.com"@);
        reveal_strlit("example.com");
        is_ascii_chars_encode_utf8("example.com"@);
    }
    assert(!bare);
}

}
