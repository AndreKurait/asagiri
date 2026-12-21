use vstd::prelude::*;

verus! {

// A big-endian number without its leading zero bytes. Opaque: the loop
// unfolds it one byte at a time through lemma_trimmed_step.
#[verifier::opaque]
spec fn trimmed(v: Seq<u8>) -> Seq<u8>
    decreases v.len(),
{
    if v.len() > 0 && v[0] == 0 { trimmed(v.subrange(1, v.len() as int)) } else { v }
}

proof fn lemma_trimmed_step(v: Seq<u8>)
    ensures
        v.len() > 0 && v[0] == 0 ==> trimmed(v) == trimmed(v.subrange(1, v.len() as int)),
        v.len() == 0 || v[0] != 0 ==> trimmed(v) == v,
{
    reveal_with_fuel(trimmed, 1);
}

fn trim_zeros(v: &[u8]) -> (result: &[u8])
    ensures
        result@ == trimmed(v@),
        result@ == v@.subrange(v@.len() - result@.len(), v@.len() as int),
        forall|j: int| 0 <= j < v@.len() - result@.len() ==> v@[j] == 0,
        result@.len() > 0 ==> result@[0] != 0,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let empty: [u8; 0] = [];
    let r = trim_zeros(&empty);
    proof {
        lemma_trimmed_step(empty@);
    }
    assert(r@.len() == 0);
    let zeros: [u8; 3] = [0, 0, 0];
    let r = trim_zeros(&zeros);
    proof {
        // trimmed drops the three zeros one at a time.
        reveal_with_fuel(trimmed, 4);
        assert(zeros@.subrange(1, 3).subrange(1, 2) =~= zeros@.subrange(2, 3));
    }
    assert(r@.len() == 0);
    let leading: [u8; 4] = [0, 0, 1, 0];
    let r = trim_zeros(&leading);
    proof {
        // Fewer kept bytes would drop the 1; more would start with a zero.
        if r@.len() != 2 {
            assert(r@.len() < 2 ==> leading@[2] == 0);
            assert(r@.len() > 2 ==> r@[0] == 0);
        }
    }
    assert(r@.len() == 2);
    assert(r@ =~= seq![1u8, 0]);
    let bare: [u8; 2] = [0x80, 0];
    let r = trim_zeros(&bare);
    assert(r@ =~= seq![0x80u8, 0]);
}

}
