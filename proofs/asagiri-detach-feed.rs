use vstd::prelude::*;

verus! {

/// `p` is a prefix of `s`.
spec fn is_prefix(p: Seq<u8>, s: Seq<u8>) -> bool {
    p.len() <= s.len() && p =~= s.subrange(0, p.len() as int)
}

/// The last `k` bytes of `t`.
spec fn tail(t: Seq<u8>, k: int) -> Seq<u8> {
    t.subrange(t.len() - k, t.len() as int)
}

/// The stream `t` ends with the whole sequence `s`.
spec fn ends_in(t: Seq<u8>, s: Seq<u8>) -> bool {
    s.len() <= t.len() && tail(t, s.len() as int) =~= s
}

/// `p` is the longest end of the stream `t` that is a prefix of `s`: the bytes
/// that may still turn into the sequence, and no more.
#[verifier::opaque]
spec fn longest(t: Seq<u8>, s: Seq<u8>, p: Seq<u8>) -> bool {
    &&& p.len() <= t.len()
    &&& tail(t, p.len() as int) =~= p
    &&& is_prefix(p, s)
    &&& forall|k: int| p.len() < k <= t.len() ==> !is_prefix(#[trigger] tail(t, k), s)
}

/// The stream `held + input[..m]` ends with the sequence for no `m <= n`.
#[verifier::opaque]
spec fn clean(held: Seq<u8>, input: Seq<u8>, s: Seq<u8>, n: int) -> bool {
    forall|m: int| 0 <= m <= n ==> !ends_in(#[trigger] (held + input.subrange(0, m)), s)
}

/// Where in this input the detach sequence was completed: the bytes passed on,
/// then the whole sequence, make up the held bytes and this much of the input.
spec fn detach_point(held: Seq<u8>, s: Seq<u8>, output: Seq<u8>) -> int {
    output.len() + s.len() - held.len()
}

/// Before any input: the held bytes are the longest such end, and the
/// sequence has not been typed.
proof fn lemma_start(held: Seq<u8>, input: Seq<u8>, s: Seq<u8>)
    requires
        is_prefix(held, s),
        held.len() < s.len(),
    ensures
        longest(held + input.subrange(0, 0), s, held),
        clean(held, input, s, 0),
{
    reveal(longest);
    reveal(clean);
    assert(held + input.subrange(0, 0) =~= held);
    assert(tail(held, held.len() as int) =~= held);
}

/// One more byte `b`: no end of `t + [b]` longer than `p + [b]` is a prefix of
/// `s`; with nothing held and `b` not the first key, nothing is.
proof fn lemma_extend(t: Seq<u8>, s: Seq<u8>, p: Seq<u8>, b: u8)
    requires
        longest(t, s, p),
        s.len() > 0,
    ensures
        p.len() + 1 <= t.len() + 1,
        tail(t.push(b), p.len() + 1 as int) =~= p.push(b),
        forall|k: int| p.len() + 1 < k <= t.len() + 1 ==> !is_prefix(#[trigger] tail(t.push(b), k), s),
        p.len() == 0 && s[0] != b ==> longest(t.push(b), s, p) && !ends_in(t.push(b), s),
{
    reveal(longest);
    let u = t.push(b);
    assert(tail(u, p.len() + 1 as int) =~= tail(t, p.len() as int).push(b));
    assert forall|k: int| 1 <= k <= t.len() + 1 && is_prefix(#[trigger] tail(u, k), s) implies k <= p.len() + 1 && (k == 1 ==> s[0] == b) by {
        let x = tail(t, k - 1);
        assert(tail(u, k) =~= x.push(b));
        assert(x =~= tail(u, k).subrange(0, k - 1));
        assert(x =~= s.subrange(0, k - 1));
        assert(is_prefix(x, s));
        if k == 1 {
            assert(tail(u, k) =~= seq![b]);
            assert(tail(u, k)[0] == s[0]);
        }
    }
    if p.len() == 0 && s[0] != b {
        assert(tail(u, 0) =~= p);
        assert(s.subrange(0, 0) =~= p);
        if ends_in(u, s) {
            assert(is_prefix(tail(u, s.len() as int), s));
        }
    }
}

/// When the held bytes stop shrinking they are the longest end; held bytes
/// shorter than the sequence mean the stream does not end with it.
proof fn lemma_settled(t: Seq<u8>, s: Seq<u8>, p: Seq<u8>)
    requires
        p.len() <= t.len(),
        tail(t, p.len() as int) =~= p,
        is_prefix(p, s),
        forall|k: int| p.len() < k <= t.len() ==> !is_prefix(#[trigger] tail(t, k), s),
    ensures
        longest(t, s, p),
        p.len() < s.len() ==> !ends_in(t, s),
        p.len() >= s.len() ==> p =~= s,
{
    reveal(longest);
    if p.len() < s.len() && ends_in(t, s) {
        assert(is_prefix(tail(t, s.len() as int), s));
    }
}

/// The sequence-free stretch grows by one when the next stream does not end
/// with the sequence.
proof fn lemma_clean_step(held: Seq<u8>, input: Seq<u8>, s: Seq<u8>, n: int)
    requires
        0 <= n,
        clean(held, input, s, n),
    ensures
        !ends_in(held + input.subrange(0, n + 1), s) ==> clean(held, input, s, n + 1),
{
    reveal(clean);
}

fn feed(sequence: &[u8], pending: &mut Vec<u8>, input: &[u8]) -> (result: (Vec<u8>, bool))
    requires
        sequence@.len() > 0 ==> is_prefix(old(pending)@, sequence@) && old(pending)@.len() < sequence@.len(),
    ensures
        sequence@.len() == 0 ==> result.0@ == input@ && !result.1 && final(pending)@ == old(pending)@,
        sequence@.len() > 0 && !result.1 ==> result.0@ + final(pending)@ == old(pending)@ + input@,
        sequence@.len() > 0 && !result.1 ==> longest(old(pending)@ + input@, sequence@, final(pending)@),
        sequence@.len() > 0 && !result.1 ==> final(pending)@.len() < sequence@.len(),
        sequence@.len() > 0 && !result.1 ==> clean(old(pending)@, input@, sequence@, input@.len() as int),
        sequence@.len() > 0 && result.1 ==> final(pending)@.len() == 0,
        sequence@.len() > 0 && result.1 ==> 1 <= detach_point(old(pending)@, sequence@, result.0@) <= input@.len(),
        sequence@.len() > 0 && result.1 ==> result.0@ + sequence@ == old(pending)@ + input@.subrange(0, detach_point(old(pending)@, sequence@, result.0@)),
        sequence@.len() > 0 && result.1 ==> clean(old(pending)@, input@, sequence@, detach_point(old(pending)@, sequence@, result.0@) - 1),
{
/* EXECUTABLE_BODY */
}

// The witnesses get a prover of their own: checked after a rejected body in the same solver,
// they ran out of its resource limit at 30% of the default budget on x86-64 Linux.
#[verifier::spinoff_prover]
fn main() {
    // An empty sequence passes the input through and never detaches.
    let none: [u8; 0] = [];
    let mut pending: Vec<u8> = Vec::new();
    let input: [u8; 2] = [16, 17];
    let r = feed(&none, &mut pending, &input);
    assert(r.0@ == input@ && !r.1);
    // ctrl-p, ctrl-q split between two frames: the first byte waits, the second detaches.
    let keys: [u8; 2] = [16, 17];
    let mut pending: Vec<u8> = Vec::new();
    let first: [u8; 1] = [16];
    let ghost before = pending@;
    let r = feed(&keys, &mut pending, &first);
    assert(!r.1);
    proof {
        reveal(longest);
    }
    assert(tail(before + first@, 1) =~= seq![16u8]);
    assert(is_prefix(seq![16u8], keys@));
    assert(pending@.len() == 1);
    assert(r.0@.len() == 0);
    assert(pending@ =~= seq![16u8]) by {
        assert((r.0@ + pending@) =~= pending@);
    }
    let second: [u8; 1] = [17];
    let ghost before = pending@;
    let r = feed(&keys, &mut pending, &second);
    assert(ends_in(before + second@.subrange(0, 1), keys@)) by {
        assert(before + second@.subrange(0, 1) =~= keys@);
        assert(tail(keys@, 2) =~= keys@);
    }
    assert(r.1) by {
        reveal(clean);
    }
    assert(r.0@.len() == 0);
}

}
