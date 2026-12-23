use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// The UTF-8 bytes of `text` (what `str::as_bytes` returns).
spec fn utf8(text: &str) -> Seq<u8> {
    vstd::utf8::encode_utf8(text@)
}

// ASCII lowercase of one byte; every other byte is unchanged.
spec fn lower_ascii(b: u8) -> u8 {
    if 65 <= b && b <= 90 { (b + 32) as u8 } else { b }
}

// What may follow a tag name: ASCII white space (u8::is_ascii_whitespace), / or >.
spec fn delimiter(b: u8) -> bool {
    b == 9 || b == 10 || b == 12 || b == 13 || b == 32 || b == 47 || b == 62
}

// The text holds the name at `i`, in any ASCII case, and a delimiter after it.
spec fn tag_at(t: Seq<u8>, w: Seq<u8>, i: int) -> bool {
    0 <= i && i + w.len() < t.len()
        && (forall|j: int| 0 <= j < w.len() ==> lower_ascii(#[trigger] t[i + j]) == lower_ascii(w[j]))
        && delimiter(t[i + w.len()])
}

fn find_tag(text: &str, name: &str, from: usize) -> (result: Option<usize>)
    requires
        name@.len() >= 1,
    ensures
        match result {
            Some(i) => from <= i && tag_at(utf8(text), utf8(name), i as int),
            None => true,
        },
        match result {
            Some(i) => forall|k: int| from <= k < i ==> !tag_at(utf8(text), utf8(name), k),
            None => forall|k: int| from <= k ==> !tag_at(utf8(text), utf8(name), k),
        },
{
/* EXECUTABLE_BODY */
}

fn main() {
    proof {
        reveal_strlit("<script");
        reveal_strlit("x<SCRIPT src=a>");
        reveal_strlit("<scripts>");
        reveal_strlit("<script");
        vstd::utf8::is_ascii_chars_encode_utf8("<script"@);
        vstd::utf8::is_ascii_chars_encode_utf8("x<SCRIPT src=a>"@);
        vstd::utf8::is_ascii_chars_encode_utf8("<scripts>"@);
    }
    let found = find_tag("x<SCRIPT src=a>", "<script", 0);
    proof {
        let t = utf8("x<SCRIPT src=a>");
        let w = utf8("<script");
        assert(tag_at(t, w, 1));
        assert(!tag_at(t, w, 0));
    }
    assert(found == Some(1usize));
    let none = find_tag("<scripts>", "<script", 0);
    proof {
        let t = utf8("<scripts>");
        let w = utf8("<script");
        // Only position 0 starts with `<`, and an `s` follows the name there.
        assert(forall|k: int| 1 <= k < t.len() ==> t[k] != 60u8);
        assert(forall|k: int| 1 <= k < t.len() ==> !tag_at(t, w, k)) by {
            assert forall|k: int| 1 <= k < t.len() implies !tag_at(t, w, k) by {
                assert(lower_ascii(t[k + 0]) != lower_ascii(w[0]));
            }
        }
        assert(!tag_at(t, w, 0));
    }
    assert(none.is_none());
    let end = find_tag("<script", "<script", 0);
    assert(end.is_none());
    let past = find_tag("x<SCRIPT src=a>", "<script", usize::MAX);
    assert(past.is_none());
    let later = find_tag("x<SCRIPT src=a>", "<script", 2);
    proof {
        let t = utf8("x<SCRIPT src=a>");
        let w = utf8("<script");
        assert(forall|k: int| 2 <= k < t.len() ==> t[k] != 60u8);
        assert forall|k: int| 2 <= k < t.len() implies !tag_at(t, w, k) by {
            assert(lower_ascii(t[k + 0]) != lower_ascii(w[0]));
        }
    }
    assert(later.is_none());
}

}
