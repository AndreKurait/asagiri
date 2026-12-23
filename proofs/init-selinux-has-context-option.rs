use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

/// An option of `s` begins at `i`: the first byte, or the byte after a `,`.
spec fn option_start(s: Seq<u8>, i: int) -> bool {
    0 <= i < s.len() && (i == 0 || s[i - 1] == 0x2cu8)
}

/// The bytes of `s` from `i` begin with `w`.
spec fn word_at(s: Seq<u8>, i: int, w: Seq<u8>) -> bool {
    0 <= i && i + w.len() <= s.len() && s.subrange(i, i + w.len()) =~= w
}

spec fn context_word() -> Seq<u8> { seq![b'c', b'o', b'n', b't', b'e', b'x', b't', b'='] }
spec fn fscontext_word() -> Seq<u8> { seq![b'f', b's', b'c', b'o', b'n', b't', b'e', b'x', b't', b'='] }
spec fn defcontext_word() -> Seq<u8> { seq![b'd', b'e', b'f', b'c', b'o', b'n', b't', b'e', b'x', b't', b'='] }
spec fn rootcontext_word() -> Seq<u8> { seq![b'r', b'o', b'o', b't', b'c', b'o', b'n', b't', b'e', b'x', b't', b'='] }

/// One of the four SELinux context options begins at `i`.
spec fn context_at(s: Seq<u8>, i: int) -> bool {
    word_at(s, i, context_word()) || word_at(s, i, fscontext_word()) || word_at(s, i, defcontext_word())
        || word_at(s, i, rootcontext_word())
}

/// The options carry an explicit context.
spec fn has_context(s: Seq<u8>) -> bool {
    exists|i: int| #[trigger] option_start(s, i) && context_at(s, i)
}

fn has_context_option(opts: &[u8]) -> (result: bool)
    ensures
        result == has_context(opts@),
        opts@.len() == 0 ==> !result,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let empty: [u8; 0] = [];
    let r = has_context_option(empty.as_slice());
    assert(!r);
    // rw,context="x"
    let after_comma: [u8; 14] = [b'r', b'w', b',', b'c', b'o', b'n', b't', b'e', b'x', b't', b'=', b'"', b'x', b'"'];
    let r = has_context_option(after_comma.as_slice());
    assert(after_comma@.subrange(3, 11) =~= context_word());
    assert(option_start(after_comma@, 3) && context_at(after_comma@, 3));
    assert(r);
    // fscontext=a
    let first: [u8; 11] = [b'f', b's', b'c', b'o', b'n', b't', b'e', b'x', b't', b'=', b'a'];
    let r = has_context_option(first.as_slice());
    assert(first@.subrange(0, 10) =~= fscontext_word());
    assert(option_start(first@, 0) && context_at(first@, 0));
    assert(r);
    // ,rootcontext=
    let last: [u8; 13] = [b',', b'r', b'o', b'o', b't', b'c', b'o', b'n', b't', b'e', b'x', b't', b'='];
    let r = has_context_option(last.as_slice());
    assert(last@.subrange(1, 13) =~= rootcontext_word());
    assert(option_start(last@, 1) && context_at(last@, 1));
    assert(r);
    // a,defcontext=
    let def: [u8; 13] = [b'a', b',', b'd', b'e', b'f', b'c', b'o', b'n', b't', b'e', b'x', b't', b'='];
    let r = has_context_option(def.as_slice());
    assert(def@.subrange(2, 13) =~= defcontext_word());
    assert(option_start(def@, 2) && context_at(def@, 2));
    assert(r);
    // xcontext=a: the word inside an option is not an option.
    let inside: [u8; 10] = [b'x', b'c', b'o', b'n', b't', b'e', b'x', b't', b'=', b'a'];
    let r = has_context_option(inside.as_slice());
    assert(!r);
    // context, without its '='.
    let short: [u8; 7] = [b'c', b'o', b'n', b't', b'e', b'x', b't'];
    let r = has_context_option(short.as_slice());
    assert(!r);
}

}
