use vstd::prelude::*;

verus! {

// The UTF-8 bytes of `text` (what `str::as_bytes` returns).
spec fn utf8(text: &str) -> Seq<u8> {
    vstd::utf8::encode_utf8(text@)
}

// A byte that would end or cut a line of the session protocol.
spec fn breaks_line(b: u8) -> bool {
    b == 10 || b == 13 || b == 0
}

fn id_ok(id: &str, max: usize) -> (result: bool)
    ensures
        result == (1 <= utf8(id).len() <= max && forall|i: int| 0 <= i < utf8(id).len() ==> !breaks_line(#[trigger] utf8(id)[i])),
        utf8(id).len() == 0 ==> !result,
        utf8(id).len() > max ==> !result,
        (exists|i: int| 0 <= i < utf8(id).len() && breaks_line(#[trigger] utf8(id)[i])) ==> !result,
{
/* EXECUTABLE_BODY */
}

fn main() {
    proof {
        reveal_strlit("default");
        vstd::utf8::is_ascii_chars_encode_utf8("default"@);
        reveal_strlit("");
        vstd::utf8::is_ascii_chars_encode_utf8(""@);
        reveal_strlit("a\nb");
        vstd::utf8::is_ascii_chars_encode_utf8("a\nb"@);
        reveal_strlit("a\rb");
        vstd::utf8::is_ascii_chars_encode_utf8("a\rb"@);
        reveal_strlit("ab\0");
        vstd::utf8::is_ascii_chars_encode_utf8("ab\0"@);
    }
    let ok = id_ok("default", 256);
    assert(ok);
    let exact = id_ok("default", 7);
    assert(exact);
    let long = id_ok("default", 6);
    assert(!long);
    let empty = id_ok("", 256);
    assert(!empty);
    let newline = id_ok("a\nb", 256);
    assert(!newline) by { assert(breaks_line(utf8("a\nb")[1])); }
    let carriage = id_ok("a\rb", 256);
    assert(!carriage) by { assert(breaks_line(utf8("a\rb")[1])); }
    let nul = id_ok("ab\0", 256);
    assert(!nul) by { assert(breaks_line(utf8("ab\0")[2])); }
}

}
