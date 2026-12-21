use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS:find */

// The UTF-8 bytes of `text` (what `str::as_bytes` returns).
spec fn utf8(text: &str) -> Seq<u8> {
    vstd::utf8::encode_utf8(text@)
}

// ASCII lowercase of one byte; every other byte is unchanged.
spec fn lower_ascii(b: u8) -> u8 {
    if 65 <= b && b <= 90 { (b + 32) as u8 } else { b }
}

// What may follow a tag name: ASCII white space (u8::is_ascii_whitespace), / or >.
spec fn delimiter(b: u8) -> bool {
    b == 9 || b == 10 || b == 12 || b == 13 || b == 32 || b == 47 || b == 62
}

// The text holds the name at `i`, in any ASCII case, and a delimiter after it.
spec fn tag_at(t: Seq<u8>, w: Seq<u8>, i: int) -> bool {
    0 <= i && i + w.len() < t.len()
        && (forall|j: int| 0 <= j < w.len() ==> lower_ascii(#[trigger] t[i + j]) == lower_ascii(w[j]))
        && delimiter(t[i + w.len()])
}

// What find_tag answers (its contract, asagiri-assemble-find-tag): the
// first tag at or after `from`, or None when there is none.
spec fn found(t: Seq<u8>, w: Seq<u8>, from: int, r: Option<usize>) -> bool {
    match r {
        Some(i) => from <= i && tag_at(t, w, i as int) && forall|k: int| from <= k < i ==> !tag_at(t, w, k),
        None => forall|k: int| from <= k ==> !tag_at(t, w, k),
    }
}

fn find_tag(text: &str, name: &str, from: usize) -> (result: Option<usize>)
    requires
        name@.len() >= 1,
    ensures
        match result {
            Some(i) => from <= i && tag_at(utf8(text), utf8(name), i as int),
            None => true,
        },
        match result {
            Some(i) => forall|k: int| from <= k < i ==> !tag_at(utf8(text), utf8(name), k),
            None => forall|k: int| from <= k ==> !tag_at(utf8(text), utf8(name), k),
        },
{
/* EXECUTABLE_BODY:find */
}

// The first tag at or after `from`, or -1.
spec fn next_tag(t: Seq<u8>, w: Seq<u8>, from: int) -> int
    decreases t.len() - from,
{
    if from < 0 || from >= t.len() { -1 } else if tag_at(t, w, from) { from } else { next_tag(t, w, from + 1) }
}

proof fn lemma_next_some(t: Seq<u8>, w: Seq<u8>, from: int, i: int)
    requires
        0 <= from <= i,
        tag_at(t, w, i),
        forall|k: int| from <= k < i ==> !tag_at(t, w, k),
    ensures
        next_tag(t, w, from) == i,
    decreases i - from,
{
    if from < i {
        lemma_next_some(t, w, from + 1, i);
    }
}

proof fn lemma_next_none(t: Seq<u8>, w: Seq<u8>, from: int)
    requires
        0 <= from,
        forall|k: int| from <= k ==> !tag_at(t, w, k),
    ensures
        next_tag(t, w, from) == -1,
    decreases t.len() - from,
{
    if from < t.len() {
        lemma_next_none(t, w, from + 1);
    }
}

proof fn lemma_next_range(t: Seq<u8>, w: Seq<u8>, from: int)
    ensures
        next_tag(t, w, from) == -1 || (from <= next_tag(t, w, from) < t.len() && tag_at(t, w, next_tag(t, w, from))),
    decreases t.len() - from,
{
    if 0 <= from < t.len() && !tag_at(t, w, from) {
        lemma_next_range(t, w, from + 1);
    }
}

// find_tag's answer as a position, -1 for None.
spec fn next_of(r: Option<usize>) -> int {
    match r {
        Some(i) => i as int,
        None => -1,
    }
}

// What find_tag answers is the first tag, next_tag.
proof fn lemma_found(t: Seq<u8>, w: Seq<u8>, from: int)
    requires
        0 <= from,
    ensures
        forall|r: Option<usize>| #[trigger] found(t, w, from, r) ==> next_tag(t, w, from) == next_of(r),
{
    assert forall|r: Option<usize>| #[trigger] found(t, w, from, r) implies next_tag(t, w, from) == next_of(r) by {
        match r {
            Some(i) => lemma_next_some(t, w, from, i as int),
            None => lemma_next_none(t, w, from),
        }
    }
}

// The first `>` at or after `i`, or the end.
spec fn next_gt(t: Seq<u8>, i: int) -> int
    decreases t.len() - i,
{
    if i < 0 || i >= t.len() { t.len() as int } else if t[i] == 62u8 { i } else { next_gt(t, i + 1) }
}

proof fn lemma_gt_range(t: Seq<u8>, i: int)
    requires
        0 <= i <= t.len(),
    ensures
        i <= next_gt(t, i) <= t.len(),
        next_gt(t, i) < t.len() ==> t[next_gt(t, i)] == 62u8,
        forall|k: int| i <= k < next_gt(t, i) ==> t[k] != 62u8,
    decreases t.len() - i,
{
    if i < t.len() && t[i] != 62u8 {
        lemma_gt_range(t, i + 1);
    }
}

// Where a script that starts at `open` ends: its closing tag, or the end.
spec fn close_of(t: Seq<u8>, e: Seq<u8>, open: int) -> int {
    if next_tag(t, e, open) < 0 { t.len() as int } else { next_tag(t, e, open) }
}

// The scripts from `at` on: after the first `s` tag at or after `at`, its
// first `>`; then to the first `e` tag after that, or the end; and so on
// from there.
spec fn spans(t: Seq<u8>, s: Seq<u8>, e: Seq<u8>, at: int) -> Seq<(int, int)>
    decreases t.len() - at,
{
    let i = next_tag(t, s, at);
    let g = next_gt(t, i);
    let open = g + 1;
    let close = close_of(t, e, open);
    if i < 0 || g >= t.len() || !(at < close && close <= t.len()) {
        Seq::empty()
    } else {
        seq![(open, close)] + spans(t, s, e, close)
    }
}

spec fn pairs(v: Seq<(usize, usize)>) -> Seq<(int, int)> {
    v.map_values(|p: (usize, usize)| (p.0 as int, p.1 as int))
}

// Every span lies after `at` and inside the text, starts just after a `>`,
// ends at a `<` (the closing tag's first byte) or at the end, and the next
// one starts after it ends.
proof fn lemma_spans_wf(t: Seq<u8>, s: Seq<u8>, e: Seq<u8>, at: int)
    requires
        0 <= at,
        e.len() >= 1,
        e[0] == 60u8,
    ensures
        forall|k: int| 0 <= k < spans(t, s, e, at).len() ==> at < (#[trigger] spans(t, s, e, at)[k]).0 <= spans(t, s, e, at)[k].1 <= t.len(),
        forall|k: int| 0 <= k < spans(t, s, e, at).len() ==> t[(#[trigger] spans(t, s, e, at)[k]).0 - 1] == 62u8,
        forall|k: int| 0 <= k < spans(t, s, e, at).len() ==> (#[trigger] spans(t, s, e, at)[k]).1 == t.len() || t[spans(t, s, e, at)[k].1] == 60u8,
        forall|k: int, l: int| 0 <= k < l < spans(t, s, e, at).len() ==> (#[trigger] spans(t, s, e, at)[k]).1 <= (#[trigger] spans(t, s, e, at)[l]).0,
    decreases t.len() - at,
{
    let i = next_tag(t, s, at);
    let g = next_gt(t, i);
    let open = g + 1;
    let close = close_of(t, e, open);
    if i < 0 || g >= t.len() || !(at < close && close <= t.len()) {
        assert(spans(t, s, e, at).len() == 0);
    } else {
        lemma_next_range(t, s, at);
        lemma_gt_range(t, i);
        lemma_next_range(t, e, open);
        lemma_spans_wf(t, s, e, close);
        let rest = spans(t, s, e, close);
        let all = spans(t, s, e, at);
        assert(all == seq![(open, close)] + rest);
        if next_tag(t, e, open) >= 0 {
            let c = next_tag(t, e, open);
            assert(lower_ascii(t[c + 0]) == lower_ascii(e[0]));
            assert(t[c] == 60u8);
        }
        assert(all[0] == (open, close));
        assert forall|k: int| 0 < k < all.len() implies #[trigger] all[k] == rest[k - 1] by {}
        assert forall|k: int| 0 <= k < all.len() implies at < (#[trigger] all[k]).0 <= all[k].1 <= t.len() by {
            if k > 0 {
                assert(all[k] == rest[k - 1]);
            }
        }
        assert forall|k: int| 0 <= k < all.len() implies t[(#[trigger] all[k]).0 - 1] == 62u8 by {
            if k > 0 {
                assert(all[k] == rest[k - 1]);
            }
        }
        assert forall|k: int| 0 <= k < all.len() implies (#[trigger] all[k]).1 == t.len() || t[all[k].1] == 60u8 by {
            if k > 0 {
                assert(all[k] == rest[k - 1]);
            }
        }
        assert forall|k: int, l: int| 0 <= k < l < all.len() implies (#[trigger] all[k]).1 <= (#[trigger] all[l]).0 by {
            assert(all[l] == rest[l - 1]);
            if k > 0 {
                assert(all[k] == rest[k - 1]);
            }
        }
    }
}

fn script_spans(index: &str, from: usize, find: impl Fn(&str, &str, usize) -> Option<usize>) -> (result: Vec<(usize, usize)>)
    requires
        forall|t: &str, n: &str, f: usize| n@.len() >= 1 ==> #[trigger] find.requires((t, n, f)),
        forall|t: &str, n: &str, f: usize, r: Option<usize>| n@.len() >= 1 && #[trigger] find.ensures((t, n, f), r) ==> found(utf8(t), utf8(n), f as int, r),
    ensures
        pairs(result@) == spans(utf8(index), utf8("<script"), utf8("</script"), from as int),
        forall|k: int| 0 <= k < result@.len() ==> from < (#[trigger] result@[k]).0 <= result@[k].1 <= utf8(index).len(),
        forall|k: int| 0 <= k < result@.len() ==> utf8(index)[(#[trigger] result@[k]).0 - 1] == 62u8,
        forall|k: int| 0 <= k < result@.len() ==> (#[trigger] result@[k]).1 == utf8(index).len() || utf8(index)[result@[k].1 as int] == 60u8,
        forall|k: int, l: int| 0 <= k < l < result@.len() ==> (#[trigger] result@[k]).1 <= (#[trigger] result@[l]).0,
{
/* EXECUTABLE_BODY:spans */
}

fn main() {
    proof {
        reveal_strlit("<script");
        reveal_strlit("</script");
        reveal_strlit("");
        reveal_strlit("<script>");
        vstd::utf8::is_ascii_chars_encode_utf8("<script"@);
        vstd::utf8::is_ascii_chars_encode_utf8("</script"@);
        vstd::utf8::is_ascii_chars_encode_utf8(""@);
        vstd::utf8::is_ascii_chars_encode_utf8("<script>"@);
    }
    // find_tag itself, at a tag.
    let first = find_tag("<script>", "<script", 0);
    proof {
        assert(tag_at(utf8("<script>"), utf8("<script"), 0));
    }
    assert(first == Some(0usize));
    // find_tag, as the window passes it.
    let find = |t: &str, n: &str, f: usize| -> (r: Option<usize>)
        requires
            n@.len() >= 1,
        ensures
            found(utf8(t), utf8(n), f as int, r),
        { find_tag(t, n, f) };
    // No text: no script.
    let none = script_spans("", 0, find);
    proof {
        let t = utf8("");
        assert(t.len() == 0);
        assert(next_tag(t, utf8("<script"), 0) == -1);
        assert(pairs(none@).len() == none@.len());
    }
    assert(none@.len() == 0);
    // An unclosed script runs to the end.
    let open = script_spans("<script>", 0, find);
    proof {
        let t = utf8("<script>");
        let s = utf8("<script");
        let e = utf8("</script");
        assert(tag_at(t, s, 0));
        assert(next_tag(t, s, 0) == 0);
        reveal_with_fuel(next_gt, 9);
        assert(next_gt(t, 0) == 7);
        assert(next_tag(t, e, 8) == -1);
        assert(close_of(t, e, 8) == 8);
        assert(next_tag(t, s, 8) == -1);
        assert(spans(t, s, e, 8) =~= Seq::<(int, int)>::empty());
        assert(spans(t, s, e, 0) =~= seq![(8int, 8int)]);
    }
    assert(open@.len() == 1);
    assert(open@[0].0 == 8 && open@[0].1 == 8);
    // From past the tag, nothing.
    let later = script_spans("<script>", 1, find);
    proof {
        let t = utf8("<script>");
        let s = utf8("<script");
        assert(forall|k: int| 1 <= k < t.len() ==> t[k] != 60u8);
        assert forall|k: int| 1 <= k implies !tag_at(t, s, k) by {
            if k < t.len() {
                assert(lower_ascii(t[k + 0]) != lower_ascii(s[0]));
            }
        }
        lemma_next_none(t, s, 1);
    }
    assert(later@.len() == 0);
}

}
