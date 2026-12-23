use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

/// Every byte is an ASCII decimal digit.
spec fn all_digits(s: Seq<u8>) -> bool {
    forall|i: int| 0 <= i < s.len() ==> 48 <= #[trigger] s[i] <= 57
}

/// The decimal value of a digit string, most significant digit first.
spec fn decimal(s: Seq<u8>) -> int
    decreases s.len(),
{
    if s.len() == 0 { 0 } else { decimal(s.drop_last()) * 10 + (s.last() - 48) }
}

/// The digits `u64::from_str` reads: after one leading `+` that is not the whole text.
spec fn digits(s: Seq<u8>) -> Seq<u8> {
    if s.len() > 1 && s[0] == 43 { s.subrange(1, s.len() as int) } else { s }
}

/// What `u64::from_str` makes of the text: its value when it is one or more
/// digits (after an optional `+`) that fit in u64, otherwise nothing.
spec fn from_str(s: Seq<u8>) -> Option<int> {
    let d = digits(s);
    if d.len() > 0 && all_digits(d) && decimal(d) <= u64::MAX { Some(decimal(d)) } else { None }
}

/// The swap asked for: the variable when it reads, else the setting, else 1024.
spec fn asked(env: Option<Seq<u8>>, configured: Option<u64>) -> int {
    match env {
        Some(t) if from_str(t) is Some => from_str(t)->Some_0,
        _ => match configured { Some(c) => c as int, None => 1024 },
    }
}

spec fn env_view(env: Option<&[u8]>) -> Option<Seq<u8>> {
    match env { Some(t) => Some(t@), None => None }
}

proof fn lemma_decimal_nonnegative(s: Seq<u8>)
    requires all_digits(s),
    ensures decimal(s) >= 0,
    decreases s.len(),
{
    if s.len() > 0 {
        assert(all_digits(s.drop_last())) by {
            assert forall|i: int| 0 <= i < s.drop_last().len() implies 48 <= #[trigger] s.drop_last()[i] <= 57 by {
                assert(s.drop_last()[i] == s[i]);
            }
        }
        lemma_decimal_nonnegative(s.drop_last());
        assert(48 <= s[s.len() - 1] <= 57);
    }
}

/// A digit string is worth at least any of its prefixes.
proof fn lemma_prefix_at_most(s: Seq<u8>, j: int)
    requires all_digits(s), 0 <= j <= s.len(),
    ensures decimal(s.subrange(0, j)) <= decimal(s),
    decreases s.len(),
{
    if j == s.len() {
        assert(s.subrange(0, j) =~= s);
    } else {
        let p = s.drop_last();
        assert(all_digits(p)) by {
            assert forall|i: int| 0 <= i < p.len() implies 48 <= #[trigger] p[i] <= 57 by {
                assert(p[i] == s[i]);
            }
        }
        lemma_prefix_at_most(p, j);
        assert(p.subrange(0, j) =~= s.subrange(0, j));
        lemma_decimal_nonnegative(p);
        assert(48 <= s[s.len() - 1] <= 57);
    }
}

/// One more digit: the prefix stays all digits and is worth ten times as much plus the digit.
proof fn lemma_digit_step(t: Seq<u8>, start: int, index: int, v: int)
    requires
        0 <= start <= index < t.len(),
        all_digits(t.subrange(start, index)),
        decimal(t.subrange(start, index)) == v,
        48 <= t[index] <= 57,
    ensures
        all_digits(t.subrange(start, index + 1)),
        decimal(t.subrange(start, index + 1)) == v * 10 + (t[index] - 48),
{
    let p = t.subrange(start, index + 1);
    let q = t.subrange(start, index);
    assert(p.drop_last() =~= q);
    assert(p.last() == t[index]);
    assert forall|i: int| 0 <= i < p.len() implies 48 <= #[trigger] p[i] <= 57 by {
        if i < q.len() {
            assert(p[i] == q[i]);
        }
    }
}

/// A byte that is no digit, or a digit that overflows, means u64::from_str reads nothing.
proof fn lemma_stop(t: Seq<u8>, start: int, index: int, v: int)
    requires
        0 <= start <= index < t.len(),
        all_digits(t.subrange(start, index)),
        decimal(t.subrange(start, index)) == v,
        !(48 <= t[index] <= 57) || v * 10 + (t[index] - 48) > u64::MAX,
    ensures
        !(all_digits(t.subrange(start, t.len() as int)) && decimal(t.subrange(start, t.len() as int)) <= u64::MAX),
{
    let ds = t.subrange(start, t.len() as int);
    let k = index - start;
    assert(ds[k] == t[index]);
    if 48 <= t[index] <= 57 && all_digits(ds) {
        lemma_digit_step(t, start, index, v);
        assert(ds.subrange(0, k + 1) =~= t.subrange(start, index + 1));
        lemma_prefix_at_most(ds, k + 1);
    }
}

/// The cap's value, written with a shift.
proof fn lemma_max()
    ensures MAX_SWAP_MIB == 16384,
{
    assert(16u64 << 10u64 == 16384u64) by (bit_vector);
}

fn swap_mib_from(env: Option<&[u8]>, configured: Option<u64>) -> (result: u64)
    ensures
        result as int == if asked(env_view(env), configured) < MAX_SWAP_MIB { asked(env_view(env), configured) } else { MAX_SWAP_MIB as int },
        result <= MAX_SWAP_MIB,
        MAX_SWAP_MIB == 16384,
{
/* EXECUTABLE_BODY */
}

fn main() {
    proof { lemma_max(); }
    let none = swap_mib_from(None, None);
    assert(none == 1024);
    let zero_setting = swap_mib_from(None, Some(0));
    assert(zero_setting == 0);
    let setting = swap_mib_from(None, Some(4096));
    assert(setting == 4096);
    let huge_setting = swap_mib_from(None, Some(1_073_741_824));
    assert(huge_setting == 16384);
    let five_twelve: [u8; 3] = [53, 49, 50];
    let r = swap_mib_from(Some(&five_twelve), Some(4096));
    assert(r == 512) by {
        reveal_with_fuel(decimal, 4);
        assert(five_twelve@.drop_last().drop_last().drop_last() =~= Seq::<u8>::empty());
        assert(five_twelve@.drop_last().drop_last() =~= seq![53u8]);
        assert(five_twelve@.drop_last() =~= seq![53u8, 49]);
    }
    let zero: [u8; 1] = [48];
    let r = swap_mib_from(Some(&zero), None);
    assert(r == 0) by {
        reveal_with_fuel(decimal, 2);
        assert(zero@[0] == 48);
        assert(all_digits(zero@));
        assert(zero@.drop_last() =~= Seq::<u8>::empty());
        assert(decimal(zero@) == 0);
    }
    let plus_one: [u8; 2] = [43, 49];
    let r = swap_mib_from(Some(&plus_one), None);
    assert(r == 1) by {
        reveal_with_fuel(decimal, 2);
        assert(plus_one@[0] == 43 && plus_one@[1] == 49);
        let d = digits(plus_one@);
        assert(d =~= seq![49u8]);
        assert(all_digits(d));
        assert(d.drop_last() =~= Seq::<u8>::empty());
        assert(decimal(d) == 1);
    }
    let plus: [u8; 1] = [43];
    let r = swap_mib_from(Some(&plus), Some(2048));
    assert(r == 2048) by {
        assert(!all_digits(plus@)) by { assert(plus@[0] == 43); }
    }
    let empty: [u8; 0] = [];
    let r = swap_mib_from(Some(&empty), Some(2048));
    assert(r == 2048);
    let minus_one: [u8; 2] = [45, 49];
    let r = swap_mib_from(Some(&minus_one), Some(2048));
    assert(r == 2048) by {
        assert(!all_digits(minus_one@)) by { assert(minus_one@[0] == 45); }
    }
    let lots: [u8; 4] = [108, 111, 116, 115];
    let r = swap_mib_from(Some(&lots), Some(2048));
    assert(r == 2048) by {
        assert(!all_digits(lots@)) by { assert(lots@[0] == 108); }
    }
}

}
