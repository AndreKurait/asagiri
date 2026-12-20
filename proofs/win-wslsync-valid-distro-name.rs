use vstd::prelude::*;
use vstd::utf8::*;

verus! {

// The bytes a distro name may not hold: ASCII control characters (NUL
// included) and / \ : * ? " < > |
spec fn forbidden(b: u8) -> bool {
    b <= 0x1f || b == 0x7f || b == b'/' || b == b'\\' || b == b':' || b == b'*' || b == b'?' || b == b'"'
        || b == b'<' || b == b'>' || b == b'|'
}

// A single path component that cannot be read as an option.
spec fn valid(name: Seq<char>) -> bool {
    let b = encode_utf8(name);
    b.len() > 0 && name != "."@ && name != ".."@ && b[0] != b'-'
        && forall|i: int| 0 <= i < b.len() ==> !forbidden(#[trigger] b[i])
}

fn valid_distro_name(name: &str) -> (result: bool)
    ensures
        result == valid(name@),
        result ==> name@.len() > 0,
        name@ == "."@ || name@ == ".."@ ==> !result,
        (exists|i: int| 0 <= i < encode_utf8(name@).len() && forbidden(#[trigger] encode_utf8(name@)[i])) ==> !result,
{
/* EXECUTABLE_BODY */
}

fn main() {
    proof {
        reveal_strlit("");
        reveal_strlit(".");
        reveal_strlit("..");
    }
    let empty = valid_distro_name("");
    assert(!empty);
    let dot = valid_distro_name(".");
    assert(!dot);
    let dots = valid_distro_name("..");
    assert(!dots);
    proof {
        reveal_strlit("-e");
        is_ascii_chars_encode_utf8("-e"@);
        assert(encode_utf8("-e"@)[0] == ("-e"@)[0] as u8);
    }
    let bad0 = valid_distro_name("-e");
    assert(!bad0);
    proof {
        reveal_strlit("--shutdown");
        is_ascii_chars_encode_utf8("--shutdown"@);
        assert(encode_utf8("--shutdown"@)[0] == ("--shutdown"@)[0] as u8);
    }
    let bad1 = valid_distro_name("--shutdown");
    assert(!bad1);
    proof {
        reveal_strlit("a/b");
        is_ascii_chars_encode_utf8("a/b"@);
        assert(encode_utf8("a/b"@)[1] == ("a/b"@)[1] as u8);
    }
    let bad2 = valid_distro_name("a/b");
    assert(!bad2);
    proof {
        reveal_strlit("a\\b");
        is_ascii_chars_encode_utf8("a\\b"@);
        assert(encode_utf8("a\\b"@)[1] == ("a\\b"@)[1] as u8);
    }
    let bad3 = valid_distro_name("a\\b");
    assert(!bad3);
    proof {
        reveal_strlit("bad:distro");
        is_ascii_chars_encode_utf8("bad:distro"@);
        assert(encode_utf8("bad:distro"@)[3] == ("bad:distro"@)[3] as u8);
    }
    let bad4 = valid_distro_name("bad:distro");
    assert(!bad4);
    proof {
        reveal_strlit("bad*distro");
        is_ascii_chars_encode_utf8("bad*distro"@);
        assert(encode_utf8("bad*distro"@)[3] == ("bad*distro"@)[3] as u8);
    }
    let bad5 = valid_distro_name("bad*distro");
    assert(!bad5);
    proof {
        reveal_strlit("bad?distro");
        is_ascii_chars_encode_utf8("bad?distro"@);
        assert(encode_utf8("bad?distro"@)[3] == ("bad?distro"@)[3] as u8);
    }
    let bad6 = valid_distro_name("bad?distro");
    assert(!bad6);
    proof {
        reveal_strlit("bad\"distro");
        is_ascii_chars_encode_utf8("bad\"distro"@);
        assert(encode_utf8("bad\"distro"@)[3] == ("bad\"distro"@)[3] as u8);
    }
    let bad7 = valid_distro_name("bad\"distro");
    assert(!bad7);
    proof {
        reveal_strlit("bad|distro");
        is_ascii_chars_encode_utf8("bad|distro"@);
        assert(encode_utf8("bad|distro"@)[3] == ("bad|distro"@)[3] as u8);
    }
    let bad8 = valid_distro_name("bad|distro");
    assert(!bad8);
    proof {
        reveal_strlit("a<b");
        is_ascii_chars_encode_utf8("a<b"@);
        assert(encode_utf8("a<b"@)[1] == ("a<b"@)[1] as u8);
    }
    let bad9 = valid_distro_name("a<b");
    assert(!bad9);
    proof {
        reveal_strlit("a>b");
        is_ascii_chars_encode_utf8("a>b"@);
        assert(encode_utf8("a>b"@)[1] == ("a>b"@)[1] as u8);
    }
    let bad10 = valid_distro_name("a>b");
    assert(!bad10);
    proof {
        reveal_strlit("a\u{7f}b");
        is_ascii_chars_encode_utf8("a\u{7f}b"@);
        assert(encode_utf8("a\u{7f}b"@)[1] == ("a\u{7f}b"@)[1] as u8);
    }
    let bad11 = valid_distro_name("a\u{7f}b");
    assert(!bad11);
    proof {
        reveal_strlit("a\tb");
        is_ascii_chars_encode_utf8("a\tb"@);
        assert(encode_utf8("a\tb"@)[1] == ("a\tb"@)[1] as u8);
    }
    let bad12 = valid_distro_name("a\tb");
    assert(!bad12);
    proof {
        reveal_strlit("a\0b");
        is_ascii_chars_encode_utf8("a\0b"@);
        assert(encode_utf8("a\0b"@)[1] == ("a\0b"@)[1] as u8);
    }
    let bad13 = valid_distro_name("a\0b");
    assert(!bad13);
    proof {
        reveal_strlit("Ubuntu");
        is_ascii_chars_encode_utf8("Ubuntu"@);
    }
    let good0 = valid_distro_name("Ubuntu");
    assert(good0);
    proof {
        reveal_strlit("Ubuntu-24.04");
        is_ascii_chars_encode_utf8("Ubuntu-24.04"@);
    }
    let good1 = valid_distro_name("Ubuntu-24.04");
    assert(good1);
    proof {
        reveal_strlit("NixOS");
        is_ascii_chars_encode_utf8("NixOS"@);
    }
    let good2 = valid_distro_name("NixOS");
    assert(good2);
    proof {
        reveal_strlit("Arch_Linux");
        is_ascii_chars_encode_utf8("Arch_Linux"@);
    }
    let good3 = valid_distro_name("Arch_Linux");
    assert(good3);
    proof {
        reveal_strlit("my.distro");
        is_ascii_chars_encode_utf8("my.distro"@);
    }
    let good4 = valid_distro_name("my.distro");
    assert(good4);
    proof {
        reveal_strlit("a b");
        is_ascii_chars_encode_utf8("a b"@);
    }
    let good5 = valid_distro_name("a b");
    assert(good5);
    proof {
        reveal_strlit("O'Neil");
        is_ascii_chars_encode_utf8("O'Neil"@);
    }
    let good6 = valid_distro_name("O'Neil");
    assert(good6);
}

}
