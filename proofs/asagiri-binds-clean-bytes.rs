use vstd::prelude::*;

verus! {

/// The bytes of `s` read from the left, each run of `/` kept as one `/`.
spec fn collapsed(s: Seq<u8>) -> Seq<u8>
    decreases s.len(),
{
    if s.len() == 0 {
        Seq::empty()
    } else {
        let before = collapsed(s.drop_last());
        if s.last() == 47u8 && before.len() > 0 && before.last() == 47u8 { before } else { before.push(s.last()) }
    }
}

/// `collapsed` without a final `/`, unless that `/` is all there is.
spec fn cleaned(s: Seq<u8>) -> Seq<u8> {
    let c = collapsed(s);
    if c.len() > 1 && c.last() == 47u8 { c.drop_last() } else { c }
}

spec fn no_double_slash(s: Seq<u8>) -> bool {
    forall|k: int| 0 <= k < s.len() - 1 ==> !(#[trigger] s[k] == 47u8 && s[k + 1] == 47u8)
}

/// Collapsing keeps the first and last byte, never grows, and leaves no `//`.
proof fn lemma_collapsed(s: Seq<u8>)
    ensures
        collapsed(s).len() <= s.len(),
        s.len() > 0 ==> collapsed(s).len() > 0 && collapsed(s).last() == s.last() && collapsed(s)[0] == s[0],
        s.len() == 0 ==> collapsed(s).len() == 0,
        no_double_slash(collapsed(s)),
    decreases s.len(),
{
    if s.len() > 0 {
        lemma_collapsed(s.drop_last());
        let before = collapsed(s.drop_last());
        if s.len() > 1 {
            assert(s.drop_last()[0] == s[0]);
        }
        if !(s.last() == 47u8 && before.len() > 0 && before.last() == 47u8) {
            let after = before.push(s.last());
            assert forall|k: int| 0 <= k < after.len() - 1 implies !(#[trigger] after[k] == 47u8 && after[k + 1] == 47u8) by {
                if k + 1 < before.len() {
                    assert(after[k] == before[k] && after[k + 1] == before[k + 1]);
                } else {
                    assert(k == before.len() - 1);
                    assert(after[k] == before.last());
                }
            }
        }
    }
}

fn clean_bytes(path: &[u8]) -> (result: Vec<u8>)
    ensures
        result@ == cleaned(path@),
        no_double_slash(result@),
        result@.len() > 1 ==> result@.last() != 47u8,
        (result@.len() == 0) == (path@.len() == 0),
        result@.len() <= path@.len(),
        path@.len() > 0 ==> result@[0] == path@[0],
        path@.len() > 0 && path@.last() != 47u8 ==> result@.last() == path@.last(),
{
/* EXECUTABLE_BODY */
}

fn main() {
    proof {
        reveal_with_fuel(collapsed, 8);
    }
    let a: [u8; 7] = [47, 47, 97, 47, 47, 98, 47];
    let got = clean_bytes(&a);
    assert(got@ =~= seq![47u8, 97u8, 47u8, 98u8]);
    let root: [u8; 3] = [47, 47, 47];
    let slash = clean_bytes(&root);
    assert(slash@ =~= seq![47u8]);
    let one: [u8; 1] = [47];
    let single = clean_bytes(&one);
    assert(single@ =~= seq![47u8]);
    let rel: [u8; 3] = [97, 47, 47];
    let trailing = clean_bytes(&rel);
    assert(trailing@ =~= seq![97u8]);
    let plain: [u8; 2] = [97, 98];
    let same = clean_bytes(&plain);
    assert(same@ =~= seq![97u8, 98u8]);
    let empty: [u8; 0] = [];
    let none = clean_bytes(&empty);
    assert(none@.len() == 0);
}

}
