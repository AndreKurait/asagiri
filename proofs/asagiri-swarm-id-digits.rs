use vstd::prelude::*;
use vstd::arithmetic::div_mod::*;

verus! {

spec fn pow36(k: nat) -> int
    decreases k,
{
    if k == 0 { 1 } else { 36 * pow36((k - 1) as nat) }
}

// A lowercase base-36 digit and its value.
spec fn base36_char(c: u8) -> bool {
    (b'0' <= c <= b'9') || (b'a' <= c <= b'z')
}

spec fn digit_value(c: u8) -> int {
    if b'0' <= c <= b'9' { c - b'0' } else { c - b'a' + 10 }
}

// The number the first k digits of s spell, least significant first.
spec fn value(s: Seq<u8>, k: nat) -> int
    decreases k,
{
    if k == 0 { 0 } else { value(s, (k - 1) as nat) + digit_value(s[k - 1]) * pow36((k - 1) as nat) }
}

proof fn lemma_pow36_positive(k: nat)
    ensures
        pow36(k) > 0,
    decreases k,
{
    if k > 0 {
        lemma_pow36_positive((k - 1) as nat);
    }
}

proof fn lemma_value_prefix(a: Seq<u8>, b: Seq<u8>, k: nat)
    requires
        k <= a.len(),
        k <= b.len(),
        forall|j: int| 0 <= j < k ==> a[j] == b[j],
    ensures
        value(a, k) == value(b, k),
    decreases k,
{
    if k > 0 {
        lemma_value_prefix(a, b, (k - 1) as nat);
    }
}

// 36^25 exceeds every u128, so no digit is lost.
proof fn lemma_pow36_25()
    ensures
        pow36(25) == 808281277464764060643139600456536293376int,
        pow36(25) > u128::MAX,
{
    reveal_with_fuel(pow36, 26);
}

// Two numbers with the same digits are the same number.
proof fn lemma_one_number_per_id(a: Seq<u8>, m: int, n: int)
    requires
        value(a, 25) == m,
        value(a, 25) == n,
    ensures
        m == n,
{
}

fn id_digits(n: u128) -> (result: [u8; 25])
    ensures
        forall|i: int| 0 <= i < 25 ==> base36_char(#[trigger] result@[i]),
        forall|i: int| 0 <= i < 25 ==> digit_value(#[trigger] result@[i]) == (n as int / pow36(i as nat)) % 36,
        value(result@, 25) == n,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let zero = id_digits(0);
    assert(value(zero@, 25) == 0);
    assert(digit_value(zero@[0]) == 0);
    assert(zero@[0] == b'0');
    let small = id_digits(36 * 36 + 35);
    proof {
        reveal_with_fuel(pow36, 3);
    }
    assert(digit_value(small@[0]) == 35);
    assert(small@[0] == b'z');
    assert(small@[1] == b'0');
    assert(pow36(2) == 1296);
    assert(digit_value(small@[2]) == 1331int / 1296 % 36);
    assert(small@[2] == b'1');
    let top = id_digits(u128::MAX);
    assert(value(top@, 25) == u128::MAX);
    assert(base36_char(top@[24]));
}

}
