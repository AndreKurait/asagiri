use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// An ASCII hexadecimal digit of either case.
spec fn hex_digit(b: u8) -> bool {
    (b'0' <= b <= b'9') || (b'a' <= b <= b'f') || (b'A' <= b <= b'F')
}

// The UTF-8 bytes of `s` (what `str::as_bytes` returns).
spec fn utf8(s: &str) -> Seq<u8> {
    vstd::utf8::encode_utf8(s@)
}

// Whether `s` begins with "sha256:".
spec fn prefixed(s: Seq<u8>) -> bool {
    s.len() >= 7 && s[0] == b's' && s[1] == b'h' && s[2] == b'a' && s[3] == b'2'
        && s[4] == b'5' && s[5] == b'6' && s[6] == b':'
}

// `asked` without one leading "sha256:" (what `strip_prefix(..).unwrap_or(asked)` keeps).
spec fn hex_of(a: Seq<u8>) -> Seq<u8> {
    if prefixed(a) { a.subrange(7, a.len() as int) } else { a }
}

// A short or full id: 1 to 64 hex digits.
spec fn short_id(h: Seq<u8>) -> bool {
    1 <= h.len() <= 64 && forall|i: int| 0 <= i < h.len() ==> hex_digit(#[trigger] h[i])
}

// `id` is "sha256:" followed by something that starts with `h`.
spec fn id_matches(id: Seq<u8>, h: Seq<u8>) -> bool {
    prefixed(id) && id.len() >= 7 + h.len() && id.subrange(7, 7 + h.len() as int) == h
}

// `ids[i]` is the only id that the short id `h` matches.
spec fn only_match(ids: Seq<&str>, h: Seq<u8>, i: int) -> bool {
    0 <= i < ids.len() && id_matches(utf8(ids[i]), h)
        && forall|j: int| 0 <= j < ids.len() && j != i ==> !id_matches(#[trigger] utf8(ids[j]), h)
}

// The short id of `a` names exactly one of `ids`.
spec fn unique(ids: Seq<&str>, a: Seq<u8>) -> bool {
    short_id(hex_of(a)) && exists|i: int| only_match(ids, hex_of(a), i)
}

fn resolve_index(asked: &str, ids: &[&str], by_name: Option<&str>) -> (result: Option<usize>)
    ensures
        // Never an index outside `ids`.
        result matches Some(i) ==> i < ids@.len(),
        // A short id of exactly one image names it.
        forall|i: int| short_id(hex_of(utf8(asked))) && only_match(ids@, hex_of(utf8(asked)), i) ==> result == Some(i as usize),
        // Otherwise the name: the first id equal to it.
        !unique(ids@, utf8(asked)) ==> (result matches Some(i) ==> by_name matches Some(n) && ids@[i as int]@ == n@
            && forall|j: int| 0 <= j < i ==> (#[trigger] ids@[j])@ != n@),
        // And nothing when the name is not one of `ids`.
        !unique(ids@, utf8(asked)) ==> (result is None ==> by_name is None
            || forall|j: int| 0 <= j < ids@.len() ==> (#[trigger] ids@[j])@ != by_name->0@),
{
/* EXECUTABLE_BODY */
}

fn main() {
    let ids: [&str; 2] = ["sha256:5ecd", "sha256:aaaa"];
    proof {
        reveal_strlit("sha256:5ecd");
        reveal_strlit("sha256:aaaa");
        vstd::utf8::is_ascii_chars_encode_utf8("sha256:5ecd"@);
        vstd::utf8::is_ascii_chars_encode_utf8("sha256:aaaa"@);
    }
    // A short id of one image.
    let short = resolve_index("5e", &ids, None);
    proof {
        reveal_strlit("5e");
        vstd::utf8::is_ascii_chars_encode_utf8("5e"@);
        assert(utf8("5e")[0] != b's');
        assert(hex_of(utf8("5e")) == utf8("5e"));
        assert(short_id(utf8("5e")));
        assert(utf8(ids@[0]).subrange(7, 9) =~= utf8("5e"));
        assert(utf8(ids@[1])[7] != utf8("5e")[0]);
        assert(only_match(ids@, utf8("5e"), 0));
    }
    assert(short == Some(0usize));
    // The same with its "sha256:".
    let full = resolve_index("sha256:aa", &ids, None);
    proof {
        reveal_strlit("sha256:aa");
        vstd::utf8::is_ascii_chars_encode_utf8("sha256:aa"@);
        let h = hex_of(utf8("sha256:aa"));
        assert(h =~= seq![b'a', b'a']);
        assert(short_id(h));
        assert(utf8(ids@[1]).subrange(7, 9) =~= h);
        assert(utf8(ids@[0])[7] != h[0]);
        assert(only_match(ids@, h, 1));
    }
    assert(full == Some(1usize));
    // Not hex: the name decides, and a name that is not an id gives nothing.
    let gone = resolve_index("gone:1", &ids, None);
    proof {
        reveal_strlit("gone:1");
        vstd::utf8::is_ascii_chars_encode_utf8("gone:1"@);
        assert(utf8("gone:1")[0] != b's');
        assert(!hex_digit(utf8("gone:1")[0]));
    }
    assert(gone is None);
    let named = resolve_index("gone:1", &ids, Some("sha256:aaaa"));
    assert(named == Some(1usize));
    let other = resolve_index("gone:1", &ids, Some("sha256:other"));
    proof {
        reveal_strlit("sha256:other");
        assert("sha256:other"@.len() != "sha256:aaaa"@.len());
        assert("sha256:other"@.len() != "sha256:5ecd"@.len());
    }
    assert(other is None);
    // A short id two images share names neither; the name does.
    let twins: [&str; 2] = ["sha256:ab", "sha256:ac"];
    proof {
        reveal_strlit("sha256:ab");
        reveal_strlit("sha256:ac");
        vstd::utf8::is_ascii_chars_encode_utf8("sha256:ab"@);
        vstd::utf8::is_ascii_chars_encode_utf8("sha256:ac"@);
    }
    let shared = resolve_index("a", &twins, Some("sha256:ac"));
    proof {
        reveal_strlit("a");
        vstd::utf8::is_ascii_chars_encode_utf8("a"@);
        assert(hex_of(utf8("a")) == utf8("a"));
        assert(utf8(twins@[0]).subrange(7, 8) =~= utf8("a"));
        assert(utf8(twins@[1]).subrange(7, 8) =~= utf8("a"));
        assert(!unique(twins@, utf8("a")));
        assert(twins@[0]@ != "sha256:ac"@);
    }
    assert(shared == Some(1usize));
    // 65 hex digits are not a short id.
    let long = resolve_index("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa", &ids, None);
    proof {
        reveal_strlit("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa");
        vstd::utf8::is_ascii_chars_encode_utf8("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"@);
        assert(utf8("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa")[0] != b's');
    }
    assert(long is None);
    let empty = resolve_index("", &ids, None);
    proof {
        reveal_strlit("");
        vstd::utf8::is_ascii_chars_encode_utf8(""@);
    }
    assert(empty is None);
}

}
