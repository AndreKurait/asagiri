use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// `.wh.`
spec fn wh() -> Seq<u8> {
    seq![b'.', b'w', b'h', b'.']
}

// `split` is just after the last `/` of `s`, or 0 when `s` has none.
spec fn last_component_at(s: Seq<u8>, split: int) -> bool {
    0 <= split <= s.len()
        && (split == 0 || s[split - 1] == b'/')
        && forall|k: int| split <= k < s.len() ==> #[trigger] s[k] != b'/'
}

fn whiteout_rel(rel: &[u8]) -> (result: Vec<u8>)
    ensures
        exists|split: int| #[trigger] last_component_at(rel@, split)
            && result@ == rel@.subrange(0, split) + wh() + rel@.subrange(split, rel@.len() as int),
        (forall|k: int| 0 <= k < rel@.len() ==> #[trigger] rel@[k] != b'/') ==> result@ == wh() + rel@,
        result@.len() == rel@.len() + 4,
{
/* EXECUTABLE_BODY */
}

proof fn lemma_split_is_unique(s: Seq<u8>, a: int, b: int)
    requires
        last_component_at(s, a),
        last_component_at(s, b),
    ensures
        a == b,
{
    if a < b {
        assert(s[b - 1] != b'/');
    }
    if b < a {
        assert(s[a - 1] != b'/');
    }
}

fn main() {
    let gone: [u8; 4] = [b'g', b'o', b'n', b'e'];
    let r = whiteout_rel(&gone);
    assert(r@ =~= seq![b'.', b'w', b'h', b'.', b'g', b'o', b'n', b'e']);
    let nested: [u8; 5] = [b'a', b'/', b'b', b'/', b'c'];
    let r = whiteout_rel(&nested);
    proof {
        assert(last_component_at(nested@, 4));
        let split = choose|split: int| #[trigger] last_component_at(nested@, split)
            && r@ == nested@.subrange(0, split) + wh() + nested@.subrange(split, 5);
        lemma_split_is_unique(nested@, split, 4);
    }
    assert(r@ =~= seq![b'a', b'/', b'b', b'/', b'.', b'w', b'h', b'.', b'c']);
    let dir: [u8; 2] = [b'a', b'/'];
    let r = whiteout_rel(&dir);
    proof {
        assert(last_component_at(dir@, 2));
        let split = choose|split: int| #[trigger] last_component_at(dir@, split)
            && r@ == dir@.subrange(0, split) + wh() + dir@.subrange(split, 2);
        lemma_split_is_unique(dir@, split, 2);
    }
    assert(r@ =~= seq![b'a', b'/', b'.', b'w', b'h', b'.']);
    let empty: [u8; 0] = [];
    let r = whiteout_rel(&empty);
    assert(r@ =~= wh());
}

}
