// The runner inserts the production body of crates/asagiri/src/setup/agent_plist_text.rs,
// adding only the loop invariant and proof steps from asagiri-setup-agent-plist-text-loop.txt
// and asagiri-setup-agent-plist-text-end.txt.
use vstd::prelude::*;
use vstd::std_specs::iter::IteratorSpec;

verus! {

spec fn amp() -> Seq<char> { seq!['&', 'a', 'm', 'p', ';'] }
spec fn lt() -> Seq<char> { seq!['&', 'l', 't', ';'] }

/// What one input character becomes.
spec fn esc1(c: char) -> Seq<char> {
    if c == '&' {
        amp()
    } else if c == '<' {
        lt()
    } else {
        seq![c]
    }
}

/// The escaped text: each character replaced by esc1 of it, in order.
spec fn esc(s: Seq<char>) -> Seq<char>
    decreases s.len()
{
    if s.len() == 0 { Seq::empty() } else { esc(s.drop_last()) + esc1(s.last()) }
}

spec fn starts(w: Seq<char>, p: Seq<char>) -> bool {
    w.len() >= p.len() && w.subrange(0, p.len() as int) == p
}

/// The XML reading of the escaped text: the two entities back to their characters.
spec fn unesc(w: Seq<char>) -> Seq<char>
    decreases w.len()
{
    if w.len() == 0 {
        Seq::empty()
    } else if starts(w, amp()) {
        seq!['&'] + unesc(w.subrange(5, w.len() as int))
    } else if starts(w, lt()) {
        seq!['<'] + unesc(w.subrange(4, w.len() as int))
    } else {
        seq![w[0]] + unesc(w.drop_first())
    }
}

/// Well-formed element text: a sequence of tokens, each either one of the two
/// entities or a single character that is neither `&` nor `<`. So every `&`
/// begins an entity and no `<` (no tag) occurs.
spec fn wf(w: Seq<char>) -> bool
    decreases w.len()
{
    if w.len() == 0 {
        true
    } else if w[0] == '&' {
        (starts(w, amp()) && wf(w.subrange(5, w.len() as int)))
            || (starts(w, lt()) && wf(w.subrange(4, w.len() as int)))
    } else {
        w[0] != '<' && wf(w.drop_first())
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

proof fn lemma_esc_one(c: char)
    ensures esc(seq![c]) == esc1(c),
{
    assert(seq![c].drop_last() =~= Seq::<char>::empty());
    assert(esc(Seq::<char>::empty()) + esc1(c) =~= esc1(c));
}

/// One escaped character, then y: the reader takes that character first.
proof fn lemma_token(c: char, y: Seq<char>)
    ensures
        unesc(esc1(c) + y) == seq![c] + unesc(y),
        wf(y) ==> wf(esc1(c) + y),
{
    let w = esc1(c) + y;
    let n = esc1(c).len() as int;
    assert(w.subrange(0, n) =~= esc1(c));
    assert(w.subrange(n, w.len() as int) =~= y);
    if c == '&' {
        assert(starts(w, amp()));
    } else if c == '<' {
        assert(!starts(w, amp())) by {
            if starts(w, amp()) { assert(w.subrange(0, 5)[1] == 'a'); assert(w[1] == 'l'); }
        }
        assert(starts(w, lt()));
    } else {
        assert(w[0] == c);
        assert(!starts(w, amp())) by { if starts(w, amp()) { assert(w.subrange(0, 5)[0] == '&'); } }
        assert(!starts(w, lt())) by { if starts(w, lt()) { assert(w.subrange(0, 4)[0] == '&'); } }
        assert(w.drop_first() =~= y);
    }
}

/// Reading the escaped text gives back the input, and the escaped text is well formed.
proof fn lemma_round_trip(s: Seq<char>)
    ensures
        unesc(esc(s)) == s,
        wf(esc(s)),
    decreases s.len(),
{
    if s.len() == 0 {
        assert(esc(s) =~= Seq::<char>::empty());
    } else {
        let rest = s.drop_first();
        assert(s =~= seq![s[0]] + rest);
        lemma_esc_append(seq![s[0]], rest);
        lemma_esc_one(s[0]);
        lemma_round_trip(rest);
        lemma_token(s[0], esc(rest));
        assert(seq![s[0]] + rest =~= s);
    }
}

/// Well-formed text contains no `<`.
proof fn lemma_wf_clean(w: Seq<char>)
    requires wf(w),
    ensures forall|i: int| 0 <= i < w.len() ==> #[trigger] w[i] != '<',
    decreases w.len(),
{
    if w.len() > 0 {
        let k: int = if w[0] != '&' {
            1
        } else if starts(w, amp()) && wf(w.subrange(5, w.len() as int)) {
            5
        } else {
            4
        };
        let rest = w.subrange(k, w.len() as int);
        if k == 1 {
            assert(rest =~= w.drop_first());
        }
        lemma_wf_clean(rest);
        assert forall|i: int| 0 <= i < w.len() implies #[trigger] w[i] != '<' by {
            if i >= k {
                assert(w[i] == rest[i - k]);
            } else if k > 1 {
                assert(w[i] == w.subrange(0, k)[i]);
            }
        }
    }
}

fn agent_plist_text(s: &str) -> (result: String)
    ensures
        result@ == esc(s@),
        unesc(result@) == s@,
        wf(result@),
        forall|i: int| 0 <= i < result@.len() ==> #[trigger] result@[i] != '<',
{
/* EXECUTABLE_BODY */
}

fn main() {
    let empty = agent_plist_text("");
    proof { reveal_strlit(""); }
    assert(empty@ =~= Seq::<char>::empty());

    let plain = agent_plist_text("/a>\"b");
    proof { reveal_strlit("/a>\"b"); reveal_with_fuel(esc, 6); }
    assert(plain@ =~= seq!['/', 'a', '>', '"', 'b']);

    let both = agent_plist_text("&<");
    proof { reveal_strlit("&<"); reveal_with_fuel(esc, 3); }
    assert(both@ =~= seq!['&', 'a', 'm', 'p', ';', '&', 'l', 't', ';']);

    let tag = agent_plist_text("<key>");
    proof { reveal_strlit("<key>"); reveal_with_fuel(esc, 6); }
    assert(tag@ =~= seq!['&', 'l', 't', ';', 'k', 'e', 'y', '>']);

    let entity = agent_plist_text("&lt;");
    proof { reveal_strlit("&lt;"); reveal_with_fuel(esc, 5); }
    assert(entity@ =~= seq!['&', 'a', 'm', 'p', ';', 'l', 't', ';']);
}

}
