use vstd::prelude::*;
use vstd::std_specs::iter::IteratorSpec;

verus! {

// The text between the outer quotes: every character as it is, except a
// single quote, which becomes '\'' (end quote, escaped quote, quote again).
spec fn body(s: Seq<char>) -> Seq<char>
    decreases s.len(),
{
    if s.len() == 0 {
        Seq::<char>::empty()
    } else {
        body(s.drop_last()) + piece(s.last())
    }
}

spec fn piece(c: char) -> Seq<char> {
    if c == '\'' { seq!['\'', '\\', '\'', '\''] } else { seq![c] }
}

// Reading a sh word back: inside single quotes every character is literal up
// to the next quote; outside them a backslash takes the next character
// literally and a quote opens the quotes again. `inside` says whether the
// reader is between quotes. None: not a single word of this form.
spec fn read(t: Seq<char>, inside: bool) -> Option<Seq<char>>
    decreases t.len(),
{
    if t.len() == 0 {
        if inside { None } else { Some(Seq::<char>::empty()) }
    } else if inside {
        if t[0] == '\'' {
            read(t.drop_first(), false)
        } else {
            match read(t.drop_first(), true) {
                Some(rest) => Some(seq![t[0]] + rest),
                None => None,
            }
        }
    } else if t[0] == '\'' {
        read(t.drop_first(), true)
    } else if t[0] == '\\' && t.len() >= 2 {
        match read(t.subrange(2, t.len() as int), false) {
            Some(rest) => Some(seq![t[1]] + rest),
            None => None,
        }
    } else {
        None
    }
}

// One more character read adds exactly its piece.
proof fn lemma_body_step(s: Seq<char>, i: int)
    requires 0 <= i < s.len(),
    ensures
        seq!['\''] + body(s.take(i + 1)) == (seq!['\''] + body(s.take(i))) + piece(s[i]),
        s[i] == '\'' ==> piece(s[i]) == "'\\''"@,
{
    reveal_strlit("'\\''");
    assert(s.take(i + 1).drop_last() =~= s.take(i));
    assert(seq!['\''] + body(s.take(i + 1)) =~= (seq!['\''] + body(s.take(i))) + piece(s[i]));
    assert(seq!['\'', '\\', '\'', '\''] =~= "'\\''"@);
}

// Front-recursive view of body, which matches the reader's direction.
spec fn body_front(s: Seq<char>) -> Seq<char>
    decreases s.len(),
{
    if s.len() == 0 { Seq::<char>::empty() } else { piece(s[0]) + body_front(s.drop_first()) }
}

proof fn lemma_front_snoc(s: Seq<char>, c: char)
    ensures body_front(s.push(c)) == body_front(s) + piece(c),
    decreases s.len(),
{
    let p = s.push(c);
    if s.len() == 0 {
        assert(p[0] == c);
        assert(p.drop_first() =~= Seq::<char>::empty());
        assert(body_front(p.drop_first()) == Seq::<char>::empty());
        assert(body_front(s) == Seq::<char>::empty());
        assert(body_front(p) =~= piece(c));
    } else {
        assert(p[0] == s[0]);
        assert(s.push(c).drop_first() =~= s.drop_first().push(c));
        lemma_front_snoc(s.drop_first(), c);
        assert(body_front(s.push(c)) =~= piece(s[0]) + (body_front(s.drop_first()) + piece(c)));
    }
}

proof fn lemma_body_is_front(s: Seq<char>)
    ensures body(s) == body_front(s),
    decreases s.len(),
{
    if s.len() > 0 {
        lemma_body_is_front(s.drop_last());
        lemma_front_snoc(s.drop_last(), s.last());
        assert(s.drop_last().push(s.last()) =~= s);
    }
}

// The quoted word reads back as exactly the text that was quoted.
proof fn lemma_reads_back(s: Seq<char>)
    ensures read(seq!['\''] + body(s) + seq!['\''], false) == Some(s),
{
    lemma_body_is_front(s);
    lemma_read_front_rec(s);
    let t = seq!['\''] + body(s) + seq!['\''];
    assert(t.drop_first() =~= body(s) + seq!['\'']);
}

proof fn lemma_read_front_rec(s: Seq<char>)
    ensures read(body_front(s) + seq!['\''], true) == Some(s),
    decreases s.len(),
{
    let t = body_front(s) + seq!['\''];
    if s.len() == 0 {
        assert(body_front(s) == Seq::<char>::empty());
        assert(t =~= seq!['\'']);
        assert(t.drop_first() =~= Seq::<char>::empty());
        assert(s =~= Seq::<char>::empty());
    } else {
        let rest = body_front(s.drop_first()) + seq!['\''];
        lemma_read_front_rec(s.drop_first());
        if s[0] == '\'' {
            let t1 = t.drop_first();
            let t2 = t1.subrange(2, t1.len() as int);
            assert(t =~= seq!['\'', '\\', '\'', '\''] + rest);
            assert(t1 =~= seq!['\\', '\'', '\''] + rest);
            assert(t2 =~= seq!['\''] + rest);
            assert(t2.drop_first() =~= rest);
            assert(read(t2, false) == read(rest, true));
            assert(read(t1, false) == Some(seq![t1[1]] + s.drop_first()));
            assert(read(t, true) == read(t1, false));
            assert(seq![s[0]] + s.drop_first() =~= s);
        } else {
            assert(t =~= seq![s[0]] + rest);
            assert(t.drop_first() =~= rest);
            assert(read(t, true) == Some(seq![s[0]] + s.drop_first()));
            assert(seq![s[0]] + s.drop_first() =~= s);
        }
    }
}

// Quoting text piece by piece gives the same as quoting it whole.
proof fn lemma_body_append(a: Seq<char>, b: Seq<char>)
    ensures body(a + b) == body(a) + body(b),
    decreases b.len(),
{
    if b.len() == 0 {
        assert(a + b =~= a);
        assert(body(a) + body(b) =~= body(a));
    } else {
        assert((a + b).drop_last() =~= a + b.drop_last());
        assert((a + b).last() == b.last());
        lemma_body_append(a, b.drop_last());
        assert(body(a + b) =~= body(a) + body(b));
    }
}

// Text without a single quote is copied unchanged.
proof fn lemma_body_plain(s: Seq<char>)
    requires forall|i: int| 0 <= i < s.len() ==> s[i] != '\'',
    ensures body(s) == s,
    decreases s.len(),
{
    if s.len() > 0 {
        lemma_body_plain(s.drop_last());
        assert(body(s) =~= s);
    }
}

fn sh_quote(s: &str) -> (result: String)
    ensures
        result@ == seq!['\''] + body(s@) + seq!['\''],
{
/* EXECUTABLE_BODY */
}

fn main() {
    let empty = sh_quote("");
    proof {
        reveal_strlit("");
        assert(""@.len() == 0);
    }
    assert(empty@ =~= seq!['\'', '\'']);
    let plain = sh_quote("a b");
    proof {
        reveal_strlit("a b");
        let s = "a b"@;
        assert(s =~= seq!['a', ' ', 'b']);
        assert(s.drop_last() =~= seq!['a', ' ']);
        assert(s.drop_last().drop_last() =~= seq!['a']);
        assert(s.drop_last().drop_last().drop_last() =~= Seq::<char>::empty());
        assert(body(s.drop_last().drop_last().drop_last()) == Seq::<char>::empty());
        assert(s.drop_last().drop_last().last() == 'a');
        assert(body(s.drop_last().drop_last()) =~= seq!['a']);
        assert(body(s.drop_last()) =~= seq!['a', ' ']);
        assert(body(s) =~= seq!['a', ' ', 'b']);
    }
    assert(plain@ =~= seq!['\'', 'a', ' ', 'b', '\'']);
    let one = sh_quote("'");
    proof {
        reveal_strlit("'");
        let s = "'"@;
        assert(s =~= seq!['\'']);
        assert(s.drop_last() =~= Seq::<char>::empty());
        assert(body(s) =~= seq!['\'', '\\', '\'', '\'']);
        lemma_reads_back(s);
    }
    assert(one@ =~= seq!['\'', '\'', '\\', '\'', '\'', '\'']);
    assert(read(one@, false) == Some("'"@));
    let path = sh_quote("C:/Users/O'Neil/x");
    proof {
        reveal_strlit("C:/Users/O'Neil/x");
        reveal_strlit("'C:/Users/O'\\''Neil/x'");
        let s = "C:/Users/O'Neil/x"@;
        let a = s.take(10);
        let b = s.subrange(11, 17);
        assert(s =~= a + seq!['\''] + b);
        lemma_body_plain(a);
        lemma_body_plain(b);
        lemma_body_append(a, seq!['\'']);
        lemma_body_append(a + seq!['\''], b);
        assert(seq!['\''].drop_last() =~= Seq::<char>::empty());
        assert(body(seq!['\'']) =~= seq!['\'', '\\', '\'', '\'']);
    }
    assert(path@ =~= "'C:/Users/O'\\''Neil/x'"@);
}

}
