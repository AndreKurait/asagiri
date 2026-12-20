// The runner inserts the production body of crates/asagiri/src/setup/sh_quote.rs,
// adding only the loop invariant and proof steps from asagiri-setup-sh-quote-loop.txt
// and asagiri-setup-sh-quote-end.txt.
use vstd::prelude::*;
use vstd::std_specs::iter::IteratorSpec;

verus! {


/// What one input character becomes.
spec fn esc1(c: char) -> Seq<char> {
    if c == '\'' { seq!['\'', '\\', '\'', '\''] } else { seq![c] }
}

/// The text between the outer quotes: each `'` becomes `'\\''`.
spec fn esc(s: Seq<char>) -> Seq<char>
    decreases s.len()
{
    if s.len() == 0 { Seq::empty() } else { esc(s.drop_last()) + esc1(s.last()) }
}

/// POSIX sh reading a word outside quotes: `'` opens a single-quoted part and
/// `\\x` is the character x. Any other unquoted character is outside this model
/// (it could be subject to expansion), so the reading is None.
spec fn read_out(w: Seq<char>) -> Option<Seq<char>>
    decreases w.len(), 1int
{
    if w.len() == 0 {
        Some(Seq::empty())
    } else if w[0] == '\'' {
        read_in(w.drop_first())
    } else if w[0] == '\\' && w.len() >= 2 {
        match read_out(w.subrange(2, w.len() as int)) {
            Some(r) => Some(seq![w[1]] + r),
            None => None,
        }
    } else {
        None
    }
}

/// Inside single quotes every character is literal until the next `'`.
spec fn read_in(w: Seq<char>) -> Option<Seq<char>>
    decreases w.len(), 0int
{
    if w.len() == 0 {
        None
    } else if w[0] == '\'' {
        read_out(w.drop_first())
    } else {
        match read_in(w.drop_first()) {
            Some(r) => Some(seq![w[0]] + r),
            None => None,
        }
    }
}

/// Reading the escaped text inside quotes gives back the text, then continues with y.
proof fn lemma_read_esc(t: Seq<char>, y: Seq<char>)
    ensures read_in(esc(t) + y) == (match read_in(y) { Some(r) => Some(t + r), None => None::<Seq<char>> }),
    decreases t.len(),
{
    if t.len() == 0 {
        assert(esc(t) + y =~= y);
        match read_in(y) { Some(r) => { assert(t + r =~= r); } None => {} }
    } else {
        let p = t.drop_last();
        let c = t.last();
        let y2 = esc1(c) + y;
        assert(esc(t) + y =~= esc(p) + y2);
        lemma_read_esc(p, y2);
        if c == '\'' {
            let w2 = seq!['\\', '\'', '\''] + y;
            let w3 = seq!['\''] + y;
            assert(y2.drop_first() =~= w2);
            assert(w2.subrange(2, w2.len() as int) =~= w3);
            assert(w3.drop_first() =~= y);
            assert(read_in(y2) == read_out(w2));
            assert(read_out(w3) == read_in(y));
            assert(read_out(w2) == (match read_out(w3) { Some(r) => Some(seq!['\''] + r), None => None::<Seq<char>> }));
        } else {
            assert(y2.drop_first() =~= y);
            assert(read_in(y2) == (match read_in(y) { Some(r) => Some(seq![c] + r), None => None::<Seq<char>> }));
        }
        match read_in(y) {
            Some(r) => { assert(p + (seq![c] + r) =~= t + r); }
            None => {}
        }
    }
}

/// The whole quoted word reads back as s.
proof fn lemma_quoted(s: Seq<char>)
    ensures read_out(seq!['\''] + esc(s) + seq!['\'']) == Some(s),
{
    let w = seq!['\''] + esc(s) + seq!['\''];
    assert(w.drop_first() =~= esc(s) + seq!['\'']);
    lemma_read_esc(s, seq!['\'']);
    assert(seq!['\''].drop_first() =~= Seq::<char>::empty());
    assert(read_out(Seq::<char>::empty()) == Some(Seq::<char>::empty()));
    assert(s + Seq::<char>::empty() =~= s);
}

fn sh_quote(s: &str) -> (result: String)
    ensures
        result@ == seq!['\''] + esc(s@) + seq!['\''],
        read_out(result@) == Some(s@),
        !s@.contains('\'') ==> result@ == seq!['\''] + s@ + seq!['\''],
{
/* EXECUTABLE_BODY */
}

proof fn lemma_no_quote(s: Seq<char>)
    requires !s.contains('\''),
    ensures esc(s) == s,
    decreases s.len(),
{
    if s.len() > 0 {
        assert(!s.drop_last().contains('\'')) by {
            if s.drop_last().contains('\'') {
                let i = choose|i: int| 0 <= i < s.drop_last().len() && s.drop_last()[i] == '\'';
                assert(s[i] == '\'');
            }
        }
        lemma_no_quote(s.drop_last());
        assert(s[s.len() - 1] != '\'');
        assert(s.drop_last() + seq![s.last()] =~= s);
    }
}

fn main() {
    let empty = sh_quote("");
    proof { reveal_strlit(""); }
    assert(empty@ =~= seq!['\'', '\'']);

    let plain = sh_quote("/a b");
    proof { reveal_strlit("/a b"); reveal_with_fuel(esc, 5); }
    assert(plain@ =~= seq!['\'', '/', 'a', ' ', 'b', '\'']);

    let quote = sh_quote("'");
    proof { reveal_strlit("'"); reveal_with_fuel(esc, 2); }
    assert(quote@ =~= seq!['\'', '\'', '\\', '\'', '\'', '\'']);

    let inner = sh_quote("o'n");
    proof { reveal_strlit("o'n"); reveal_with_fuel(esc, 4); }
    assert(inner@ =~= seq!['\'', 'o', '\'', '\\', '\'', '\'', 'n', '\'']);
    assert(read_out(inner@) == Some(seq!['o', '\'', 'n']));
}

}
