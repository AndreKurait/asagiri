use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

spec fn hub() -> Seq<char> {
    "docker.io"@
}

// The registries as text.
spec fn views(s: Seq<String>) -> Seq<Seq<char>> {
    s.map_values(|x: String| x@)
}

// `seen` after taking the first `k` entries of `now` in order: Docker Hub
// and entries already there are skipped, every other one is appended.
spec fn added(seen: Seq<Seq<char>>, now: Seq<Seq<char>>, k: int) -> Seq<Seq<char>>
    decreases k,
{
    if k <= 0 {
        seen
    } else {
        let s = added(seen, now, k - 1);
        if now[k - 1] == hub() || s.contains(now[k - 1]) {
            s
        } else {
            s.push(now[k - 1])
        }
    }
}

// The first index at or after `i` whose entry is not in `now` (len if none).
spec fn absent_from(s: Seq<Seq<char>>, now: Seq<Seq<char>>, i: int) -> int
    decreases s.len() - i,
{
    if i >= s.len() || i < 0 {
        s.len() as int
    } else if now.contains(s[i]) {
        absent_from(s, now, i + 1)
    } else {
        i
    }
}

// While over MAX_SEEN, the oldest entry not in `now` is dropped.
spec fn evicted(s: Seq<Seq<char>>, now: Seq<Seq<char>>) -> Seq<Seq<char>>
    decreases s.len(),
{
    let i = absent_from(s, now, 0);
    if s.len() > MAX_SEEN && 0 <= i < s.len() {
        evicted(s.remove(i), now)
    } else {
        s
    }
}

proof fn views_push(s: Seq<String>, v: String)
    ensures views(s.push(v)) == views(s).push(v@),
{
    assert(views(s.push(v)) =~= views(s).push(v@));
}

proof fn views_remove(s: Seq<String>, i: int)
    requires 0 <= i < s.len(),
    ensures views(s.remove(i)) == views(s).remove(i),
{
    assert(views(s.remove(i)) =~= views(s).remove(i));
}

proof fn absent_facts(s: Seq<Seq<char>>, now: Seq<Seq<char>>, i: int)
    requires 0 <= i <= s.len(),
    ensures
        i <= absent_from(s, now, i) <= s.len(),
        absent_from(s, now, i) < s.len() ==> !now.contains(s[absent_from(s, now, i)]),
        forall|t: int| i <= t < absent_from(s, now, i) ==> now.contains(#[trigger] s[t]),
    decreases s.len() - i,
{
    if i < s.len() && now.contains(s[i]) {
        absent_facts(s, now, i + 1);
    }
}

proof fn remove_contains(s: Seq<Seq<char>>, i: int)
    requires 0 <= i < s.len(),
    ensures
        forall|x: Seq<char>| s.remove(i).contains(x) ==> s.contains(x),
        forall|x: Seq<char>| s.contains(x) && x != s[i] ==> s.remove(i).contains(x),
        s.no_duplicates() ==> s.remove(i).no_duplicates(),
{
    let r = s.remove(i);
    assert forall|x: Seq<char>| r.contains(x) implies s.contains(x) by {
        let t = choose|t: int| 0 <= t < r.len() && r[t] == x;
        if t < i {
            assert(s[t] == x);
        } else {
            assert(s[t + 1] == x);
        }
    }
    assert forall|x: Seq<char>| s.contains(x) && x != s[i] implies r.contains(x) by {
        let t = choose|t: int| 0 <= t < s.len() && s[t] == x;
        if t < i {
            assert(r[t] == x);
        } else {
            assert(t != i);
            assert(r[t - 1] == x);
        }
    }
    if s.no_duplicates() {
        assert forall|a: int, b: int| 0 <= a < r.len() && 0 <= b < r.len() && a != b implies r[a] != r[b] by {
            let sa = if a < i { a } else { a + 1 };
            let sb = if b < i { b } else { b + 1 };
            assert(r[a] == s[sa]);
            assert(r[b] == s[sb]);
        }
    }
}

proof fn added_facts(seen: Seq<Seq<char>>, now: Seq<Seq<char>>, k: int)
    requires 0 <= k <= now.len(),
    ensures
        forall|x: Seq<char>| seen.contains(x) ==> added(seen, now, k).contains(x),
        forall|j: int| 0 <= j < k && now[j] != hub() ==> added(seen, now, k).contains(#[trigger] now[j]),
        forall|x: Seq<char>| added(seen, now, k).contains(x) ==> seen.contains(x) || now.contains(x),
        !seen.contains(hub()) ==> !added(seen, now, k).contains(hub()),
        seen.no_duplicates() ==> added(seen, now, k).no_duplicates(),
    decreases k,
{
    if k > 0 {
        added_facts(seen, now, k - 1);
        let s = added(seen, now, k - 1);
        let v = now[k - 1];
        if !(v == hub() || s.contains(v)) {
            let p = s.push(v);
            assert(p[s.len() as int] == v);
            assert forall|x: Seq<char>| s.contains(x) implies p.contains(x) by {
                let t = choose|t: int| 0 <= t < s.len() && s[t] == x;
                assert(p[t] == x);
            }
            assert forall|x: Seq<char>| p.contains(x) implies s.contains(x) || x == v by {
                let t = choose|t: int| 0 <= t < p.len() && p[t] == x;
                if t < s.len() {
                    assert(s[t] == x);
                }
            }
            assert(now.contains(v)) by {
                assert(now[k - 1] == v);
            }
            if s.no_duplicates() {
                assert forall|a: int, b: int| 0 <= a < p.len() && 0 <= b < p.len() && a != b implies p[a] != p[b] by {
                    if a < s.len() && b < s.len() {
                        assert(p[a] == s[a]);
                        assert(p[b] == s[b]);
                    } else if a < s.len() {
                        assert(p[a] == s[a]);
                    } else {
                        assert(p[b] == s[b]);
                    }
                }
            }
        }
        assert forall|j: int| 0 <= j < k && now[j] != hub() implies added(seen, now, k).contains(#[trigger] now[j]) by {
            if j < k - 1 {
                assert(s.contains(now[j]));
            }
        }
    }
}

proof fn evicted_facts(s: Seq<Seq<char>>, now: Seq<Seq<char>>)
    ensures
        forall|x: Seq<char>| s.contains(x) && now.contains(x) ==> evicted(s, now).contains(x),
        forall|x: Seq<char>| evicted(s, now).contains(x) ==> s.contains(x),
        evicted(s, now).len() <= MAX_SEEN || forall|x: Seq<char>| evicted(s, now).contains(x) ==> now.contains(x),
        s.no_duplicates() ==> evicted(s, now).no_duplicates(),
    decreases s.len(),
{
    absent_facts(s, now, 0);
    let i = absent_from(s, now, 0);
    if s.len() > MAX_SEEN && 0 <= i < s.len() {
        remove_contains(s, i);
        evicted_facts(s.remove(i), now);
    } else if s.len() > MAX_SEEN {
        assert forall|x: Seq<char>| s.contains(x) implies now.contains(x) by {
            let t = choose|t: int| 0 <= t < s.len() && s[t] == x;
        }
    }
}

fn remembered_in(seen: &mut Vec<String>, now: Vec<String>) -> (result: Vec<String>)
    ensures
        views(final(seen)@) == evicted(added(views(old(seen)@), views(now@), now@.len() as int), views(now@)),
        views(result@) == seq![hub()] + views(final(seen)@),
        forall|x: Seq<char>| views(now@).contains(x) && x != hub() ==> views(final(seen)@).contains(x),
        final(seen)@.len() <= MAX_SEEN || forall|x: Seq<char>| views(final(seen)@).contains(x) ==> views(now@).contains(x),
        forall|x: Seq<char>| views(final(seen)@).contains(x) ==> views(old(seen)@).contains(x) || views(now@).contains(x),
        !views(old(seen)@).contains(hub()) ==> !views(final(seen)@).contains(hub()),
        views(old(seen)@).no_duplicates() ==> views(final(seen)@).no_duplicates(),
{
/* EXECUTABLE_BODY */
}

fn main() {
    // The memory's size is part of the contract: 256 registries.
    assert(MAX_SEEN == 256usize);
    let mut seen: Vec<String> = Vec::new();
    let now = vec!["docker.io".to_owned(), "ghcr.io".to_owned()];
    proof {
        reveal_strlit("docker.io");
        reveal_strlit("ghcr.io");
        reveal_with_fuel(added, 3);
        let n = views(now@);
        assert(n[0] == hub());
        assert(n[1] == "ghcr.io"@);
        assert(n[1] != hub()) by {
            assert(n[1].len() != hub().len());
        }
        let e = views(seen@);
        assert(e =~= Seq::<Seq<char>>::empty());
        assert(added(e, n, 1) == e);
        assert(!e.contains(n[1]));
        assert(added(e, n, 2) == e.push(n[1]));
        assert(evicted(e.push(n[1]), n) == e.push(n[1]));
    }
    let names = remembered_in(&mut seen, now);
    assert(seen@.len() == 1);
    assert(views(names@).len() == 2);
    assert(names@.len() == 2);
    assert(views(names@)[0] == hub());
    assert(views(names@)[1] == "ghcr.io"@);
    let later = vec!["ghcr.io".to_owned()];
    proof {
        reveal_with_fuel(added, 2);
        let n = views(later@);
        let e = views(seen@);
        assert(n[0] == e[0]);
        assert(e.contains(n[0]));
        assert(added(e, n, 1) == e);
        assert(evicted(e, n) == e);
    }
    let again = remembered_in(&mut seen, later);
    assert(views(again@) =~= views(names@));
}

}
