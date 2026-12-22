// The runner inserts the production body of crates/asagiri/src/setup/regex_escape.rs,
// adding only the loop invariant and proof steps from asagiri-setup-regex-escape-loop.txt
// and asagiri-setup-regex-escape-end.txt.
use vstd::prelude::*;
use vstd::std_specs::iter::IteratorSpec;

verus! {

/// The characters with a meaning in a POSIX extended regular expression.
spec fn meta(c: char) -> bool {
    c == '\\' || c == '.' || c == '^' || c == '$' || c == '|' || c == '?' || c == '*' || c == '+'
        || c == '(' || c == ')' || c == '[' || c == ']' || c == '{' || c == '}'
}

/// What one input character becomes.
spec fn esc1(c: char) -> Seq<char> {
    if meta(c) { seq!['\\', c] } else { seq![c] }
}

spec fn esc(s: Seq<char>) -> Seq<char>
    decreases s.len()
{
    if s.len() == 0 { Seq::empty() } else { esc(s.drop_last()) + esc1(s.last()) }
}

/// Reading an ERE that consists only of literal atoms: an ordinary character
/// stands for itself, a backslash before a special character stands for that
/// character, and anything else (an unescaped operator, a backslash before an
/// ordinary character or at the end) is not a plain literal: None.
spec fn literal(w: Seq<char>) -> Option<Seq<char>>
    decreases w.len()
{
    if w.len() == 0 {
        Some(Seq::empty())
    } else if w[0] == '\\' {
        if w.len() >= 2 && meta(w[1]) {
            match literal(w.subrange(2, w.len() as int)) {
                Some(r) => Some(seq![w[1]] + r),
                None => None,
            }
        } else {
            None
        }
    } else if meta(w[0]) {
        None
    } else {
        match literal(w.drop_first()) {
            Some(r) => Some(seq![w[0]] + r),
            None => None,
        }
    }
}

proof fn lemma_esc_append(a: Seq<char>, b: Seq<char>)
    ensures esc(a + b) == esc(a) + esc(b),
    decreases b.len(),
{
    if b.len() == 0 {
        assert(a + b =~= a);
        assert(esc(a) + esc(b) =~= esc(a));
    } else {
        lemma_esc_append(a, b.drop_last());
        assert((a + b).drop_last() =~= a + b.drop_last());
        assert((a + b).last() == b.last());
        assert(esc(a + b) =~= esc(a) + esc(b));
    }
}

/// The escaped text reads back as exactly the input.
proof fn lemma_literal(s: Seq<char>)
    ensures literal(esc(s)) == Some(s),
    decreases s.len(),
{
    if s.len() == 0 {
        assert(esc(s) =~= Seq::<char>::empty());
    } else {
        let c = s[0];
        let rest = s.drop_first();
        assert(s =~= seq![c] + rest);
        lemma_esc_append(seq![c], rest);
        assert(seq![c].drop_last() =~= Seq::<char>::empty());
        assert(esc(Seq::<char>::empty()) + esc1(c) =~= esc1(c));
        assert(esc(seq![c]) =~= esc1(c));
        lemma_literal(rest);
        let w = esc1(c) + esc(rest);
        if meta(c) {
            assert(w.subrange(2, w.len() as int) =~= esc(rest));
        } else {
            assert(w.drop_first() =~= esc(rest));
        }
        assert(seq![c] + rest =~= s);
    }
}

proof fn lemma_esc_len(s: Seq<char>)
    ensures esc(s).len() >= s.len(),
    decreases s.len(),
{
    if s.len() > 0 {
        lemma_esc_len(s.drop_last());
    }
}

fn regex_escape(s: &str) -> (result: String)
    ensures
        result@ == esc(s@),
        literal(result@) == Some(s@),
        result@.len() >= s@.len(),
{
/* EXECUTABLE_BODY */
}

fn main() {
    let empty = regex_escape("");
    proof { reveal_strlit(""); }
    assert(empty@ =~= Seq::<char>::empty());

    let plain = regex_escape("/a b");
    proof { reveal_strlit("/a b"); reveal_with_fuel(esc, 5); }
    assert(plain@ =~= seq!['/', 'a', ' ', 'b']);

    let dots = regex_escape("a.b\\");
    proof { reveal_strlit("a.b\\"); reveal_with_fuel(esc, 5); }
    assert(dots@ =~= seq!['a', '\\', '.', 'b', '\\', '\\']);

    let all = regex_escape("^$|?*+()[]{}");
    proof { reveal_strlit("^$|?*+()[]{}"); reveal_with_fuel(esc, 13); }
    assert(all@.len() == 24);
    assert(all@[0] == '\\' && all@[1] == '^' && all@[22] == '\\' && all@[23] == '}');
}

}
