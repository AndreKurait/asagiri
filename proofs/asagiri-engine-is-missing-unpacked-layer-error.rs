use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// The UTF-8 bytes of `s` (what `str::as_bytes` returns).
spec fn utf8(s: &str) -> Seq<u8> {
    vstd::utf8::encode_utf8(s@)
}

// The word `w` occurs in `s` starting at `k`.
spec fn occurs_at(s: Seq<u8>, w: Seq<u8>, k: int) -> bool {
    0 <= k && k + w.len() <= s.len() && s.subrange(k, k + w.len()) == w
}

// `s` ends with `w`.
spec fn ends_with(s: Seq<u8>, w: Seq<u8>) -> bool {
    w.len() <= s.len() && s.subrange(s.len() - w.len(), s.len() as int) == w
}

// The two words, byte for byte: `layer sha256:` and ` is not unpacked`.
fn is_missing_unpacked_layer_error(msg: &str) -> (result: bool)
    ensures
        result == ((exists|k: int| occurs_at(utf8(msg), LAYER@, k)) && ends_with(utf8(msg), NOT_UNPACKED@)),
        utf8(msg).len() < 16 ==> !result,
        LAYER@ == seq![108u8, 97u8, 121u8, 101u8, 114u8, 32u8, 115u8, 104u8, 97u8, 50u8, 53u8, 54u8, 58u8],
        NOT_UNPACKED@ == seq![32u8, 105u8, 115u8, 32u8, 110u8, 111u8, 116u8, 32u8, 117u8, 110u8, 112u8, 97u8, 99u8, 107u8, 101u8, 100u8],
{
/* EXECUTABLE_BODY */
}

fn main() {
    let short = is_missing_unpacked_layer_error("layer sha256:0123 is not unpacked");
    proof {
        reveal_strlit("layer sha256:0123 is not unpacked");
        vstd::utf8::is_ascii_chars_encode_utf8("layer sha256:0123 is not unpacked"@);
        let s = utf8("layer sha256:0123 is not unpacked");
        assert(s.subrange(0, 13) =~= LAYER@);
        assert(occurs_at(s, LAYER@, 0));
        assert(s.subrange(s.len() - 16, s.len() as int) =~= NOT_UNPACKED@);
    }
    assert(short);
    let empty = is_missing_unpacked_layer_error("");
    proof {
        reveal_strlit("");
        vstd::utf8::is_ascii_chars_encode_utf8(""@);
    }
    assert(!empty);
    let stopped = is_missing_unpacked_layer_error("the VM stopped");
    proof {
        reveal_strlit("the VM stopped");
        vstd::utf8::is_ascii_chars_encode_utf8("the VM stopped"@);
    }
    assert(!stopped);
    let no_layer = is_missing_unpacked_layer_error("disk sha256:0123 is not unpacked");
    proof {
        reveal_strlit("disk sha256:0123 is not unpacked");
        vstd::utf8::is_ascii_chars_encode_utf8("disk sha256:0123 is not unpacked"@);
        let s = utf8("disk sha256:0123 is not unpacked");
        assert(s.subrange(s.len() - 16, s.len() as int) =~= NOT_UNPACKED@);
        assert forall|k: int| !occurs_at(s, LAYER@, k) by {
            if occurs_at(s, LAYER@, k) {
                assert(s.subrange(k, k + 13)[5] == LAYER@[5]);
                assert(s.subrange(k, k + 13)[0] == LAYER@[0]);
                assert(s.subrange(k, k + 13)[1] == LAYER@[1]);
            }
        }
    }
    assert(!no_layer);
}

}
