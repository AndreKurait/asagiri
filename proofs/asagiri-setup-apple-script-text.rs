// The runner inserts the production body of crates/asagiri/src/setup/apple_script_text.rs,
// adding only the loop invariants and proof steps from the asagiri-setup-apple-script-text-*.txt files.
use vstd::prelude::*;
use vstd::std_specs::iter::IteratorSpec;

verus! {

/// NUL, CR and LF, which the script refuses.
spec fn control(c: char) -> bool {
    c == '\0' || c == '\r' || c == '\n'
}

/// No character of s is refused.
spec fn plain(s: Seq<char>) -> bool {
    forall|i: int| 0 <= i < s.len() ==> !control(#[trigger] s[i])
}

/// What one character becomes inside the literal.
spec fn esc1(c: char) -> Seq<char> {
    if c == '\\' || c == '"' { seq!['\\', c] } else { seq![c] }
}

/// The text of a literal: `\` as `\\`, `"` as `\"`, everything else unchanged.
spec fn esc(s: Seq<char>) -> Seq<char>
    decreases s.len()
{
    if s.len() == 0 { Seq::empty() } else { esc(s.drop_last()) + esc1(s.last()) }
}

/// AppleScript reading the inside of a string literal: a backslash takes the
/// next character literally and the first unescaped `"` ends it. The result is
/// the literal's value and the text after its closing quote; None when the
/// literal never closes.
spec fn read_literal(w: Seq<char>) -> Option<(Seq<char>, Seq<char>)>
    decreases w.len()
{
    if w.len() == 0 {
        None
    } else if w[0] == '"' {
        Some((Seq::empty(), w.drop_first()))
    } else if w[0] == '\\' {
        if w.len() < 2 {
            None
        } else {
            match read_literal(w.subrange(2, w.len() as int)) {
                Some((v, rest)) => Some((seq![w[1]] + v, rest)),
                None => None,
            }
        }
    } else {
        match read_literal(w.drop_first()) {
            Some((v, rest)) => Some((seq![w[0]] + v, rest)),
            None => None,
        }
    }
}

/// Reading an escaped text gives back the text, then whatever y reads as.
proof fn lemma_read_esc(t: Seq<char>, y: Seq<char>)
    ensures
        read_literal(esc(t) + y) == (match read_literal(y) {
            Some((v, rest)) => Some((t + v, rest)),
            None => None::<(Seq<char>, Seq<char>)>,
        }),
    decreases t.len(),
{
    if t.len() == 0 {
        assert(esc(t) + y =~= y);
        match read_literal(y) { Some((v, rest)) => { assert(t + v =~= v); } None => {} }
    } else {
        let p = t.drop_last();
        let c = t.last();
        let y2 = esc1(c) + y;
        assert(esc(t) + y =~= esc(p) + y2);
        lemma_read_esc(p, y2);
        if c == '\\' || c == '"' {
            assert(y2.subrange(2, y2.len() as int) =~= y);
        } else {
            assert(y2.drop_first() =~= y);
        }
        assert(read_literal(y2) == (match read_literal(y) {
            Some((v, rest)) => Some((seq![c] + v, rest)),
            None => None::<(Seq<char>, Seq<char>)>,
        }));
        match read_literal(y) {
            Some((v, rest)) => { assert(p + (seq![c] + v) =~= t + v); }
            None => {}
        }
    }
}

/// The opening text, up to and including the first literal's opening quote.
spec fn head() -> Seq<char> { "do shell script \""@ }

/// The text between the two literals, starting with the first one's closing quote.
spec fn middle() -> Seq<char> { "\" with prompt \""@ }

/// The closing text, starting with the second literal's closing quote.
spec fn tail() -> Seq<char> { "\" with administrator privileges"@ }

/// The script reads as `do shell script "<command>" with prompt "<why>" with
/// administrator privileges`, each literal's value being exactly the given text.
spec fn reads_as(script: Seq<char>, command: Seq<char>, why: Seq<char>) -> bool {
    let h = head().len();
    &&& script.len() >= h
    &&& script.subrange(0, h as int) == head()
    &&& match read_literal(script.subrange(h as int, script.len() as int)) {
        Some((first, after)) => {
            &&& first == command
            &&& after.len() >= middle().len() - 1
            &&& after.subrange(0, middle().len() - 1) == middle().drop_first()
            &&& match read_literal(after.subrange(middle().len() - 1, after.len() as int)) {
                Some((second, end)) => second == why && end == tail().drop_first(),
                None => false,
            }
        },
        None => false,
    }
}

proof fn lemma_reads_as(command: Seq<char>, why: Seq<char>)
    ensures reads_as(head() + esc(command) + middle() + esc(why) + tail(), command, why),
{
    reveal_strlit("do shell script \"");
    reveal_strlit("\" with prompt \"");
    reveal_strlit("\" with administrator privileges");
    let script = head() + esc(command) + middle() + esc(why) + tail();
    let h = head().len() as int;
    assert(script.subrange(0, h) =~= head());
    let second = esc(why) + tail();
    let after = middle().drop_first() + second;
    assert(script.subrange(h, script.len() as int) =~= esc(command) + (seq!['"'] + after));
    lemma_read_esc(command, seq!['"'] + after);
    assert((seq!['"'] + after).drop_first() =~= after);
    assert(command + Seq::<char>::empty() =~= command);
    let m = middle().len() - 1;
    assert(after.subrange(0, m) =~= middle().drop_first());
    assert(after.subrange(m, after.len() as int) =~= second);
    assert(second =~= esc(why) + (seq!['"'] + tail().drop_first()));
    lemma_read_esc(why, seq!['"'] + tail().drop_first());
    assert((seq!['"'] + tail().drop_first()).drop_first() =~= tail().drop_first());
    assert(why + Seq::<char>::empty() =~= why);
}

fn apple_script_text(command: &str, why: &str) -> (result: Option<String>)
    ensures
        result is Some <==> plain(command@) && plain(why@),
        result matches Some(script) ==> script@ == head() + esc(command@) + middle() + esc(why@) + tail(),
        result matches Some(script) ==> reads_as(script@, command@, why@),
{
/* EXECUTABLE_BODY */
}

fn main() {
    let empty = apple_script_text("", "");
    proof {
        reveal_strlit("");
        reveal_strlit("do shell script \"\" with prompt \"\" with administrator privileges");
        reveal_strlit("do shell script \"");
        reveal_strlit("\" with prompt \"");
        reveal_strlit("\" with administrator privileges");
    }
    assert(empty matches Some(s) && s@ =~= "do shell script \"\" with prompt \"\" with administrator privileges"@);

    let tricky = apple_script_text("\\\"", "a");
    proof { reveal_strlit("\\\""); reveal_strlit("a"); reveal_with_fuel(esc, 3); }
    assert(tricky matches Some(s) && s@.subrange(17, 21) =~= seq!['\\', '\\', '\\', '"']);

    let line = apple_script_text("echo\nboom", "why");
    proof { reveal_strlit("echo\nboom"); reveal_strlit("why"); }
    assert(!plain("echo\nboom"@)) by { assert(control("echo\nboom"@[4])); }
    assert(line is None);

    let nul = apple_script_text("ok", "why\0");
    proof { reveal_strlit("ok"); reveal_strlit("why\0"); }
    assert(!plain("why\0"@)) by { assert(control("why\0"@[3])); }
    assert(nul is None);

    let cr = apple_script_text("\r", "");
    proof { reveal_strlit("\r"); }
    assert(!plain("\r"@)) by { assert(control("\r"@[0])); }
    assert(cr is None);
}

}
