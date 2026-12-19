use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// The UTF-8 bytes of a string (what `str::as_bytes` returns).
spec fn utf8(s: &str) -> Seq<u8> {
    vstd::utf8::encode_utf8(s@)
}

spec fn digit(b: u8) -> bool {
    b'0' <= b <= b'9'
}

spec fn starts_with(s: Seq<u8>, p: Seq<u8>) -> bool {
    s.len() >= p.len() && s.subrange(0, p.len() as int) == p
}

// Bytes `from..to` of `s` are ASCII digits.
spec fn digits(s: Seq<u8>, from: int, to: int) -> bool {
    forall|k: int| from <= k < to ==> digit(#[trigger] s[k])
}

// After the prefix `p`: digits, a `-` at byte `d`, digits to the end, both runs non-empty.
spec fn split_at(s: Seq<u8>, p: Seq<u8>, d: int) -> bool {
    p.len() < d && d + 1 < s.len() && s[d] == b'-' && digits(s, p.len() as int, d) && digits(s, d + 1, s.len() as int)
}

spec fn garbage(s: Seq<u8>, p: Seq<u8>) -> bool {
    starts_with(s, p) && exists|d: int| split_at(s, p, d)
}

fn garbage_name_with_prefix(name: &str, prefix: &str) -> (result: bool)
    ensures
        result == garbage(utf8(name), utf8(prefix)),
        result ==> utf8(name).len() >= utf8(prefix).len() + 3,
        result ==> forall|k: int| 0 <= k < utf8(prefix).len() ==> #[trigger] utf8(name)[k] == utf8(prefix)[k],
        result ==> forall|k: int| utf8(prefix).len() <= k < utf8(name).len() ==>
            digit(#[trigger] utf8(name)[k]) || utf8(name)[k] == b'-',
{
/* EXECUTABLE_BODY */
}

fn main() {
    let made = garbage_name_with_prefix(".removing-1-0", ".removing-");
    proof {
        reveal_strlit(".removing-1-0");
        reveal_strlit(".removing-");
        vstd::utf8::is_ascii_chars_encode_utf8(".removing-1-0"@);
        vstd::utf8::is_ascii_chars_encode_utf8(".removing-"@);
        assert(utf8(".removing-1-0").subrange(0, 10) =~= utf8(".removing-"));
        assert(split_at(utf8(".removing-1-0"), utf8(".removing-"), 11));
    }
    assert(made);
    let long = garbage_name_with_prefix(".removing-4321-98", ".removing-");
    proof {
        reveal_strlit(".removing-4321-98");
        reveal_strlit(".removing-");
        vstd::utf8::is_ascii_chars_encode_utf8(".removing-4321-98"@);
        vstd::utf8::is_ascii_chars_encode_utf8(".removing-"@);
        assert(utf8(".removing-4321-98").subrange(0, 10) =~= utf8(".removing-"));
        assert(split_at(utf8(".removing-4321-98"), utf8(".removing-"), 14));
    }
    assert(long);
    // Only the first `-` splits: a third run is not a counter.
    let three = garbage_name_with_prefix(".removing-1-2-3", ".removing-");
    proof {
        reveal_strlit(".removing-1-2-3");
        reveal_strlit(".removing-");
        vstd::utf8::is_ascii_chars_encode_utf8(".removing-1-2-3"@);
        vstd::utf8::is_ascii_chars_encode_utf8(".removing-"@);
        assert(!digit(utf8(".removing-1-2-3")[11]));
        assert(!digit(utf8(".removing-1-2-3")[13]));
    }
    assert(!three);
    let no_pid = garbage_name_with_prefix(".removing--0", ".removing-");
    proof {
        reveal_strlit(".removing--0");
        reveal_strlit(".removing-");
        vstd::utf8::is_ascii_chars_encode_utf8(".removing--0"@);
        vstd::utf8::is_ascii_chars_encode_utf8(".removing-"@);
        assert(!digit(utf8(".removing--0")[10]));
    }
    assert(!no_pid);
    let no_count = garbage_name_with_prefix(".removing-1-", ".removing-");
    proof {
        reveal_strlit(".removing-1-");
        reveal_strlit(".removing-");
        vstd::utf8::is_ascii_chars_encode_utf8(".removing-1-"@);
        vstd::utf8::is_ascii_chars_encode_utf8(".removing-"@);
        assert(!digit(utf8(".removing-1-")[11]));
    }
    assert(!no_count);
    let no_dash = garbage_name_with_prefix(".removing-12", ".removing-");
    proof {
        reveal_strlit(".removing-12");
        reveal_strlit(".removing-");
        vstd::utf8::is_ascii_chars_encode_utf8(".removing-12"@);
        vstd::utf8::is_ascii_chars_encode_utf8(".removing-"@);
    }
    assert(!no_dash);
    let letter = garbage_name_with_prefix(".removing-1-x", ".removing-");
    proof {
        reveal_strlit(".removing-1-x");
        reveal_strlit(".removing-");
        vstd::utf8::is_ascii_chars_encode_utf8(".removing-1-x"@);
        vstd::utf8::is_ascii_chars_encode_utf8(".removing-"@);
        assert(!digit(utf8(".removing-1-x")[11]));
        assert(!digit(utf8(".removing-1-x")[12]));
    }
    assert(!letter);
    let volume = garbage_name_with_prefix("reuse", ".removing-");
    proof {
        reveal_strlit("reuse");
        reveal_strlit(".removing-");
        vstd::utf8::is_ascii_chars_encode_utf8("reuse"@);
        vstd::utf8::is_ascii_chars_encode_utf8(".removing-"@);
    }
    assert(!volume);
    let other_prefix = garbage_name_with_prefix(".removinG-1-0", ".removing-");
    proof {
        reveal_strlit(".removinG-1-0");
        reveal_strlit(".removing-");
        vstd::utf8::is_ascii_chars_encode_utf8(".removinG-1-0"@);
        vstd::utf8::is_ascii_chars_encode_utf8(".removing-"@);
        assert(utf8(".removinG-1-0").subrange(0, 10)[8] != utf8(".removing-")[8]);
    }
    assert(!other_prefix);
}

}
