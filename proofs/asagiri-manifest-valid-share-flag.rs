use vstd::prelude::*;
use vstd::utf8::*;

verus! {

/* EXECUTABLE_ITEMS */

// The UTF-8 bytes of `s` (what `str::as_bytes` returns).
spec fn utf8(s: &str) -> Seq<u8> {
    encode_utf8(s@)
}

spec fn lower(b: u8) -> bool {
    b'a' <= b <= b'z'
}

// a-z, 0-9 or '-'.
spec fn flag_byte(b: u8) -> bool {
    lower(b) || (b'0' <= b <= b'9') || b == b'-'
}

// asagiri share's own flags, and port.
spec fn reserved(t: Seq<char>) -> bool {
    t == "name"@ || t == "auth"@ || t == "no-reserve"@ || t == "json"@ || t == "help"@ || t == "h"@ || t == "port"@
}

spec fn share_flag(s: &str) -> bool {
    1 <= utf8(s).len() <= 16
        && lower(utf8(s)[0])
        && (forall|i: int| 0 <= i < utf8(s).len() ==> flag_byte(#[trigger] utf8(s)[i]))
        && !reserved(s@)
}

// The loops do not change `s` or the bytes it is read as, so what is known
// about them before a loop holds inside it.
#[verifier::loop_isolation(false)]
fn valid_share_flag(s: &str) -> (result: bool)
    ensures
        result == share_flag(s),
        result ==> 1 <= utf8(s).len() <= 16,
        result ==> lower(utf8(s)[0]),
        result ==> !reserved(s@),
{
/* EXECUTABLE_BODY */
}

fn reserved_witnesses() {
    proof {
        reveal_strlit("name");
        is_ascii_chars_encode_utf8("name"@);
        reveal_strlit("auth");
        is_ascii_chars_encode_utf8("auth"@);
        reveal_strlit("no-reserve");
        is_ascii_chars_encode_utf8("no-reserve"@);
        reveal_strlit("json");
        is_ascii_chars_encode_utf8("json"@);
        reveal_strlit("help");
        is_ascii_chars_encode_utf8("help"@);
        reveal_strlit("h");
        is_ascii_chars_encode_utf8("h"@);
        reveal_strlit("port");
        is_ascii_chars_encode_utf8("port"@);
    }
    let no0 = valid_share_flag("name");
    assert(!no0);
    let no1 = valid_share_flag("auth");
    assert(!no1);
    let no2 = valid_share_flag("no-reserve");
    assert(!no2);
    let no3 = valid_share_flag("json");
    assert(!no3);
    let no4 = valid_share_flag("help");
    assert(!no4);
    let no5 = valid_share_flag("h");
    assert(!no5);
    let no6 = valid_share_flag("port");
    assert(!no6);
}

fn accepted_witnesses() {
    proof {
        reveal_strlit("ex");
        is_ascii_chars_encode_utf8("ex"@);
        reveal_strlit("a");
        is_ascii_chars_encode_utf8("a"@);
        reveal_strlit("h");
        reveal_strlit("web-2");
        is_ascii_chars_encode_utf8("web-2"@);
        reveal_strlit("aaaaaaaaaaaaaaaa");
        is_ascii_chars_encode_utf8("aaaaaaaaaaaaaaaa"@);
        reveal_strlit("names");
        is_ascii_chars_encode_utf8("names"@);
        reveal_strlit("p");
        is_ascii_chars_encode_utf8("p"@);
        reveal_strlit("h");
    }
    proof {
        assert forall|i: int| 0 <= i < 2 implies flag_byte(#[trigger] utf8("ex")[i]) by {
            assert(0 <= i < 2);
        }
    }
    let ok0 = valid_share_flag("ex");
    assert(ok0);
    proof {
        assert forall|i: int| 0 <= i < 1 implies flag_byte(#[trigger] utf8("a")[i]) by {
            assert(0 <= i < 1);
        }
        assert("a"@[0] != "h"@[0]);
    }
    let ok1 = valid_share_flag("a");
    assert(ok1);
    proof {
        assert forall|i: int| 0 <= i < 5 implies flag_byte(#[trigger] utf8("web-2")[i]) by {
            assert(0 <= i < 5);
        }
    }
    let ok2 = valid_share_flag("web-2");
    assert(ok2);
    proof {
        assert forall|i: int| 0 <= i < 16 implies flag_byte(#[trigger] utf8("aaaaaaaaaaaaaaaa")[i]) by {
            assert(0 <= i < 16);
        }
    }
    let ok3 = valid_share_flag("aaaaaaaaaaaaaaaa");
    assert(ok3);
    proof {
        assert forall|i: int| 0 <= i < 5 implies flag_byte(#[trigger] utf8("names")[i]) by {
            assert(0 <= i < 5);
        }
    }
    let ok4 = valid_share_flag("names");
    assert(ok4);
    proof {
        assert forall|i: int| 0 <= i < 1 implies flag_byte(#[trigger] utf8("p")[i]) by {
            assert(0 <= i < 1);
        }
        assert("p"@[0] != "h"@[0]);
    }
    let ok5 = valid_share_flag("p");
    assert(ok5);
}

fn refused_witnesses() {
    proof {
        reveal_strlit("");
        is_ascii_chars_encode_utf8(""@);
        reveal_strlit("9ex");
        is_ascii_chars_encode_utf8("9ex"@);
        reveal_strlit("-ex");
        is_ascii_chars_encode_utf8("-ex"@);
        reveal_strlit("Ex");
        is_ascii_chars_encode_utf8("Ex"@);
        reveal_strlit("e x");
        is_ascii_chars_encode_utf8("e x"@);
        reveal_strlit("e_x");
        is_ascii_chars_encode_utf8("e_x"@);
        reveal_strlit("aaaaaaaaaaaaaaaaa");
        is_ascii_chars_encode_utf8("aaaaaaaaaaaaaaaaa"@);
    }
    let no0 = valid_share_flag("");
    assert(!no0);
    let no1 = valid_share_flag("9ex");
    assert(!no1);
    let no2 = valid_share_flag("-ex");
    assert(!no2);
    let no3 = valid_share_flag("Ex");
    assert(!no3);
    assert(!flag_byte(utf8("e x")[1]));
    let no4 = valid_share_flag("e x");
    assert(!no4);
    assert(!flag_byte(utf8("e_x")[1]));
    let no5 = valid_share_flag("e_x");
    assert(!no5);
    let no6 = valid_share_flag("aaaaaaaaaaaaaaaaa");
    assert(!no6);
}

fn main() {
    reserved_witnesses();
    accepted_witnesses();
    refused_witnesses();
    proof {
        reveal_strlit("port");
        is_ascii_chars_encode_utf8("port"@);
    }
    let refused = valid_share_flag("port");
    assert(!refused);
}

}
