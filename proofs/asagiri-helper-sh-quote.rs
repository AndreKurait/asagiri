use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// What one character of the input becomes inside the quotes: a quote is
// written as close quote, backslash, quote, open quote; anything else as is.
spec fn piece(c: char) -> Seq<char> {
    if c == '\'' { seq!['\'', '\\', '\'', '\''] } else { seq![c] }
}

// The quoted text of `s`, without the outer quotes.
spec fn escaped(s: Seq<char>) -> Seq<char>
    decreases s.len(),
{
    if s.len() == 0 { Seq::empty() } else { escaped(s.drop_last()) + piece(s.last()) }
}

// How a POSIX shell reads a word made only of single-quoted runs and
// backslash escapes (no unquoted character of any other kind, so no
// expansion, globbing, field splitting or command separator), from outside
// a quote: the word's value, or None if the text is anything else.
spec fn read_unquoted(t: Seq<char>) -> Option<Seq<char>>
    decreases t.len(), 1int,
{
    if t.len() == 0 {
        Some(Seq::empty())
    } else if t[0] == '\'' {
        read_quoted(t.drop_first())
    } else if t[0] == '\\' && t.len() >= 2 && t[1] != '\n' {
        match read_unquoted(t.subrange(2, t.len() as int)) {
            Some(v) => Some(seq![t[1]] + v),
            None => None,
        }
    } else {
        None
    }
}

// The same, inside single quotes: everything up to the next quote is literal.
spec fn read_quoted(t: Seq<char>) -> Option<Seq<char>>
    decreases t.len(), 0int,
{
    if t.len() == 0 {
        None
    } else if t[0] == '\'' {
        read_unquoted(t.drop_first())
    } else {
        match read_quoted(t.drop_first()) {
            Some(v) => Some(seq![t[0]] + v),
            None => None,
        }
    }
}

// The word a shell reads from `t`: a nonempty text it reads completely.
spec fn shell_word(t: Seq<char>) -> Option<Seq<char>> {
    if t.len() == 0 { None } else { read_unquoted(t) }
}

// Reading the quoted form of `s` inside a quote gives `s`, then whatever
// the rest gives.
proof fn lemma_read_escaped(s: Seq<char>, rest: Seq<char>)
    ensures
        read_quoted(escaped(s) + rest) == match read_quoted(rest) {
            Some(v) => Some(s + v),
            None => None::<Seq<char>>,
        },
    decreases s.len(),
{
    if s.len() == 0 {
        assert(escaped(s) + rest =~= rest);
        match read_quoted(rest) {
            Some(v) => assert(s + v =~= v),
            None => {},
        }
    } else {
        let init = s.drop_last();
        let c = s.last();
        let tail = piece(c) + rest;
        lemma_read_escaped(init, tail);
        assert(escaped(s) + rest =~= escaped(init) + tail);
        if c == '\'' {
            let t2 = seq!['\\', '\'', '\''] + rest;
            let t3 = seq!['\''] + rest;
            assert(tail.drop_first() =~= t2);
            assert(t2.subrange(2, t2.len() as int) =~= t3);
            assert(t3.drop_first() =~= rest);
            assert(read_unquoted(t3) == read_quoted(rest));
            assert(read_unquoted(t2) == match read_quoted(rest) {
                Some(v) => Some(seq!['\''] + v),
                None => None::<Seq<char>>,
            });
            assert(read_quoted(tail) == read_unquoted(t2));
        } else {
            assert(tail.drop_first() =~= rest);
            assert(read_quoted(tail) == match read_quoted(rest) {
                Some(v) => Some(seq![c] + v),
                None => None::<Seq<char>>,
            });
        }
        match read_quoted(rest) {
            Some(v) => {
                assert(init + (seq![c] + v) =~= s + v);
            },
            None => {},
        }
    }
}

fn sh_quote(s: &str) -> (result: String)
    ensures
        result@ == seq!['\''] + escaped(s@) + seq!['\''],
        shell_word(result@) == Some(s@),
{
/* EXECUTABLE_BODY */
}

fn main() {
    let plain = sh_quote("/Library/LaunchDaemons/dev.asagiri.usb.plist");
    proof { reveal_strlit("/Library/LaunchDaemons/dev.asagiri.usb.plist"); }
    assert(shell_word(plain@) == Some("/Library/LaunchDaemons/dev.asagiri.usb.plist"@));
    let empty = sh_quote("");
    proof { reveal_strlit(""); }
    assert(empty@ == seq!['\'', '\'']);
    let quote = sh_quote("'");
    proof {
        reveal_strlit("'");
        assert("'"@ =~= seq!['\'']);
        assert(seq!['\''].drop_last() =~= Seq::<char>::empty());
        assert(seq!['\''].last() == '\'');
        assert(escaped(Seq::<char>::empty()) =~= Seq::<char>::empty());
    }
    assert(escaped(seq!['\'']) =~= seq!['\'', '\\', '\'', '\'']);
    assert(quote@ =~= seq!['\'', '\'', '\\', '\'', '\'', '\'']);
    let name = sh_quote("o'neil");
    proof { reveal_strlit("o'neil"); }
    assert(shell_word(name@) == Some("o'neil"@));
}

}
