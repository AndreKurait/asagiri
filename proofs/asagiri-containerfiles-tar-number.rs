use vstd::prelude::*;

verus! {

spec fn pad(b: u8) -> bool {
    b == 0u8 || b == 32u8
}

// Whether f[start..end] is f with every leading and trailing NUL or space
// removed: all bytes outside it are padding, and it starts and ends on a
// byte that is not (or is empty when f is all padding).
spec fn trimmed(f: Seq<u8>, start: int, end: int) -> bool {
    &&& 0 <= start <= end <= f.len()
    &&& forall|k: int| 0 <= k < start ==> pad(#[trigger] f[k])
    &&& forall|k: int| end <= k < f.len() ==> pad(#[trigger] f[k])
    &&& (start == f.len() || !pad(f[start]))
    &&& (end == start || !pad(f[end - 1]))
}

// The big-endian base-256 value of f[0..end] with the top bit of f[0]
// cleared; None once it is past u64::MAX.
spec fn base256(f: Seq<u8>, end: int) -> Option<int>
    decreases end,
{
    if end <= 1 {
        Some((f[0] & 0x7f) as int)
    } else {
        match base256(f, end - 1) {
            None => None,
            Some(previous) => {
                let next = previous * 256 + f[end - 1] as int;
                if next > u64::MAX { None } else { Some(next) }
            },
        }
    }
}

// The octal value of f[start..end]: None on any byte that is not '0'..='7'
// (so a sign or inner padding too) or once it is past u64::MAX. Empty is 0.
spec fn octal(f: Seq<u8>, start: int, end: int) -> Option<int>
    decreases end - start,
{
    if end <= start {
        Some(0)
    } else {
        match octal(f, start, end - 1) {
            None => None,
            Some(previous) => {
                let b = f[end - 1];
                let next = previous * 8 + (b as int - 48);
                if b < 48u8 || b > 55u8 || next > u64::MAX { None } else { Some(next) }
            },
        }
    }
}

spec fn same(result: Option<u64>, value: Option<int>) -> bool {
    match result {
        Some(n) => value == Some(n as int),
        None => value is None,
    }
}

spec fn high(f: Seq<u8>) -> bool {
    f.len() > 0 && f[0] & 0x80 != 0
}

proof fn base256_rejected_stays(f: Seq<u8>, at: int, end: int)
    requires
        1 <= at <= end,
        base256(f, at) is None,
    ensures base256(f, end) is None,
    decreases end - at,
{
    if at < end {
        base256_rejected_stays(f, at, end - 1);
    }
}

proof fn octal_rejected_stays(f: Seq<u8>, start: int, at: int, end: int)
    requires
        start <= at <= end,
        octal(f, start, at) is None,
    ensures octal(f, start, end) is None,
    decreases end - at,
{
    if at < end {
        octal_rejected_stays(f, start, at, end - 1);
    }
}

fn tar_number(f: &[u8]) -> (result: Option<u64>)
    ensures
        high(f@) ==> same(result, base256(f@, f@.len() as int)),
        !high(f@) ==> exists|s: int, e: int| trimmed(f@, s, e),
        !high(f@) ==> forall|s: int, e: int| #[trigger] trimmed(f@, s, e) ==> same(result, octal(f@, s, e)),
{
/* EXECUTABLE_BODY */
}

// The witnesses' values, one digit at a time (instead of unfolding octal and base256 12 deep
// in main, which ran out of the solver's resource limit at 30% of the default budget on x86-64 Linux).
proof fn witness_three(f: Seq<u8>)
    requires f == seq![48u8, 48u8, 48u8, 48u8, 48u8, 48u8, 48u8, 48u8, 48u8, 48u8, 51u8, 0u8],
    ensures
        trimmed(f, 0, 11),
        octal(f, 0, 11) == Some(3int),
{
    assert(octal(f, 0, 0) == Some(0int));
    assert(octal(f, 0, 1) == Some(0int));
    assert(octal(f, 0, 2) == Some(0int));
    assert(octal(f, 0, 3) == Some(0int));
    assert(octal(f, 0, 4) == Some(0int));
    assert(octal(f, 0, 5) == Some(0int));
    assert(octal(f, 0, 6) == Some(0int));
    assert(octal(f, 0, 7) == Some(0int));
    assert(octal(f, 0, 8) == Some(0int));
    assert(octal(f, 0, 9) == Some(0int));
    assert(octal(f, 0, 10) == Some(0int));
    assert(octal(f, 0, 11) == Some(3int));
}

proof fn witness_fifteen(f: Seq<u8>)
    requires f == seq![32u8, 32u8, 32u8, 32u8, 32u8, 49u8, 55u8, 32u8, 0u8, 0u8, 0u8, 0u8],
    ensures
        trimmed(f, 5, 7),
        octal(f, 5, 7) == Some(15int),
{
    assert(octal(f, 5, 5) == Some(0int));
    assert(octal(f, 5, 6) == Some(1int));
    assert(octal(f, 5, 7) == Some(15int));
}

proof fn witness_nine(f: Seq<u8>)
    requires f == seq![48u8, 48u8, 48u8, 48u8, 48u8, 48u8, 48u8, 48u8, 48u8, 57u8, 0u8, 0u8],
    ensures
        trimmed(f, 0, 10),
        octal(f, 0, 10) is None,
{
    assert(octal(f, 0, 0) == Some(0int));
    assert(octal(f, 0, 1) == Some(0int));
    assert(octal(f, 0, 2) == Some(0int));
    assert(octal(f, 0, 3) == Some(0int));
    assert(octal(f, 0, 4) == Some(0int));
    assert(octal(f, 0, 5) == Some(0int));
    assert(octal(f, 0, 6) == Some(0int));
    assert(octal(f, 0, 7) == Some(0int));
    assert(octal(f, 0, 8) == Some(0int));
    assert(octal(f, 0, 9) == Some(0int));
    assert(octal(f, 0, 10) is None);
}

proof fn witness_plus(f: Seq<u8>)
    requires f == seq![43u8, 49u8, 55u8, 0u8],
    ensures
        trimmed(f, 0, 3),
        octal(f, 0, 3) is None,
{
    assert(octal(f, 0, 0) == Some(0int));
    assert(octal(f, 0, 1) is None);
    assert(octal(f, 0, 2) is None);
    assert(octal(f, 0, 3) is None);
}

proof fn witness_inner(f: Seq<u8>)
    requires f == seq![49u8, 32u8, 55u8],
    ensures
        trimmed(f, 0, 3),
        octal(f, 0, 3) is None,
{
    assert(octal(f, 0, 0) == Some(0int));
    assert(octal(f, 0, 1) == Some(1int));
    assert(octal(f, 0, 2) is None);
    assert(octal(f, 0, 3) is None);
}

proof fn witness_big(f: Seq<u8>)
    requires f == seq![128u8, 0u8, 0u8, 0u8, 0u8, 0u8, 0u8, 4u8, 0u8, 0u8, 0u8, 0u8],
    ensures base256(f, 12) == Some(17179869184int),
{
    assert(0x80u8 & 0x7f == 0) by (bit_vector);
    assert(base256(f, 1) == Some(0int));
    assert(base256(f, 2) == Some(0int));
    assert(base256(f, 3) == Some(0int));
    assert(base256(f, 4) == Some(0int));
    assert(base256(f, 5) == Some(0int));
    assert(base256(f, 6) == Some(0int));
    assert(base256(f, 7) == Some(0int));
    assert(base256(f, 8) == Some(4int));
    assert(base256(f, 9) == Some(1024int));
    assert(base256(f, 10) == Some(262144int));
    assert(base256(f, 11) == Some(67108864int));
    assert(base256(f, 12) == Some(17179869184int));
}

proof fn witness_huge(f: Seq<u8>)
    requires f == seq![129u8, 0u8, 0u8, 0u8, 0u8, 0u8, 0u8, 0u8, 0u8],
    ensures base256(f, 9) is None,
{
    assert(0x81u8 & 0x7f == 1) by (bit_vector);
    assert(base256(f, 1) == Some(1int));
    assert(base256(f, 2) == Some(256int));
    assert(base256(f, 3) == Some(65536int));
    assert(base256(f, 4) == Some(16777216int));
    assert(base256(f, 5) == Some(4294967296int));
    assert(base256(f, 6) == Some(1099511627776int));
    assert(base256(f, 7) == Some(281474976710656int));
    assert(base256(f, 8) == Some(72057594037927936int));
    assert(base256(f, 9) is None);
}

// The witnesses get a prover of their own: checked after a rejected body in the same solver,
// they ran out of its resource limit at 30% of the default budget on x86-64 Linux.
#[verifier::spinoff_prover]
fn main() {
    assert(48u8 & 0x80 == 0) by (bit_vector);
    assert(32u8 & 0x80 == 0) by (bit_vector);
    assert(0u8 & 0x80 == 0) by (bit_vector);
    assert(43u8 & 0x80 == 0) by (bit_vector);
    assert(49u8 & 0x80 == 0) by (bit_vector);
    let three: [u8; 12] = [48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 51, 0];
    let r = tar_number(&three);
    proof { witness_three(three@); }
    assert(r == Some(3u64));

    let fifteen: [u8; 12] = [32, 32, 32, 32, 32, 49, 55, 32, 0, 0, 0, 0];
    let r = tar_number(&fifteen);
    proof { witness_fifteen(fifteen@); }
    assert(r == Some(15u64));

    let zero: [u8; 12] = [0; 12];
    let r = tar_number(&zero);
    assert(trimmed(zero@, 12, 12));
    assert(r == Some(0u64));

    let empty: [u8; 0] = [];
    let r = tar_number(&empty);
    assert(trimmed(empty@, 0, 0));
    assert(r == Some(0u64));

    let nine: [u8; 12] = [48, 48, 48, 48, 48, 48, 48, 48, 48, 57, 0, 0];
    let r = tar_number(&nine);
    proof { witness_nine(nine@); }
    assert(r is None);

    let plus: [u8; 4] = [43, 49, 55, 0];
    let r = tar_number(&plus);
    proof { witness_plus(plus@); }
    assert(r is None);

    let inner: [u8; 3] = [49, 32, 55];
    let r = tar_number(&inner);
    proof { witness_inner(inner@); }
    assert(r is None);

    let big: [u8; 12] = [0x80, 0, 0, 0, 0, 0, 0, 0x04, 0, 0, 0, 0];
    let r = tar_number(&big);
    assert(0x80u8 & 0x80 != 0) by (bit_vector);
    proof { witness_big(big@); }
    assert(r == Some(17_179_869_184u64));

    let huge: [u8; 9] = [0x81, 0, 0, 0, 0, 0, 0, 0, 0];
    let r = tar_number(&huge);
    assert(0x81u8 & 0x80 != 0) by (bit_vector);
    proof { witness_huge(huge@); }
    assert(r is None);
}

}
