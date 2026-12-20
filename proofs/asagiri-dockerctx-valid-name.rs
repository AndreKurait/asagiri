use vstd::prelude::*;
use vstd::utf8::*;

verus! {

/* EXECUTABLE_ITEMS */

// A byte a docker context name may hold: an ASCII letter or digit, `_`, `.` or `-`.
spec fn name_byte(b: u8) -> bool {
    (b'0' <= b <= b'9') || (b'A' <= b <= b'Z') || (b'a' <= b <= b'z') || b == b'_' || b == b'.' || b == b'-'
}

spec fn valid(name: &str) -> bool {
    encode_utf8(name@).len() > 0 && name@ != "."@ && name@ != ".."@
        && forall|i: int| 0 <= i < encode_utf8(name@).len() ==> name_byte(#[trigger] encode_utf8(name@)[i])
}

fn valid_name(name: &str) -> (result: bool)
    ensures
        result == valid(name),
        result ==> name@ != "."@ && name@ != ".."@,
        result ==> forall|i: int| 0 <= i < encode_utf8(name@).len() ==> {
            let b = #[trigger] encode_utf8(name@)[i];
            b != b'/' && b != b'\\' && b != 0u8 && b != b' ' && b < 0x80u8
        },
{
/* EXECUTABLE_BODY */
}

fn main() {
    let ours = "asagiri-dev";
    proof {
        reveal_strlit("asagiri-dev");
        reveal_strlit(".");
        reveal_strlit("..");
        is_ascii_chars_encode_utf8(ours@);
        assert(ours@ != "."@ && ours@ != ".."@) by {
            assert(ours@.len() != "."@.len() && ours@.len() != ".."@.len());
        }
        assert forall|i: int| 0 <= i < 11 implies name_byte(#[trigger] encode_utf8(ours@)[i]) by {}
    }
    let r = valid_name(ours);
    assert(r);

    let every = "a_Z.9-";
    proof {
        reveal_strlit("a_Z.9-");
        reveal_strlit(".");
        reveal_strlit("..");
        is_ascii_chars_encode_utf8(every@);
        assert(every@ != "."@ && every@ != ".."@) by {
            assert(every@.len() != "."@.len() && every@.len() != ".."@.len());
        }
        assert forall|i: int| 0 <= i < 6 implies name_byte(#[trigger] encode_utf8(every@)[i]) by {}
    }
    let r = valid_name(every);
    assert(r);

    // Three dots is a name, not a parent reference.
    let dots = "...";
    proof {
        reveal_strlit("...");
        reveal_strlit(".");
        reveal_strlit("..");
        is_ascii_chars_encode_utf8(dots@);
        assert(dots@ != "."@ && dots@ != ".."@) by {
            assert(dots@.len() != "."@.len() && dots@.len() != ".."@.len());
        }
        assert forall|i: int| 0 <= i < 3 implies name_byte(#[trigger] encode_utf8(dots@)[i]) by {}
    }
    let r = valid_name(dots);
    assert(r);

    let empty = "";
    proof {
        reveal_strlit("");
        assert(encode_utf8(empty@).len() == 0);
    }
    let r = valid_name(empty);
    assert(!r);

    let r = valid_name(".");
    assert(!r);
    let r = valid_name("..");
    assert(!r);

    let escape = "../x";
    proof {
        reveal_strlit("../x");
        is_ascii_chars_encode_utf8(escape@);
        assert(!name_byte(encode_utf8(escape@)[2]));
    }
    let r = valid_name(escape);
    assert(!r);

    let back = "a\\b";
    proof {
        reveal_strlit("a\\b");
        is_ascii_chars_encode_utf8(back@);
        assert(!name_byte(encode_utf8(back@)[1]));
    }
    let r = valid_name(back);
    assert(!r);

    let space = "my ctx";
    proof {
        reveal_strlit("my ctx");
        is_ascii_chars_encode_utf8(space@);
        assert(!name_byte(encode_utf8(space@)[2]));
    }
    let r = valid_name(space);
    assert(!r);
}

}
