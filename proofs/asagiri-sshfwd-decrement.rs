use vstd::prelude::*;

verus! {

// 256 to the power k.
spec fn p256(k: nat) -> int
    decreases k,
{
    if k == 0 { 1 } else { 256 * p256((k - 1) as nat) }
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

// `k` bytes of 0xff.
spec fn ones(k: nat) -> Seq<u8> {
    Seq::new(k, |_i: int| 0xffu8)
}

proof fn p256_positive(k: nat)
    ensures
        p256(k) >= 1,
    decreases k,
{
    if k > 0 {
        p256_positive((k - 1) as nat);
    }
}

proof fn value_nonnegative(s: Seq<u8>)
    ensures
        value(s) >= 0,
    decreases s.len(),
{
    if s.len() > 0 {
        value_nonnegative(s.drop_last());
    }
}

// Every byte zero: the number is zero.
proof fn zero_bytes_value(s: Seq<u8>)
    requires
        forall|k: int| 0 <= k < s.len() ==> s[k] == 0u8,
    ensures
        value(s) == 0,
    decreases s.len(),
{
    if s.len() > 0 {
        zero_bytes_value(s.drop_last());
    }
}

// Every byte 0xff: the number is 256^len - 1.
proof fn ff_bytes_value(s: Seq<u8>)
    requires
        forall|k: int| 0 <= k < s.len() ==> s[k] == 0xffu8,
    ensures
        value(s) == p256(s.len()) - 1,
    decreases s.len(),
{
    if s.len() > 0 {
        ff_bytes_value(s.drop_last());
        assert(p256(s.len()) == 256 * p256((s.len() - 1) as nat));
    }
}

// The bytes of `a` followed by those of `b`.
proof fn concat_value(a: Seq<u8>, b: Seq<u8>)
    ensures
        value(a + b) == value(a) * p256(b.len()) + value(b),
    decreases b.len(),
{
    if b.len() == 0 {
        assert(a + b =~= a);
    } else {
        assert((a + b).drop_last() =~= a + b.drop_last());
        concat_value(a, b.drop_last());
        let p = p256((b.len() - 1) as nat);
        assert(p256(b.len()) == 256 * p);
        let va = value(a);
        let vb = value(b.drop_last());
        assert((va * p + vb) * 256 == va * (256 * p) + vb * 256) by (nonlinear_arith);
    }
}

proof fn decrement_value(v: Seq<u8>, out: Seq<u8>, i: int)
    requires
        out.len() == v.len(),
        0 <= i <= out.len(),
        forall|k: int| 0 <= k < i ==> #[trigger] out[k] == v[k],
        forall|k: int| i < k < out.len() ==> #[trigger] v[k] == 0u8,
        forall|k: int| i < k < out.len() ==> #[trigger] out[k] == 0xffu8,
        (i < out.len() && v[i] != 0u8 && out[i] == v[i] - 1)
            || (i == 0 && (forall|k: int| 0 <= k < out.len() ==> #[trigger] v[k] == 0u8)
                && (forall|k: int| 0 <= k < out.len() ==> #[trigger] out[k] == 0xffu8)),
    ensures
        value(v) > 0 ==> value(out) == value(v) - 1,
        value(v) == 0 ==> out == ones(v.len()),
{
    if i < out.len() && v[i] != 0u8 && out[i] == v[i] - 1 {
        let m = (out.len() - i - 1) as nat;
        let head = v.subrange(0, i);
        let vt = v.subrange(i + 1, v.len() as int);
        let ot = out.subrange(i + 1, out.len() as int);
        assert(v =~= (head + seq![v[i]]) + vt);
        assert(out =~= (head + seq![out[i]]) + ot);
        assert((head + seq![v[i]]).drop_last() =~= head);
        assert((head + seq![out[i]]).drop_last() =~= head);
        assert(forall|k: int| 0 <= k < vt.len() ==> vt[k] == v[i + 1 + k]);
        assert(forall|k: int| 0 <= k < ot.len() ==> ot[k] == out[i + 1 + k]);
        zero_bytes_value(vt);
        ff_bytes_value(ot);
        concat_value(head + seq![v[i]], vt);
        concat_value(head + seq![out[i]], ot);
        value_nonnegative(head);
        p256_positive(m);
        let h = value(head);
        let p = p256(m);
        let x = v[i] as int;
        assert(value(head + seq![v[i]]) == h * 256 + x);
        assert(value(head + seq![out[i]]) == h * 256 + x - 1);
        assert((h * 256 + x - 1) * p + (p - 1) == (h * 256 + x) * p - 1) by (nonlinear_arith);
        assert((h * 256 + x) * p >= 1) by (nonlinear_arith)
            requires h >= 0, x >= 1, p >= 1;
        assert(value(v) == (h * 256 + x) * p);
    } else {
        zero_bytes_value(v);
        assert(out =~= ones(v.len()));
    }
}

fn decrement(v: &[u8]) -> (result: Vec<u8>)
    ensures
        result@.len() == v@.len(),
        value(v@) > 0 ==> value(result@) == value(v@) - 1,
        value(v@) == 0 ==> result@ == ones(v@.len()),
{
/* EXECUTABLE_BODY */
}

fn main() {
    let a = [1u8, 0];
    let r = decrement(&a);
    proof {
        reveal_with_fuel(value, 3);
        assert(a@.drop_last() =~= seq![1u8]);
        assert(seq![1u8].drop_last() =~= Seq::<u8>::empty());
        assert(value(a@) == 256);
        assert(value(r@) == 255);
    }
    assert(r@.len() == 2);
    let b = [2u8, 0, 1];
    let r = decrement(&b);
    assert(r@.len() == 3);
    let z = [0u8, 0];
    let r = decrement(&z);
    proof {
        zero_bytes_value(z@);
    }
    assert(r@ =~= seq![0xffu8, 0xff]);
    let e: [u8; 0] = [];
    let r = decrement(&e);
    assert(r@.len() == 0);
}

}
