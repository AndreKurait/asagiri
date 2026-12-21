use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// The bytes `str::split_ascii_whitespace` splits on.
pub open spec fn ws(b: u8) -> bool {
    b == b' ' || b == b'\t' || b == b'\n' || b == 0x0cu8 || b == b'\r'
}

// `asagiri.containerd_api=`.
pub open spec fn key() -> Seq<u8> {
    seq![b'a', b's', b'a', b'g', b'i', b'r', b'i', b'.', b'c', b'o', b'n', b't', b'a', b'i', b'n', b'e', b'r', b'd', b'_',
        b'a', b'p', b'i', b'=']
}

// A word of the command line starts at `i`.
pub open spec fn word_start(s: Seq<u8>, i: int) -> bool {
    0 <= i < s.len() && !ws(s[i]) && (i == 0 || ws(s[i - 1]))
}

// The word starting at `i` begins with the key.
pub open spec fn key_word(s: Seq<u8>, i: int) -> bool {
    word_start(s, i) && i + 23 <= s.len() && forall|k: int| 0 <= k < 23 ==> #[trigger] s[i + k] == key()[k]
}

// The word starting at `i` is exactly `asagiri.containerd_api=1`.
pub open spec fn turns_on(s: Seq<u8>, i: int) -> bool {
    key_word(s, i) && i + 23 < s.len() && s[i + 23] == b'1' && (i + 24 == s.len() || ws(s[i + 24]))
}

// No word after `i` and before `n` begins with the key.
pub open spec fn none_after(s: Seq<u8>, i: int, n: int) -> bool {
    forall|j: int| i < j < n ==> !#[trigger] key_word(s, j)
}

// Among the words starting before `n`, the last one with the key is `asagiri.containerd_api=1`.
pub open spec fn asked_upto(s: Seq<u8>, n: int) -> bool {
    exists|i: int| 0 <= i < n && #[trigger] turns_on(s, i) && none_after(s, i, n)
}

pub open spec fn asked(s: Seq<u8>) -> bool {
    asked_upto(s, s.len() as int)
}

proof fn lemma_no_key_between(s: Seq<u8>, a: int, b: int)
    requires
        0 <= a <= b <= s.len(),
        forall|j: int| a <= j < b ==> !#[trigger] key_word(s, j),
    ensures
        asked_upto(s, b) == asked_upto(s, a),
{
    if asked_upto(s, b) {
        let i = choose|i: int| 0 <= i < b && #[trigger] turns_on(s, i) && none_after(s, i, b);
        assert(i < a);
        assert(none_after(s, i, a));
    }
    if asked_upto(s, a) {
        let i = choose|i: int| 0 <= i < a && #[trigger] turns_on(s, i) && none_after(s, i, a);
        assert(none_after(s, i, b));
    }
}

proof fn lemma_last_key_decides(s: Seq<u8>, a: int, b: int)
    requires
        0 <= a < b <= s.len(),
        key_word(s, a),
        forall|j: int| a < j < b ==> !#[trigger] key_word(s, j),
    ensures
        asked_upto(s, b) == turns_on(s, a),
{
    if asked_upto(s, b) {
        let i = choose|i: int| 0 <= i < b && #[trigger] turns_on(s, i) && none_after(s, i, b);
        if i < a {
            assert(!key_word(s, a));
        }
        assert(i == a);
    }
    if turns_on(s, a) {
        assert(none_after(s, a, b));
        assert(asked_upto(s, b));
    }
}

fn containerd_api_requested(cmdline: &str) -> (result: bool)
    ensures
        result == asked(vstd::utf8::encode_utf8(cmdline@)),
{
/* EXECUTABLE_BODY */
}

fn main() {
    let empty = containerd_api_requested("");
    proof {
        reveal_strlit("");
        vstd::utf8::is_ascii_chars_encode_utf8(""@);
    }
    assert(!empty);
    let on = containerd_api_requested("asagiri.containerd_api=1");
    proof {
        reveal_strlit("asagiri.containerd_api=1");
        vstd::utf8::is_ascii_chars_encode_utf8("asagiri.containerd_api=1"@);
        let s = vstd::utf8::encode_utf8("asagiri.containerd_api=1"@);
        assert(s.len() == 24);
        assert(forall|k: int| 0 <= k < 23 ==> #[trigger] s[0 + k] == key()[k]);
        assert(forall|k: int| 0 <= k < 24 ==> !ws(#[trigger] s[k]));
        assert(turns_on(s, 0));
        assert(none_after(s, 0, 24));
        assert(asked(s));
    }
    assert(on);
    let off = containerd_api_requested("asagiri.containerd_api=0");
    proof {
        reveal_strlit("asagiri.containerd_api=0");
        vstd::utf8::is_ascii_chars_encode_utf8("asagiri.containerd_api=0"@);
        let s = vstd::utf8::encode_utf8("asagiri.containerd_api=0"@);
        assert(s.len() == 24);
        assert(forall|k: int| 0 <= k < 24 ==> !ws(#[trigger] s[k]));
        assert forall|i: int| 0 <= i < 24 implies !#[trigger] turns_on(s, i) by {
            if i > 0 {
                assert(!ws(s[i - 1]));
            }
        }
        assert(!asked(s));
    }
    assert(!off);
}

}
