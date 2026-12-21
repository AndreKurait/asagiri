use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

spec fn alnum(b: u8) -> bool {
    (b'0' <= b <= b'9') || (b'A' <= b <= b'Z') || (b'a' <= b <= b'z')
}

// A byte a tag may hold anywhere.
spec fn tag_byte(b: u8) -> bool {
    alnum(b) || b == b'.' || b == b'_' || b == b'-'
}

// ASCII lowercase, as str::eq_ignore_ascii_case compares.
spec fn lower(b: u8) -> u8 {
    if b'A' <= b <= b'Z' { (b + 32) as u8 } else { b }
}

spec fn reset_word() -> Seq<u8> {
    seq![b'd', b'e', b'f', b'a', b'u', b'l', b't']
}

// The UTF-8 bytes of `tag` (what `str::as_bytes` returns).
spec fn utf8(tag: &str) -> Seq<u8> {
    vstd::utf8::encode_utf8(tag@)
}

// Bytes i - 1 and i are both dots.
spec fn double_dot(s: Seq<u8>, i: int) -> bool {
    s[i - 1] == b'.' && s[i] == b'.'
}

// `default` in any ASCII case.
spec fn is_reset(s: Seq<u8>) -> bool {
    s.len() == 7 && forall|i: int| 0 <= i < 7 ==> lower(#[trigger] s[i]) == reset_word()[i]
}

spec fn clean_tag(s: Seq<u8>) -> bool {
    &&& 1 <= s.len() <= 128
    &&& alnum(s[0])
    &&& forall|i: int| 0 <= i < s.len() ==> tag_byte(#[trigger] s[i])
    &&& forall|i: int| #![trigger s[i]] 0 < i < s.len() ==> !double_dot(s, i)
    &&& !is_reset(s)
}

fn valid_version(tag: &str) -> (result: bool)
    ensures
        result == clean_tag(utf8(tag)),
        utf8(tag).len() == 0 || utf8(tag).len() > 128 ==> !result,
        is_reset(utf8(tag)) ==> !result,
        result ==> forall|i: int| 0 <= i < utf8(tag).len() ==> {
            let b = #[trigger] utf8(tag)[i];
            b < 0x80u8 && b > 0x20u8 && b != b'/' && b != b':' && b != b'@' && b != b'?' && b != b'&' && b != b'#'
        },
{
/* EXECUTABLE_BODY */
}

// Clean tags of every shape, and a near miss of the reset word: accepted.
fn accepted() {
    let tag = valid_version("v1.31.4-k3s1");
    proof {
        reveal_strlit("v1.31.4-k3s1");
        vstd::utf8::is_ascii_chars_encode_utf8("v1.31.4-k3s1"@);
        assert forall|i: int| 0 <= i < 12 implies tag_byte(#[trigger] utf8("v1.31.4-k3s1")[i]) by { assert(0 <= i < 12); }
        assert forall|i: int| 0 < i < 12 implies !double_dot(utf8("v1.31.4-k3s1"), i) by { assert(0 < i < 12); }
    }
    assert(tag);
    let old = valid_version("v1.21.14-k3s1");
    proof {
        reveal_strlit("v1.21.14-k3s1");
        vstd::utf8::is_ascii_chars_encode_utf8("v1.21.14-k3s1"@);
        assert forall|i: int| 0 <= i < 13 implies tag_byte(#[trigger] utf8("v1.21.14-k3s1")[i]) by { assert(0 <= i < 13); }
        assert forall|i: int| 0 < i < 13 implies !double_dot(utf8("v1.21.14-k3s1"), i) by { assert(0 < i < 13); }
    }
    assert(old);
    let rc = valid_version("v1.31.4-rc1-k3s1");
    proof {
        reveal_strlit("v1.31.4-rc1-k3s1");
        vstd::utf8::is_ascii_chars_encode_utf8("v1.31.4-rc1-k3s1"@);
        assert forall|i: int| 0 <= i < 16 implies tag_byte(#[trigger] utf8("v1.31.4-rc1-k3s1")[i]) by { assert(0 <= i < 16); }
        assert forall|i: int| 0 < i < 16 implies !double_dot(utf8("v1.31.4-rc1-k3s1"), i) by { assert(0 < i < 16); }
    }
    assert(rc);
    let bare = valid_version("1.31.4-k3s1");
    proof {
        reveal_strlit("1.31.4-k3s1");
        vstd::utf8::is_ascii_chars_encode_utf8("1.31.4-k3s1"@);
        assert forall|i: int| 0 <= i < 11 implies tag_byte(#[trigger] utf8("1.31.4-k3s1")[i]) by { assert(0 <= i < 11); }
        assert forall|i: int| 0 < i < 11 implies !double_dot(utf8("1.31.4-k3s1"), i) by { assert(0 < i < 11); }
    }
    assert(bare);
    let under = valid_version("v1.30.0_k3s1");
    proof {
        reveal_strlit("v1.30.0_k3s1");
        vstd::utf8::is_ascii_chars_encode_utf8("v1.30.0_k3s1"@);
        assert forall|i: int| 0 <= i < 12 implies tag_byte(#[trigger] utf8("v1.30.0_k3s1")[i]) by { assert(0 <= i < 12); }
        assert forall|i: int| 0 < i < 12 implies !double_dot(utf8("v1.30.0_k3s1"), i) by { assert(0 < i < 12); }
    }
    assert(under);
    let one = valid_version("v");
    proof {
        reveal_strlit("v");
        vstd::utf8::is_ascii_chars_encode_utf8("v"@);
        assert forall|i: int| 0 <= i < 1 implies tag_byte(#[trigger] utf8("v")[i]) by { assert(0 <= i < 1); }
        assert forall|i: int| 0 < i < 1 implies !double_dot(utf8("v"), i) by { assert(0 < i < 1); }
    }
    assert(one);
    let near = valid_version("defaulT1");
    proof {
        reveal_strlit("defaulT1");
        vstd::utf8::is_ascii_chars_encode_utf8("defaulT1"@);
        assert forall|i: int| 0 <= i < 8 implies tag_byte(#[trigger] utf8("defaulT1")[i]) by { assert(0 <= i < 8); }
        assert forall|i: int| 0 < i < 8 implies !double_dot(utf8("defaulT1"), i) by { assert(0 < i < 8); }
    }
    assert(near);
}

// The reset word in three cases, and the empty tag: refused.
fn reset_and_empty() {
    let empty = valid_version("");
    proof {
        reveal_strlit("");
        vstd::utf8::is_ascii_chars_encode_utf8(""@);
    }
    assert(!empty);
    let lower = valid_version("default");
    proof {
        reveal_strlit("default");
        vstd::utf8::is_ascii_chars_encode_utf8("default"@);
    }
    assert(!lower);
    let upper = valid_version("DEFAULT");
    proof {
        reveal_strlit("DEFAULT");
        vstd::utf8::is_ascii_chars_encode_utf8("DEFAULT"@);
    }
    assert(!upper);
    let mixed = valid_version("DeFaulT");
    proof {
        reveal_strlit("DeFaulT");
        vstd::utf8::is_ascii_chars_encode_utf8("DeFaulT"@);
    }
    assert(!mixed);
}

// One bad byte, a bad first byte, or two dots: refused.
// The witnesses get a prover of their own: checked after a rejected body in the same solver,
// they ran out of its resource limit at 30% of the default budget on x86-64 Linux.
#[verifier::spinoff_prover]
fn bad_bytes() {
    let space = valid_version("v1.31.4 k3s1");
    proof {
        reveal_strlit("v1.31.4 k3s1");
        vstd::utf8::is_ascii_chars_encode_utf8("v1.31.4 k3s1"@);
        assert(!tag_byte(utf8("v1.31.4 k3s1")[7]));
    }
    assert(!space);
    let lead_space = valid_version(" v1");
    proof {
        reveal_strlit(" v1");
        vstd::utf8::is_ascii_chars_encode_utf8(" v1"@);
        assert(!tag_byte(utf8(" v1")[0]));
    }
    assert(!lead_space);
    let trail = valid_version("v1 ");
    proof {
        reveal_strlit("v1 ");
        vstd::utf8::is_ascii_chars_encode_utf8("v1 "@);
        assert(!tag_byte(utf8("v1 ")[2]));
    }
    assert(!trail);
    let slash = valid_version("v1.31.4/k3s1");
    proof {
        reveal_strlit("v1.31.4/k3s1");
        vstd::utf8::is_ascii_chars_encode_utf8("v1.31.4/k3s1"@);
        assert(!tag_byte(utf8("v1.31.4/k3s1")[7]));
    }
    assert(!slash);
    let colon = valid_version("v1.31.4:k3s1");
    proof {
        reveal_strlit("v1.31.4:k3s1");
        vstd::utf8::is_ascii_chars_encode_utf8("v1.31.4:k3s1"@);
        assert(!tag_byte(utf8("v1.31.4:k3s1")[7]));
    }
    assert(!colon);
    let at = valid_version("v1.31.4@sha256");
    proof {
        reveal_strlit("v1.31.4@sha256");
        vstd::utf8::is_ascii_chars_encode_utf8("v1.31.4@sha256"@);
        assert(!tag_byte(utf8("v1.31.4@sha256")[7]));
    }
    assert(!at);
    let query = valid_version("v1?tag=evil");
    proof {
        reveal_strlit("v1?tag=evil");
        vstd::utf8::is_ascii_chars_encode_utf8("v1?tag=evil"@);
        assert(!tag_byte(utf8("v1?tag=evil")[2]));
    }
    assert(!query);
    let amp = valid_version("v1&x");
    proof {
        reveal_strlit("v1&x");
        vstd::utf8::is_ascii_chars_encode_utf8("v1&x"@);
        assert(!tag_byte(utf8("v1&x")[2]));
    }
    assert(!amp);
    let hash = valid_version("v1#frag");
    proof {
        reveal_strlit("v1#frag");
        vstd::utf8::is_ascii_chars_encode_utf8("v1#frag"@);
        assert(!tag_byte(utf8("v1#frag")[2]));
    }
    assert(!hash);
    let dash = valid_version("-v1");
    proof {
        reveal_strlit("-v1");
        vstd::utf8::is_ascii_chars_encode_utf8("-v1"@);
        assert(!alnum(utf8("-v1")[0]));
    }
    assert(!dash);
    let dot = valid_version(".v1");
    proof {
        reveal_strlit(".v1");
        vstd::utf8::is_ascii_chars_encode_utf8(".v1"@);
        assert(!alnum(utf8(".v1")[0]));
    }
    assert(!dot);
    let lowdash = valid_version("_v1");
    proof {
        reveal_strlit("_v1");
        vstd::utf8::is_ascii_chars_encode_utf8("_v1"@);
        assert(!alnum(utf8("_v1")[0]));
    }
    assert(!lowdash);
    let dots = valid_version("v1..31");
    proof {
        reveal_strlit("v1..31");
        vstd::utf8::is_ascii_chars_encode_utf8("v1..31"@);
        assert(double_dot(utf8("v1..31"), 3));
    }
    assert(!dots);
    let newline = valid_version("v1\n");
    proof {
        reveal_strlit("v1\n");
        vstd::utf8::is_ascii_chars_encode_utf8("v1\n"@);
        assert(!tag_byte(utf8("v1\n")[2]));
    }
    assert(!newline);
    let nul = valid_version("v1\0");
    proof {
        reveal_strlit("v1\0");
        vstd::utf8::is_ascii_chars_encode_utf8("v1\0"@);
        assert(!tag_byte(utf8("v1\0")[2]));
    }
    assert(!nul);
    let esc = valid_version("v1\x1b[31m");
    proof {
        reveal_strlit("v1\x1b[31m");
        vstd::utf8::is_ascii_chars_encode_utf8("v1\x1b[31m"@);
        assert(!tag_byte(utf8("v1\x1b[31m")[2]));
    }
    assert(!esc);
}

fn main() {
    let ok = valid_version("v1.31.4-k3s1");
    proof {
        reveal_strlit("v1.31.4-k3s1");
        vstd::utf8::is_ascii_chars_encode_utf8("v1.31.4-k3s1"@);
        assert forall|i: int| 0 <= i < 12 implies tag_byte(#[trigger] utf8("v1.31.4-k3s1")[i]) by { assert(0 <= i < 12); }
        assert forall|i: int| 0 < i < 12 implies !double_dot(utf8("v1.31.4-k3s1"), i) by { assert(0 < i < 12); }
    }
    assert(ok);
    accepted();
    reset_and_empty();
    bad_bytes();
}

}
