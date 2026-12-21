use vstd::prelude::*;
use vstd::utf8::*;

verus! {

/* EXECUTABLE_ITEMS */

// The UTF-8 bytes of `s` (what `str::as_bytes` returns).
spec fn utf8(s: &str) -> Seq<u8> {
    encode_utf8(s@)
}

// a-z, 0-9 or '-'.
spec fn id_byte(b: u8) -> bool {
    (b'a' <= b <= b'z') || (b'0' <= b <= b'9') || b == b'-'
}

// 2 to 32 id bytes, the first and the last not '-'.
spec fn plugin_id(s: Seq<u8>) -> bool {
    2 <= s.len() <= 32
        && (forall|i: int| 0 <= i < s.len() ==> id_byte(#[trigger] s[i]))
        && s[0] != b'-'
        && s[s.len() - 1] != b'-'
}

// The loops do not change the bytes `s` is read as, so what is known about
// them before the loop holds inside it.
#[verifier::loop_isolation(false)]
fn valid_id(s: &str) -> (result: bool)
    ensures
        result == plugin_id(utf8(s)),
        utf8(s).len() < 2 ==> !result,
        utf8(s).len() > 32 ==> !result,
        (exists|i: int| 0 <= i < utf8(s).len() && !id_byte(#[trigger] utf8(s)[i])) ==> !result,
        result ==> forall|i: int| 0 <= i < utf8(s).len() ==> #[trigger] utf8(s)[i] != b'/' && utf8(s)[i] != b'\\' && utf8(s)[i] != b'.' && utf8(s)[i] != b'_' && utf8(s)[i] != b' ',
        result ==> utf8(s)[0] != b'-' && utf8(s)[utf8(s).len() - 1] != b'-',
{
/* EXECUTABLE_BODY */
}

// The ids the manifest tests used to check one by one.
fn accepted_witnesses() {
    proof {
        reveal_strlit("ab");
        is_ascii_chars_encode_utf8("ab"@);
        reveal_strlit("kafka-ui");
        is_ascii_chars_encode_utf8("kafka-ui"@);
        reveal_strlit("coolify-deploy");
        is_ascii_chars_encode_utf8("coolify-deploy"@);
        reveal_strlit("p123");
        is_ascii_chars_encode_utf8("p123"@);
        reveal_strlit("zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzz");
        is_ascii_chars_encode_utf8("zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzz"@);
        reveal_strlit("09");
        is_ascii_chars_encode_utf8("09"@);
    }
    proof {
        assert forall|i: int| 0 <= i < 2 implies id_byte(#[trigger] utf8("ab")[i]) by {
            assert(0 <= i < 2);
        }
    }
    let ok0 = valid_id("ab");
    assert(ok0);
    proof {
        assert forall|i: int| 0 <= i < 8 implies id_byte(#[trigger] utf8("kafka-ui")[i]) by {
            assert(0 <= i < 8);
        }
    }
    let ok1 = valid_id("kafka-ui");
    assert(ok1);
    proof {
        assert forall|i: int| 0 <= i < 14 implies id_byte(#[trigger] utf8("coolify-deploy")[i]) by {
            assert(0 <= i < 14);
        }
    }
    let ok2 = valid_id("coolify-deploy");
    assert(ok2);
    proof {
        assert forall|i: int| 0 <= i < 4 implies id_byte(#[trigger] utf8("p123")[i]) by {
            assert(0 <= i < 4);
        }
    }
    let ok3 = valid_id("p123");
    assert(ok3);
    proof {
        assert forall|i: int| 0 <= i < 32 implies id_byte(#[trigger] utf8("zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzz")[i]) by {
            assert(0 <= i < 32);
        }
    }
    let ok4 = valid_id("zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzz");
    assert(ok4);
    proof {
        assert forall|i: int| 0 <= i < 2 implies id_byte(#[trigger] utf8("09")[i]) by {
            assert(0 <= i < 2);
        }
    }
    let ok5 = valid_id("09");
    assert(ok5);
}

fn refused_witnesses() {
    proof {
        reveal_strlit("");
        is_ascii_chars_encode_utf8(""@);
        reveal_strlit("a");
        is_ascii_chars_encode_utf8("a"@);
        reveal_strlit("../evil");
        is_ascii_chars_encode_utf8("../evil"@);
        reveal_strlit("a/b");
        is_ascii_chars_encode_utf8("a/b"@);
        reveal_strlit("a\\b");
        is_ascii_chars_encode_utf8("a\\b"@);
        reveal_strlit("Upper");
        is_ascii_chars_encode_utf8("Upper"@);
        reveal_strlit("-lead");
        is_ascii_chars_encode_utf8("-lead"@);
        reveal_strlit("trail-");
        is_ascii_chars_encode_utf8("trail-"@);
        reveal_strlit("has_under");
        is_ascii_chars_encode_utf8("has_under"@);
        reveal_strlit("has space");
        is_ascii_chars_encode_utf8("has space"@);
        reveal_strlit("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa");
        is_ascii_chars_encode_utf8("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"@);
        reveal_strlit("a{");
        is_ascii_chars_encode_utf8("a{"@);
    }
    let no0 = valid_id("");
    assert(!no0);
    let no1 = valid_id("a");
    assert(!no1);
    assert(!id_byte(utf8("../evil")[0]));
    let no2 = valid_id("../evil");
    assert(!no2);
    assert(!id_byte(utf8("a/b")[1]));
    let no3 = valid_id("a/b");
    assert(!no3);
    assert(!id_byte(utf8("a\\b")[1]));
    let no4 = valid_id("a\\b");
    assert(!no4);
    assert(!id_byte(utf8("Upper")[0]));
    let no5 = valid_id("Upper");
    assert(!no5);
    let no6 = valid_id("-lead");
    assert(!no6);
    let no7 = valid_id("trail-");
    assert(!no7);
    assert(!id_byte(utf8("has_under")[3]));
    let no8 = valid_id("has_under");
    assert(!no8);
    assert(!id_byte(utf8("has space")[3]));
    let no9 = valid_id("has space");
    assert(!no9);
    let no10 = valid_id("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa");
    assert(!no10);
    assert(!id_byte(utf8("a{")[1]));
    let no11 = valid_id("a{");
    assert(!no11);
}

fn main() {
    accepted_witnesses();
    refused_witnesses();
    proof {
        reveal_strlit("plugin-1");
        is_ascii_chars_encode_utf8("plugin-1"@);
        assert forall|i: int| 0 <= i < 8 implies id_byte(#[trigger] utf8("plugin-1")[i]) by {
            assert(0 <= i < 8);
        }
    }
    let ok = valid_id("plugin-1");
    assert(ok);
}

}
