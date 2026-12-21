use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// The length of the Unicode whitespace character (other than a newline) that
// starts at `i`, or 0: U+0009, U+000B to U+000D, U+0020, U+0085, U+00A0,
// U+1680, U+2000 to U+200A, U+2028, U+2029, U+202F, U+205F, U+3000 in UTF-8.
// Opaque: revealed only where a byte is classified, so that the loop over the
// words does not unfold it at every position it mentions.
#[verifier::opaque]
spec fn space_len(s: Seq<u8>, i: int) -> int {
    if i < 0 || i >= s.len() {
        0
    } else if s[i] == 0x09 || s[i] == 0x0b || s[i] == 0x0c || s[i] == 0x0d || s[i] == 0x20 {
        1
    } else if s[i] == 0xc2 && i + 1 < s.len() && (s[i + 1] == 0x85 || s[i + 1] == 0xa0) {
        2
    } else if s[i] == 0xe1 && i + 2 < s.len() && s[i + 1] == 0x9a && s[i + 2] == 0x80 {
        3
    } else if s[i] == 0xe2 && i + 2 < s.len() && ((s[i + 1] == 0x80 && ((0x80 <= s[i + 2] && s[i + 2] <= 0x8a)
        || s[i + 2] == 0xa8 || s[i + 2] == 0xa9 || s[i + 2] == 0xaf)) || (s[i + 1] == 0x81 && s[i + 2] == 0x9f)) {
        3
    } else if s[i] == 0xe3 && i + 2 < s.len() && s[i + 1] == 0x80 && s[i + 2] == 0x80 {
        3
    } else {
        0
    }
}

// Byte `k` is the second or third byte of a whitespace character.
spec fn inside(s: Seq<u8>, k: int) -> bool {
    (k >= 1 && space_len(s, k - 1) >= 2) || (k >= 2 && space_len(s, k - 2) == 3)
}

// Byte `k` belongs to a word: not a newline and not part of whitespace.
spec fn word_byte(s: Seq<u8>, k: int) -> bool {
    0 <= k < s.len() && s[k] != b'\n' && space_len(s, k) == 0 && !inside(s, k)
}

// The words of `s[a..i]`: its maximal runs of word bytes, in order.
// Opaque: the loop over a line uses it through lemma_word_step and
// lemma_skip_space, one byte at a time.
#[verifier::opaque]
spec fn split_words(s: Seq<u8>, a: int, i: int) -> Seq<Seq<u8>>
    decreases i - a,
{
    if i <= a {
        Seq::empty()
    } else {
        let w = split_words(s, a, i - 1);
        if !word_byte(s, i - 1) {
            w
        } else if i - 1 == a || !word_byte(s, i - 2) {
            w.push(seq![s[i - 1]])
        } else {
            w.update(w.len() - 1, w.last().push(s[i - 1]))
        }
    }
}

// The end of the line starting at `i`: the next newline, or the end of `s`.
spec fn line_end(s: Seq<u8>, i: int) -> int
    decreases s.len() - i,
{
    if i < 0 || i >= s.len() { s.len() as int } else if s[i] == b'\n' { i } else { line_end(s, i + 1) }
}

spec fn has_value(w: Seq<Seq<u8>>) -> bool {
    w.len() >= 2 && w[1].len() == 1 && (w[1][0] == b'0' || w[1][0] == b'1')
}

// The answer for `key` from the lines starting at `a` on, with `found` the
// value of an earlier line of the key.
spec fn decide(s: Seq<u8>, key: Seq<u8>, a: int, found: Option<bool>) -> Result<bool, EventError>
    decreases s.len() - a,
{
    if a < 0 || a >= s.len() {
        match found {
            Some(v) => Ok(v),
            None => Err(EventError::Missing),
        }
    } else {
        let e = line_end(s, a);
        let w = split_words(s, a, e);
        let next = if e < s.len() { e + 1 } else { e };
        if e < a || e > s.len() {
            // (`line_end` is never before `a` or past the end; the guard states it for termination.)
            Err(EventError::Missing)
        } else if w.len() >= 1 && w[0] == key {
            if !has_value(w) {
                Err(EventError::Invalid)
            } else if found.is_some() || w.len() > 2 {
                Err(EventError::Ambiguous)
            } else {
                decide(s, key, next, Some(w[1][0] == b'1'))
            }
        } else {
            decide(s, key, next, found)
        }
    }
}

proof fn lemma_line_end(s: Seq<u8>, i: int, e: int)
    requires
        0 <= i <= e <= s.len(),
        forall|k: int| i <= k < e ==> #[trigger] s[k] != b'\n',
        e == s.len() || s[e] == b'\n',
    ensures
        line_end(s, i) == e,
    decreases e - i,
{
    if i < e {
        lemma_line_end(s, i + 1, e);
    }
}

proof fn lemma_words_len(s: Seq<u8>, a: int, i: int)
    ensures
        split_words(s, a, i).len() <= if i > a { i - a } else { 0 },
        forall|j: int| 0 <= j < split_words(s, a, i).len() ==> #[trigger] split_words(s, a, i)[j].len() <= if i > a { i - a } else { 0 },
        (i > a && word_byte(s, i - 1)) ==> split_words(s, a, i).len() >= 1,
    decreases i - a,
{
    reveal(split_words);
    if i > a {
        lemma_words_len(s, a, i - 1);
    }
}

// One more word byte: it starts a word after a non-word byte (or at `a`),
// and extends the last word otherwise. Stated for the first two words, the
// ones the loop keeps.
proof fn lemma_word_step(s: Seq<u8>, a: int, i: int)
    requires
        a <= i,
        word_byte(s, i),
    ensures ({
        let w = split_words(s, a, i);
        let next = split_words(s, a, i + 1);
        let more = i > a && word_byte(s, i - 1);
        &&& next.len() == if more { w.len() } else { w.len() + 1 }
        &&& next.len() >= 1 ==> next[0] == if more && w.len() == 1 { w[0].push(s[i]) } else if !more && w.len() == 0 { seq![s[i]] } else { w[0] }
        &&& next.len() >= 2 ==> next[1] == if more && w.len() == 2 { w[1].push(s[i]) } else if !more && w.len() == 1 { seq![s[i]] } else { w[1] }
    }),
{
    reveal(split_words);
    lemma_words_len(s, a, i);
}

proof fn lemma_skip_space(s: Seq<u8>, a: int, i: int)
    requires
        a <= i,
        space_len(s, i) > 0,
    ensures
        split_words(s, a, i + space_len(s, i)) == split_words(s, a, i),
        !inside(s, i + space_len(s, i)),
        i + space_len(s, i) <= s.len(),
        space_len(s, i) >= 2 ==> s[i + 1] != b'\n',
        space_len(s, i) == 3 ==> s[i + 2] != b'\n',
{
    reveal(space_len);
    reveal(split_words);
    assert(split_words(s, a, i + 1) == split_words(s, a, i));
    if space_len(s, i) >= 2 {
        assert(inside(s, i + 1));
        assert(split_words(s, a, i + 2) == split_words(s, a, i + 1));
    }
    if space_len(s, i) == 3 {
        assert(inside(s, i + 2));
        assert(split_words(s, a, i + 3) == split_words(s, a, i + 2));
    }
}

// No whitespace character runs into the start of a line.
proof fn lemma_line_start(s: Seq<u8>, i: int)
    requires
        0 <= i <= s.len(),
        i == 0 || s[i - 1] == b'\n',
    ensures
        !inside(s, i),
        split_words(s, i, i).len() == 0,
{
    reveal(space_len);
    reveal(split_words);
}

fn event_value(text: &[u8], key: &[u8]) -> (result: Result<bool, EventError>)
    ensures
        result == decide(text@, key@, 0, None),
{
/* EXECUTABLE_BODY */
}

fn main() {
    let text0: [u8; 8] = [b'p', b' ', b'0', b'\n', b'f', b' ', b'1', b'\n'];
    let key0: [u8; 1] = [b'p'];
    let r0 = event_value(&text0, &key0);
    assert(text0@ =~= seq![b'p', b' ', b'0', b'\n', b'f', b' ', b'1', b'\n']);
    assert(key0@ =~= seq![b'p']);
    assert(decide(seq![b'p', b' ', b'0', b'\n', b'f', b' ', b'1', b'\n'], seq![b'p'], 0, None) == Ok::<bool, EventError>(false)) by (compute);
    assert(r0 == Ok::<bool, EventError>(false));
    let text1: [u8; 8] = [b'p', b' ', b'0', b'\n', b'f', b' ', b'1', b'\n'];
    let key1: [u8; 1] = [b'f'];
    let r1 = event_value(&text1, &key1);
    assert(text1@ =~= seq![b'p', b' ', b'0', b'\n', b'f', b' ', b'1', b'\n']);
    assert(key1@ =~= seq![b'f']);
    assert(decide(seq![b'p', b' ', b'0', b'\n', b'f', b' ', b'1', b'\n'], seq![b'f'], 0, None) == Ok::<bool, EventError>(true)) by (compute);
    assert(r1 == Ok::<bool, EventError>(true));
    let text2: [u8; 4] = [b'p', b' ', b'2', b'\n'];
    let key2: [u8; 1] = [b'p'];
    let r2 = event_value(&text2, &key2);
    assert(text2@ =~= seq![b'p', b' ', b'2', b'\n']);
    assert(key2@ =~= seq![b'p']);
    assert(decide(seq![b'p', b' ', b'2', b'\n'], seq![b'p'], 0, None) == Err::<bool, EventError>(EventError::Invalid)) by (compute);
    assert(r2 == Err::<bool, EventError>(EventError::Invalid));
    let text3: [u8; 2] = [b'p', b'\n'];
    let key3: [u8; 1] = [b'p'];
    let r3 = event_value(&text3, &key3);
    assert(text3@ =~= seq![b'p', b'\n']);
    assert(key3@ =~= seq![b'p']);
    assert(decide(seq![b'p', b'\n'], seq![b'p'], 0, None) == Err::<bool, EventError>(EventError::Invalid)) by (compute);
    assert(r3 == Err::<bool, EventError>(EventError::Invalid));
    let text4: [u8; 6] = [b'p', b' ', b'1', b' ', b'x', b'\n'];
    let key4: [u8; 1] = [b'p'];
    let r4 = event_value(&text4, &key4);
    assert(text4@ =~= seq![b'p', b' ', b'1', b' ', b'x', b'\n']);
    assert(key4@ =~= seq![b'p']);
    assert(decide(seq![b'p', b' ', b'1', b' ', b'x', b'\n'], seq![b'p'], 0, None) == Err::<bool, EventError>(EventError::Ambiguous)) by (compute);
    assert(r4 == Err::<bool, EventError>(EventError::Ambiguous));
    let text5: [u8; 7] = [b'p', b' ', b'0', b'\n', b'p', b' ', b'1'];
    let key5: [u8; 1] = [b'p'];
    let r5 = event_value(&text5, &key5);
    assert(text5@ =~= seq![b'p', b' ', b'0', b'\n', b'p', b' ', b'1']);
    assert(key5@ =~= seq![b'p']);
    assert(decide(seq![b'p', b' ', b'0', b'\n', b'p', b' ', b'1'], seq![b'p'], 0, None) == Err::<bool, EventError>(EventError::Ambiguous)) by (compute);
    assert(r5 == Err::<bool, EventError>(EventError::Ambiguous));
    let text6: [u8; 10] = [b'p', b'p', b' ', b'1', b'\n', b' ', b'p', b'\t', b'1', b' '];
    let key6: [u8; 1] = [b'p'];
    let r6 = event_value(&text6, &key6);
    assert(text6@ =~= seq![b'p', b'p', b' ', b'1', b'\n', b' ', b'p', b'\t', b'1', b' ']);
    assert(key6@ =~= seq![b'p']);
    assert(decide(seq![b'p', b'p', b' ', b'1', b'\n', b' ', b'p', b'\t', b'1', b' '], seq![b'p'], 0, None) == Ok::<bool, EventError>(true)) by (compute);
    assert(r6 == Ok::<bool, EventError>(true));
    let text7: [u8; 4] = [b'f', b' ', b'1', b'\n'];
    let key7: [u8; 1] = [b'p'];
    let r7 = event_value(&text7, &key7);
    assert(text7@ =~= seq![b'f', b' ', b'1', b'\n']);
    assert(key7@ =~= seq![b'p']);
    assert(decide(seq![b'f', b' ', b'1', b'\n'], seq![b'p'], 0, None) == Err::<bool, EventError>(EventError::Missing)) by (compute);
    assert(r7 == Err::<bool, EventError>(EventError::Missing));
    let text8: [u8; 0] = [];
    let key8: [u8; 1] = [b'p'];
    let r8 = event_value(&text8, &key8);
    assert(text8@ =~= Seq::<u8>::empty());
    assert(key8@ =~= seq![b'p']);
    assert(decide(Seq::<u8>::empty(), seq![b'p'], 0, None) == Err::<bool, EventError>(EventError::Missing)) by (compute);
    assert(r8 == Err::<bool, EventError>(EventError::Missing));
    let nbsp: [u8; 4] = [b'p', 0xc2u8, 0xa0u8, b'0'];
    let key_p: [u8; 1] = [b'p'];
    let r = event_value(&nbsp, &key_p);
    assert(nbsp@ =~= seq![b'p', 0xc2u8, 0xa0u8, b'0']);
    assert(key_p@ =~= seq![b'p']);
    assert(decide(seq![b'p', 0xc2u8, 0xa0u8, b'0'], seq![b'p'], 0, None) == Ok::<bool, EventError>(false)) by (compute);
    assert(r == Ok::<bool, EventError>(false));
}

}
