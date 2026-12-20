use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

/// One byte in ASCII lowercase: A to Z become a to z, every other byte stays.
spec fn lower_byte(b: u8) -> u8 {
    if 65 <= b <= 90 { (b + 32) as u8 } else { b }
}

/// `word` is `w` in any ASCII case.
spec fn is_word(word: Seq<u8>, w: Seq<u8>) -> bool {
    word.len() == w.len() && forall|i: int| #![trigger word[i]] 0 <= i < w.len() ==> lower_byte(word[i]) == w[i]
}

spec fn true_word(word: Seq<u8>) -> bool {
    is_word(word, seq![b'1']) || is_word(word, seq![b'o', b'n'])
        || is_word(word, seq![b't', b'r', b'u', b'e']) || is_word(word, seq![b'y', b'e', b's'])
}

spec fn false_word(word: Seq<u8>) -> bool {
    is_word(word, seq![b'0']) || is_word(word, seq![b'o', b'f', b'f'])
        || is_word(word, seq![b'f', b'a', b'l', b's', b'e']) || is_word(word, seq![b'n', b'o'])
}

fn parse_bool_word(word: &[u8]) -> (result: Option<bool>)
    ensures
        true_word(word@) ==> result == Some(true),
        false_word(word@) ==> result == Some(false),
        !true_word(word@) && !false_word(word@) ==> result == None::<bool>,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let one = parse_bool_word(&[b'1']);
    assert(one == Some(true));
    let upper_on = parse_bool_word(&[b'O', b'N']);
    assert(upper_on == Some(true));
    let mixed_true = parse_bool_word(&[b'T', b'r', b'U', b'e']);
    assert(mixed_true == Some(true));
    let yes = parse_bool_word(&[b'y', b'e', b's']);
    assert(yes == Some(true));
    let zero = parse_bool_word(&[b'0']);
    assert(zero == Some(false));
    let off = parse_bool_word(&[b'O', b'F', b'F']);
    assert(off == Some(false));
    let upper_false = parse_bool_word(&[b'F', b'A', b'L', b'S', b'E']);
    assert(upper_false == Some(false));
    let no = parse_bool_word(&[b'n', b'o']);
    assert(no == Some(false));
    let empty = parse_bool_word(&[]);
    assert(empty == None::<bool>);
    let two = parse_bool_word(&[b'2']);
    assert(two == None::<bool>);
    let one_nul = parse_bool_word(&[b'1', 0]);
    assert(one_nul == None::<bool>);
    let falsey = parse_bool_word(&[b'f', b'a', b'l', b's', b'e', b'y']);
    assert(falsey == None::<bool>);
    let at_sign = parse_bool_word(&[b'@', b'N']);
    assert(at_sign == None::<bool>);
}

}
