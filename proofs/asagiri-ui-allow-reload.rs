use vstd::prelude::*;

verus! {

/// A reload at `at` still counts at `now`: not ahead of `now`, and less than `window` old.
spec fn live(at: i128, now: i128, window: i128) -> bool {
    at <= now && now - at < window
}

/// The reload times of `s` that still count, in their order.
spec fn counted(s: Seq<i128>, now: i128, window: i128) -> Seq<i128>
    decreases s.len(),
{
    if s.len() == 0 {
        Seq::<i128>::empty()
    } else if live(s.last(), now, window) {
        counted(s.drop_last(), now, window).push(s.last())
    } else {
        counted(s.drop_last(), now, window)
    }
}

proof fn lemma_counted_shorter(s: Seq<i128>, now: i128, window: i128)
    ensures
        counted(s, now, window).len() <= s.len(),
        forall|i: int| 0 <= i < counted(s, now, window).len() ==> live(#[trigger] counted(s, now, window)[i], now, window),
    decreases s.len(),
{
    if s.len() > 0 {
        lemma_counted_shorter(s.drop_last(), now, window);
    }
}

/// Counting one more time: it is kept exactly when it still counts.
proof fn lemma_counted_push(s: Seq<i128>, x: i128, now: i128, window: i128)
    ensures
        counted(s.push(x), now, window) == if live(x, now, window) { counted(s, now, window).push(x) } else { counted(s, now, window) },
{
    assert(s.push(x).drop_last() =~= s);
}

fn allow_reload(recent: &mut Vec<i128>, now: i128, window: i128, max: usize) -> (result: bool)
    ensures
        counted(old(recent)@, now, window).len() >= max ==> !result && final(recent)@ == counted(old(recent)@, now, window),
        counted(old(recent)@, now, window).len() < max ==> result && final(recent)@ == counted(old(recent)@, now, window).push(now),
        result ==> final(recent)@.len() <= max,
        old(recent)@.len() <= max ==> final(recent)@.len() <= max,
        forall|i: int| 0 <= i < final(recent)@.len() ==> live(#[trigger] final(recent)@[i], now, window) || final(recent)@[i] == now,
        max == 0 ==> !result,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let window: i128 = 60_000_000_000;
    let mut recent: Vec<i128> = Vec::new();
    // Three reloads in 60 s: the fourth, 59 s after the first, is refused.
    proof {
    }
    let r = allow_reload(&mut recent, 1800000000000000000, window, 3);
    assert(r);
    assert(recent@ =~= Seq::<i128>::empty().push(1800000000000000000i128));
    proof {
        lemma_counted_push(Seq::<i128>::empty(), 1800000000000000000i128, 1800000010000000000i128, window);
    }
    let r = allow_reload(&mut recent, 1800000010000000000, window, 3);
    assert(r);
    assert(recent@ =~= Seq::<i128>::empty().push(1800000000000000000i128).push(1800000010000000000i128));
    proof {
        lemma_counted_push(Seq::<i128>::empty(), 1800000000000000000i128, 1800000020000000000i128, window);
        lemma_counted_push(Seq::<i128>::empty().push(1800000000000000000i128), 1800000010000000000i128, 1800000020000000000i128, window);
    }
    let r = allow_reload(&mut recent, 1800000020000000000, window, 3);
    assert(r);
    assert(recent@ =~= Seq::<i128>::empty().push(1800000000000000000i128).push(1800000010000000000i128).push(1800000020000000000i128));
    proof {
        lemma_counted_push(Seq::<i128>::empty(), 1800000000000000000i128, 1800000059000000000i128, window);
        lemma_counted_push(Seq::<i128>::empty().push(1800000000000000000i128), 1800000010000000000i128, 1800000059000000000i128, window);
        lemma_counted_push(Seq::<i128>::empty().push(1800000000000000000i128).push(1800000010000000000i128), 1800000020000000000i128, 1800000059000000000i128, window);
    }
    let r = allow_reload(&mut recent, 1800000059000000000, window, 3);
    assert(!r);
    assert(recent@ =~= Seq::<i128>::empty().push(1800000000000000000i128).push(1800000010000000000i128).push(1800000020000000000i128));
    // Exactly 60 s after the first it no longer counts: one more is allowed, then none.
    proof {
        lemma_counted_push(Seq::<i128>::empty(), 1800000000000000000i128, 1800000060000000000i128, window);
        lemma_counted_push(Seq::<i128>::empty().push(1800000000000000000i128), 1800000010000000000i128, 1800000060000000000i128, window);
        lemma_counted_push(Seq::<i128>::empty().push(1800000000000000000i128).push(1800000010000000000i128), 1800000020000000000i128, 1800000060000000000i128, window);
    }
    let r = allow_reload(&mut recent, 1800000060000000000, window, 3);
    assert(r);
    assert(recent@ =~= Seq::<i128>::empty().push(1800000010000000000i128).push(1800000020000000000i128).push(1800000060000000000i128));
    proof {
        lemma_counted_push(Seq::<i128>::empty(), 1800000010000000000i128, 1800000061000000000i128, window);
        lemma_counted_push(Seq::<i128>::empty().push(1800000010000000000i128), 1800000020000000000i128, 1800000061000000000i128, window);
        lemma_counted_push(Seq::<i128>::empty().push(1800000010000000000i128).push(1800000020000000000i128), 1800000060000000000i128, 1800000061000000000i128, window);
    }
    let r = allow_reload(&mut recent, 1800000061000000000, window, 3);
    assert(!r);
    assert(recent@ =~= Seq::<i128>::empty().push(1800000010000000000i128).push(1800000020000000000i128).push(1800000060000000000i128));
    // Hours later every earlier time has expired.
    proof {
        lemma_counted_push(Seq::<i128>::empty(), 1800000010000000000i128, 1800050400000000000i128, window);
        lemma_counted_push(Seq::<i128>::empty().push(1800000010000000000i128), 1800000020000000000i128, 1800050400000000000i128, window);
        lemma_counted_push(Seq::<i128>::empty().push(1800000010000000000i128).push(1800000020000000000i128), 1800000060000000000i128, 1800050400000000000i128, window);
    }
    let r = allow_reload(&mut recent, 1800050400000000000, window, 3);
    assert(r);
    assert(recent@ =~= Seq::<i128>::empty().push(1800050400000000000i128));
    let mut back: Vec<i128> = Vec::new();
    // A clock that moves back drops the times ahead of it.
    proof {
    }
    let r = allow_reload(&mut back, 1800000000000000000, window, 3);
    assert(r);
    assert(back@ =~= Seq::<i128>::empty().push(1800000000000000000i128));
    proof {
        lemma_counted_push(Seq::<i128>::empty(), 1800000000000000000i128, 1800000001000000000i128, window);
    }
    let r = allow_reload(&mut back, 1800000001000000000, window, 3);
    assert(r);
    assert(back@ =~= Seq::<i128>::empty().push(1800000000000000000i128).push(1800000001000000000i128));
    proof {
        lemma_counted_push(Seq::<i128>::empty(), 1800000000000000000i128, 1800000002000000000i128, window);
        lemma_counted_push(Seq::<i128>::empty().push(1800000000000000000i128), 1800000001000000000i128, 1800000002000000000i128, window);
    }
    let r = allow_reload(&mut back, 1800000002000000000, window, 3);
    assert(r);
    assert(back@ =~= Seq::<i128>::empty().push(1800000000000000000i128).push(1800000001000000000i128).push(1800000002000000000i128));
    proof {
        lemma_counted_push(Seq::<i128>::empty(), 1800000000000000000i128, 1800000003000000000i128, window);
        lemma_counted_push(Seq::<i128>::empty().push(1800000000000000000i128), 1800000001000000000i128, 1800000003000000000i128, window);
        lemma_counted_push(Seq::<i128>::empty().push(1800000000000000000i128).push(1800000001000000000i128), 1800000002000000000i128, 1800000003000000000i128, window);
    }
    let r = allow_reload(&mut back, 1800000003000000000, window, 3);
    assert(!r);
    assert(back@ =~= Seq::<i128>::empty().push(1800000000000000000i128).push(1800000001000000000i128).push(1800000002000000000i128));
    proof {
        lemma_counted_push(Seq::<i128>::empty(), 1800000000000000000i128, 1799999880000000000i128, window);
        lemma_counted_push(Seq::<i128>::empty().push(1800000000000000000i128), 1800000001000000000i128, 1799999880000000000i128, window);
        lemma_counted_push(Seq::<i128>::empty().push(1800000000000000000i128).push(1800000001000000000i128), 1800000002000000000i128, 1799999880000000000i128, window);
    }
    let r = allow_reload(&mut back, 1799999880000000000, window, 3);
    assert(r);
    assert(back@ =~= Seq::<i128>::empty().push(1799999880000000000i128));
    let mut none: Vec<i128> = Vec::new();
    // No reload at all with a limit of 0.
    proof {
    }
    let r = allow_reload(&mut none, 0, window, 0);
    assert(!r);
    assert(none@ =~= Seq::<i128>::empty());
    let mut zero: Vec<i128> = Vec::new();
    // A window of 0 keeps nothing: with a limit of 1 every reload is allowed.
    proof {
    }
    let r = allow_reload(&mut zero, 7, 0, 1);
    assert(r);
    assert(zero@ =~= Seq::<i128>::empty().push(7i128));
    proof {
        lemma_counted_push(Seq::<i128>::empty(), 7i128, 7i128, 0);
    }
    let r = allow_reload(&mut zero, 7, 0, 1);
    assert(r);
    assert(zero@ =~= Seq::<i128>::empty().push(7i128));
    let mut far: Vec<i128> = Vec::new();
    // The extremes do not overflow: at i128::MAX, i128::MIN is 2^128 - 1 old, past the widest window.
    proof {
    }
    let r = allow_reload(&mut far, i128::MIN, i128::MAX, 1);
    assert(r);
    assert(far@ =~= Seq::<i128>::empty().push(i128::MIN));
    proof {
        lemma_counted_push(Seq::<i128>::empty(), i128::MIN, i128::MAX, i128::MAX);
    }
    let r = allow_reload(&mut far, i128::MAX, i128::MAX, 1);
    assert(r);
    assert(far@ =~= Seq::<i128>::empty().push(i128::MAX));
}

}
