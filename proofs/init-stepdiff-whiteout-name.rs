use vstd::prelude::*;

verus! {

/// Where the last component of `s` starts: just after its last '/', or 0.
spec fn last_start(s: Seq<u8>) -> int
    decreases s.len(),
{
    if s.len() == 0 {
        0
    } else if s.last() == 47 {
        s.len() as int
    } else {
        last_start(s.drop_last())
    }
}

/// `last_start` is the place after the last '/': nothing from there on is
/// a '/', and the byte before it is one (unless it is 0).
proof fn lemma_last_start(s: Seq<u8>)
    ensures
        0 <= last_start(s) <= s.len(),
        last_start(s) == 0 || s[last_start(s) - 1] == 47,
        forall|j: int| last_start(s) <= j < s.len() ==> #[trigger] s[j] != 47,
    decreases s.len(),
{
    if s.len() > 0 && s.last() != 47 {
        let t = s.drop_last();
        lemma_last_start(t);
        assert forall|j: int| last_start(s) <= j < s.len() implies #[trigger] s[j] != 47 by {
            if j < s.len() - 1 {
                assert(s[j] == t[j]);
            }
        }
    }
}

/// The whiteout of path `s`: its folder with that folder's '/' (none for a
/// name in the root), then `.wh.`, then its last component.
spec fn whiteout(s: Seq<u8>) -> Seq<u8> {
    let start = last_start(s);
    let folder = if start > 1 { s.subrange(0, start) } else { Seq::empty() };
    folder + seq![46u8, 119u8, 104u8, 46u8] + s.subrange(start, s.len() as int)
}

fn whiteout_name(child: &[u8]) -> (result: Vec<u8>)
    ensures
        result@ == whiteout(child@),
        result@.len() == child@.len() + 4 - (if last_start(child@) == 1 { 1int } else { 0int }),
{
/* EXECUTABLE_BODY */
}

fn main() {
    // "etc/gone" -> "etc/.wh.gone"
    let nested: [u8; 8] = [101, 116, 99, 47, 103, 111, 110, 101];
    let r = whiteout_name(&nested);
    proof {
        let s = nested@;
        assert(s.drop_last().drop_last().drop_last().drop_last() =~= seq![101u8, 116, 99, 47]);
        reveal_with_fuel(last_start, 5);
        assert(last_start(s) == 4);
    }
    assert(r@ =~= seq![101u8, 116, 99, 47, 46, 119, 104, 46, 103, 111, 110, 101]);
    // "a" -> ".wh.a"
    let top: [u8; 1] = [97];
    let r = whiteout_name(&top);
    proof {
        assert(top@.drop_last() =~= Seq::<u8>::empty());
        assert(last_start(top@) == 0);
    }
    assert(r@ =~= seq![46u8, 119, 104, 46, 97]);
    // "/a" -> ".wh.a": the folder is the root
    let rooted: [u8; 2] = [47, 97];
    let r = whiteout_name(&rooted);
    proof {
        assert(rooted@.drop_last() =~= seq![47u8]);
        assert(last_start(rooted@) == 1);
    }
    assert(r@ =~= seq![46u8, 119, 104, 46, 97]);
    // "" -> ".wh."
    let empty: [u8; 0] = [];
    let r = whiteout_name(&empty);
    assert(r@ =~= seq![46u8, 119, 104, 46]);
}

}
