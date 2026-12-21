use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

/// What one byte becomes: `&` (38) is `&amp;`, `<` (60) `&lt;`, `>` (62)
/// `&gt;`, `"` (34) `&quot;`, and every other byte itself.
spec fn entity(b: u8) -> Seq<u8> {
    if b == 38 {
        seq![38u8, 97u8, 109u8, 112u8, 59u8]
    } else if b == 60 {
        seq![38u8, 108u8, 116u8, 59u8]
    } else if b == 62 {
        seq![38u8, 103u8, 116u8, 59u8]
    } else if b == 34 {
        seq![38u8, 113u8, 117u8, 111u8, 116u8, 59u8]
    } else {
        seq![b]
    }
}

/// The escaped text: each byte of `s` in order, replaced by its entity.
spec fn escaped(s: Seq<u8>) -> Seq<u8>
    decreases s.len(),
{
    if s.len() == 0 {
        Seq::empty()
    } else {
        escaped(s.drop_last()) + entity(s.last())
    }
}

/// The four entities, as the constants spell them.
proof fn entities()
    ensures
        AMP@ =~= entity(38u8),
        LT@ =~= entity(60u8),
        GT@ =~= entity(62u8),
        QUOT@ =~= entity(34u8),
{
}

/// No escaped text has a raw `<`, `>` or `"` in it.
proof fn lemma_no_markup(s: Seq<u8>)
    ensures
        forall|j: int| 0 <= j < escaped(s).len() ==> escaped(s)[j] != 60u8 && escaped(s)[j] != 62u8 && escaped(s)[j] != 34u8,
    decreases s.len(),
{
    if s.len() > 0 {
        lemma_no_markup(s.drop_last());
        let a = escaped(s.drop_last());
        let e = entity(s.last());
        assert(escaped(s) =~= a + e);
        assert forall|j: int| 0 <= j < escaped(s).len() implies escaped(s)[j] != 60u8 && escaped(s)[j] != 62u8 && escaped(s)[j] != 34u8 by {
            if j >= a.len() {
                assert(escaped(s)[j] == e[j - a.len()]);
            }
        }
    }
}

/// Text without the four special bytes is left exactly as it is.
proof fn lemma_plain(s: Seq<u8>)
    requires
        forall|j: int| 0 <= j < s.len() ==> s[j] != 38u8 && s[j] != 60u8 && s[j] != 62u8 && s[j] != 34u8,
    ensures
        escaped(s) =~= s,
    decreases s.len(),
{
    if s.len() > 0 {
        lemma_plain(s.drop_last());
    }
}

fn html_escaped(s: &[u8]) -> (out: Vec<u8>)
    ensures
        out@ == escaped(s@),
        forall|j: int| 0 <= j < out@.len() ==> out@[j] != 60u8 && out@[j] != 62u8 && out@[j] != 34u8,
        (forall|j: int| 0 <= j < s@.len() ==> s@[j] != 38u8 && s@[j] != 60u8 && s@[j] != 62u8 && s@[j] != 34u8) ==> out@ == s@,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let empty: [u8; 0] = [];
    let r = html_escaped(&empty);
    assert(r@ =~= Seq::<u8>::empty());
    // `a<b>&"c'`: each special byte once, the single quote kept.
    let mixed: [u8; 8] = [97, 60, 98, 62, 38, 34, 99, 39];
    let r = html_escaped(&mixed);
    proof {
        reveal_with_fuel(escaped, 9);
        assert(mixed@.drop_last().drop_last().drop_last().drop_last().drop_last().drop_last().drop_last().drop_last() =~= Seq::<u8>::empty());
    }
    assert(r@ =~= seq![97u8, 38u8, 108u8, 116u8, 59u8, 98u8, 38u8, 103u8, 116u8, 59u8, 38u8, 97u8, 109u8, 112u8, 59u8,
        38u8, 113u8, 117u8, 111u8, 116u8, 59u8, 99u8, 39u8]);
    // An escaped entity is escaped again: `&lt;` becomes `&amp;lt;`.
    let entity_text: [u8; 4] = [38, 108, 116, 59];
    let r = html_escaped(&entity_text);
    proof {
        reveal_with_fuel(escaped, 5);
        assert(entity_text@.drop_last().drop_last().drop_last().drop_last() =~= Seq::<u8>::empty());
    }
    assert(r@ =~= seq![38u8, 97u8, 109u8, 112u8, 59u8, 108u8, 116u8, 59u8]);
    // A UTF-8 name without special bytes is unchanged.
    let utf8: [u8; 3] = [0xe3, 0x81, 0x82];
    let r = html_escaped(&utf8);
    assert(r@ == utf8@);
}

}
