use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// An ASCII hex digit, either letter case.
spec fn hex_digit(c: u8) -> bool {
    (b'0' <= c <= b'9') || (b'a' <= c <= b'f') || (b'A' <= c <= b'F')
}

// The UTF-8 bytes of `s` (what `str::as_bytes` returns).
spec fn utf8(s: &str) -> Seq<u8> {
    vstd::utf8::encode_utf8(s@)
}

// The `%` at index `k` of `b` is followed by two hex digits inside `b`.
spec fn escape_at(b: Seq<u8>, k: int) -> bool {
    k + 2 < b.len() && hex_digit(b[k + 1]) && hex_digit(b[k + 2])
}

fn escapes_are_valid(path: &str) -> (result: bool)
    ensures
        result == forall|k: int| 0 <= k < utf8(path).len() && #[trigger] utf8(path)[k] == b'%' ==> escape_at(utf8(path), k),
        result ==> forall|k: int| 0 <= k < utf8(path).len() && #[trigger] utf8(path)[k] == b'%' ==> k + 2 < utf8(path).len(),
        utf8(path).len() > 0 && utf8(path)[utf8(path).len() - 1] == b'%' ==> !result,
        (forall|k: int| 0 <= k < utf8(path).len() ==> #[trigger] utf8(path)[k] != b'%') ==> result,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let empty = escapes_are_valid("");
    proof {
        reveal_strlit("");
        vstd::utf8::is_ascii_chars_encode_utf8(""@);
    }
    assert(empty);
    let plain = escapes_are_valid("/info");
    proof {
        reveal_strlit("/info");
        vstd::utf8::is_ascii_chars_encode_utf8("/info"@);
    }
    assert(plain);
    let last = escapes_are_valid("%2f");
    proof {
        reveal_strlit("%2f");
        vstd::utf8::is_ascii_chars_encode_utf8("%2f"@);
    }
    assert(last);
    let upper = escapes_are_valid("a%2F%aA");
    proof {
        reveal_strlit("a%2F%aA");
        vstd::utf8::is_ascii_chars_encode_utf8("a%2F%aA"@);
    }
    assert(upper);
    let alone = escapes_are_valid("%");
    proof {
        reveal_strlit("%");
        vstd::utf8::is_ascii_chars_encode_utf8("%"@);
        assert(utf8("%")[0] == b'%');
    }
    assert(!alone);
    let short = escapes_are_valid("/%4");
    proof {
        reveal_strlit("/%4");
        vstd::utf8::is_ascii_chars_encode_utf8("/%4"@);
        assert(utf8("/%4")[1] == b'%');
    }
    assert(!short);
    let not_hex = escapes_are_valid("%4g");
    proof {
        reveal_strlit("%4g");
        vstd::utf8::is_ascii_chars_encode_utf8("%4g"@);
        assert(utf8("%4g")[0] == b'%');
    }
    assert(!not_hex);
    let first_not_hex = escapes_are_valid("%G4");
    proof {
        reveal_strlit("%G4");
        vstd::utf8::is_ascii_chars_encode_utf8("%G4"@);
        assert(utf8("%G4")[0] == b'%');
    }
    assert(!first_not_hex);
}

}
