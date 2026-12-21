use vstd::prelude::*;

verus! {

// `k` zero bytes.
spec fn zeros(k: nat) -> Seq<u8> {
    Seq::new(k, |_i: int| 0u8)
}

// The number big-endian bytes stand for.
spec fn value(s: Seq<u8>) -> int
    decreases s.len(),
{
    if s.len() == 0 {
        0
    } else {
        value(s.drop_last()) * 256 + s.last() as int
    }
}

// Zero bytes in front do not change the number.
proof fn zeros_keep_value(k: nat, s: Seq<u8>)
    ensures
        value(zeros(k) + s) == value(s),
    decreases s.len() + k,
{
    if s.len() == 0 {
        assert(zeros(k) + s =~= zeros(k));
        if k > 0 {
            assert(zeros(k).drop_last() =~= zeros((k - 1) as nat) + s);
            zeros_keep_value((k - 1) as nat, s);
        }
    } else {
        assert((zeros(k) + s).drop_last() =~= zeros(k) + s.drop_last());
        zeros_keep_value(k, s.drop_last());
    }
}

fn left_pad(v: &[u8], n: usize) -> (result: Option<Vec<u8>>)
    ensures
        v@.len() > n ==> result.is_none(),
        v@.len() <= n ==> result.is_some(),
        match result { Some(w) => w@.len() == n, None => true },
        match result { Some(w) => w@ == zeros((n - v@.len()) as nat) + v@, None => true },
        match result { Some(w) => value(w@) == value(v@), None => true },
{
/* EXECUTABLE_BODY */
}

fn main() {
    let a = [1u8, 2];
    let r = left_pad(&a, 4);
    assert(zeros(2) =~= seq![0u8, 0]);
    assert(r.is_some());
    assert(r.unwrap()@ =~= seq![0u8, 0, 1, 2]);
    let r = left_pad(&a, 2);
    assert(zeros(0) =~= Seq::<u8>::empty());
    assert(r.unwrap()@ =~= seq![1u8, 2]);
    let r = left_pad(&a, 1);
    assert(r.is_none());
    let e: [u8; 0] = [];
    let r = left_pad(&e, 0);
    assert(r.unwrap()@ =~= Seq::<u8>::empty());
    let r = left_pad(&e, 3);
    assert(zeros(3) =~= seq![0u8, 0, 0]);
    assert(r.unwrap()@ =~= seq![0u8, 0, 0]);
}

}
