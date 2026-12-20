use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// The UTF-8 bytes of `v` (what `str::as_bytes` returns).
spec fn utf8(v: &str) -> Seq<u8> {
    vstd::utf8::encode_utf8(v@)
}

// What a view name may hold: an ASCII letter or digit, `-` or `_`.
spec fn view_byte(b: u8) -> bool {
    (b'0' <= b <= b'9') || (b'A' <= b <= b'Z') || (b'a' <= b <= b'z') || b == b'-' || b == b'_'
}

// A view name: at most 64 such bytes, not led by `-` (the empty name passes).
spec fn view(b: Seq<u8>) -> bool {
    b.len() <= 64 && (b.len() > 0 ==> b[0] != b'-') && forall|i: int| 0 <= i < b.len() ==> view_byte(#[trigger] b[i])
}

fn valid_view(v: &str) -> (result: bool)
    ensures
        result == view(utf8(v)),
        utf8(v).len() > 64 ==> !result,
        utf8(v).len() > 0 && utf8(v)[0] == b'-' ==> !result,
        result ==> forall|i: int| 0 <= i < utf8(v).len() ==> {
            let b = #[trigger] utf8(v)[i];
            b != b' ' && b != b'/' && b != 0u8 && b != b'=' && b < 0x80u8
        },
{
/* EXECUTABLE_BODY */
}

fn main() {
    let r0 = valid_view("images");
    proof {
        reveal_strlit("images");
        vstd::utf8::is_ascii_chars_encode_utf8("images"@);
        assert(view(utf8("images")));
    }
    assert(r0);
    let r1 = valid_view("compose_1");
    proof {
        reveal_strlit("compose_1");
        vstd::utf8::is_ascii_chars_encode_utf8("compose_1"@);
        assert(view(utf8("compose_1")));
    }
    assert(r1);
    let r2 = valid_view("a-b");
    proof {
        reveal_strlit("a-b");
        vstd::utf8::is_ascii_chars_encode_utf8("a-b"@);
        assert(view(utf8("a-b")));
    }
    assert(r2);
    let r3 = valid_view("");
    proof {
        reveal_strlit("");
        vstd::utf8::is_ascii_chars_encode_utf8(""@);
    }
    assert(r3);
    let r4 = valid_view("-");
    proof {
        reveal_strlit("-");
        vstd::utf8::is_ascii_chars_encode_utf8("-"@);
    }
    assert(!r4);
    let r5 = valid_view("--start");
    proof {
        reveal_strlit("--start");
        vstd::utf8::is_ascii_chars_encode_utf8("--start"@);
    }
    assert(!r5);
    let r6 = valid_view("a b");
    proof {
        reveal_strlit("a b");
        vstd::utf8::is_ascii_chars_encode_utf8("a b"@);
        assert(!view_byte(utf8("a b")[1]));
    }
    assert(!r6);
    let r7 = valid_view("a/b");
    proof {
        reveal_strlit("a/b");
        vstd::utf8::is_ascii_chars_encode_utf8("a/b"@);
        assert(!view_byte(utf8("a/b")[1]));
    }
    assert(!r7);
    let r8 = valid_view("a.b");
    proof {
        reveal_strlit("a.b");
        vstd::utf8::is_ascii_chars_encode_utf8("a.b"@);
        assert(!view_byte(utf8("a.b")[1]));
    }
    assert(!r8);
    let r9 = valid_view("x@");
    proof {
        reveal_strlit("x@");
        vstd::utf8::is_ascii_chars_encode_utf8("x@"@);
        assert(!view_byte(utf8("x@")[1]));
    }
    assert(!r9);
    let r10 = valid_view("x[");
    proof {
        reveal_strlit("x[");
        vstd::utf8::is_ascii_chars_encode_utf8("x["@);
        assert(!view_byte(utf8("x[")[1]));
    }
    assert(!r10);
    let r11 = valid_view("x`");
    proof {
        reveal_strlit("x`");
        vstd::utf8::is_ascii_chars_encode_utf8("x`"@);
        assert(!view_byte(utf8("x`")[1]));
    }
    assert(!r11);
    let r12 = valid_view("x{");
    proof {
        reveal_strlit("x{");
        vstd::utf8::is_ascii_chars_encode_utf8("x{"@);
        assert(!view_byte(utf8("x{")[1]));
    }
    assert(!r12);
    let r13 = valid_view("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa");
    proof {
        reveal_strlit("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa");
        vstd::utf8::is_ascii_chars_encode_utf8("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"@);
        assert(view(utf8("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa")));
    }
    assert(r13);
    let r14 = valid_view("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa");
    proof {
        reveal_strlit("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa");
        vstd::utf8::is_ascii_chars_encode_utf8("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"@);
    }
    assert(!r14);
}

}
