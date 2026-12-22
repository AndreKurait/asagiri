use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

/// The 4-byte big-endian number at `at`.
spec fn be32(b: Seq<u8>, at: int) -> int {
    b[at] as int * 0x100_0000 + b[at + 1] as int * 0x1_0000 + b[at + 2] as int * 0x100 + b[at + 3] as int
}

/// One length-prefixed field at `at`: where its bytes start and how many
/// there are, or why it does not fit in the block.
spec fn field(b: Seq<u8>, at: int) -> Result<(int, int), Fault> {
    if b.len() - at < 4 {
        Err(Fault::Short)
    } else if b.len() - (at + 4) < be32(b, at) {
        Err(Fault::Malformed)
    } else {
        Ok((at + 4, be32(b, at)))
    }
}

/// The first `k` (name, value) pairs after the count, and the offset after
/// them; or the first field that does not fit.
#[verifier::opaque]
spec fn pairs(b: Seq<u8>, k: nat) -> Result<(Seq<(usize, usize, usize, usize)>, int), Fault>
    decreases k,
{
    if k == 0 {
        Ok((Seq::empty(), 4))
    } else {
        match pairs(b, (k - 1) as nat) {
            Err(e) => Err(e),
            Ok((ps, at)) => match field(b, at) {
                Err(e) => Err(e),
                Ok((ks, kl)) => match field(b, ks + kl) {
                    Err(e) => Err(e),
                    Ok((vs, vl)) => Ok((ps.push((ks as usize, kl as usize, vs as usize, vl as usize)), vs + vl)),
                },
            },
        }
    }
}

/// The whole block: the count, at most MAX_HEADER_COUNT, then that many pairs.
spec fn scan(b: Seq<u8>) -> Result<Seq<(usize, usize, usize, usize)>, Fault> {
    if b.len() < 4 {
        Err(Fault::Short)
    } else if be32(b, 0) > MAX_HEADER_COUNT {
        Err(Fault::Malformed)
    } else {
        match pairs(b, be32(b, 0) as nat) {
            Err(e) => Err(e),
            Ok((ps, _)) => Ok(ps),
        }
    }
}

/// Pair `j` of `v`: the name starts 8 bytes into the block or 4 bytes after
/// the previous value, each length is the 4-byte field before its bytes, the
/// value's length field follows the name, and the value ends by `end`.
spec fn placed(b: Seq<u8>, v: Seq<(usize, usize, usize, usize)>, j: int, end: int) -> bool {
    &&& v[j].0 as int == if j == 0 { 8 } else { v[j - 1].2 + v[j - 1].3 + 4 }
    &&& be32(b, v[j].0 - 4) == v[j].1
    &&& v[j].2 == v[j].0 + v[j].1 + 4
    &&& be32(b, v[j].2 - 4) == v[j].3
    &&& v[j].2 + v[j].3 <= end
}

/// A field that does not fit stops the scan for good.
proof fn lemma_sticks(b: Seq<u8>, k: nat, m: nat)
    requires
        k <= m,
        pairs(b, k) is Err,
    ensures
        pairs(b, m) == pairs(b, k),
    decreases m - k,
{
    if k < m {
        lemma_sticks(b, k, (m - 1) as nat);
        reveal_with_fuel(pairs, 1);
    }
}

/// Pair `i` (of `n`) fails at its name.
proof fn lemma_name_fails(b: Seq<u8>, i: nat, n: nat, ps: Seq<(usize, usize, usize, usize)>, at: int, e: Fault)
    requires
        i < n,
        pairs(b, i) == Ok::<(Seq<(usize, usize, usize, usize)>, int), Fault>((ps, at)),
        field(b, at) == Err::<(int, int), Fault>(e),
    ensures
        pairs(b, n) == Err::<(Seq<(usize, usize, usize, usize)>, int), Fault>(e),
{
    reveal_with_fuel(pairs, 1);
    assert(pairs(b, i + 1) == Err::<(Seq<(usize, usize, usize, usize)>, int), Fault>(e));
    lemma_sticks(b, i + 1, n);
}

/// Pair `i` (of `n`) fails at its value.
proof fn lemma_value_fails(b: Seq<u8>, i: nat, n: nat, ps: Seq<(usize, usize, usize, usize)>, at: int, ks: int, kl: int, e: Fault)
    requires
        i < n,
        pairs(b, i) == Ok::<(Seq<(usize, usize, usize, usize)>, int), Fault>((ps, at)),
        field(b, at) == Ok::<(int, int), Fault>((ks, kl)),
        field(b, ks + kl) == Err::<(int, int), Fault>(e),
    ensures
        pairs(b, n) == Err::<(Seq<(usize, usize, usize, usize)>, int), Fault>(e),
{
    reveal_with_fuel(pairs, 1);
    assert(pairs(b, i + 1) == Err::<(Seq<(usize, usize, usize, usize)>, int), Fault>(e));
    lemma_sticks(b, i + 1, n);
}

/// Pair `i` fits: the scan of `i + 1` pairs adds it.
proof fn lemma_pair_fits(b: Seq<u8>, i: nat, ps: Seq<(usize, usize, usize, usize)>, at: int, ks: int, kl: int, vs: int, vl: int)
    requires
        pairs(b, i) == Ok::<(Seq<(usize, usize, usize, usize)>, int), Fault>((ps, at)),
        field(b, at) == Ok::<(int, int), Fault>((ks, kl)),
        field(b, ks + kl) == Ok::<(int, int), Fault>((vs, vl)),
    ensures
        pairs(b, i + 1) == Ok::<(Seq<(usize, usize, usize, usize)>, int), Fault>(
            (ps.push((ks as usize, kl as usize, vs as usize, vl as usize)), vs + vl)),
{
    reveal_with_fuel(pairs, 1);
}

proof fn lemma_no_pairs(b: Seq<u8>)
    ensures
        pairs(b, 0) == Ok::<(Seq<(usize, usize, usize, usize)>, int), Fault>((Seq::empty(), 4)),
{
    reveal_with_fuel(pairs, 1);
}

fn scan_headers(b: &[u8]) -> (result: Result<Vec<(usize, usize, usize, usize)>, Fault>)
    ensures
        match result {
            Ok(v) => scan(b@) == Ok::<Seq<(usize, usize, usize, usize)>, Fault>(v@),
            Err(e) => scan(b@) == Err::<Seq<(usize, usize, usize, usize)>, Fault>(e),
        },
        result matches Ok(v) ==> b@.len() >= 4 && v@.len() == be32(b@, 0) && v@.len() <= MAX_HEADER_COUNT,
        result matches Ok(v) ==> forall|j: int| 0 <= j < v@.len() ==> #[trigger] placed(b@, v@, j, b@.len() as int),
{
/* EXECUTABLE_BODY */
}

fn main() {
    let empty: [u8; 0] = [];
    let r = scan_headers(&empty);
    assert(r == Err::<Vec<(usize, usize, usize, usize)>, Fault>(Fault::Short));
    // No headers, and a trailing byte.
    let none: [u8; 5] = [0, 0, 0, 0, 9];
    let r = scan_headers(&none);
    proof {
        lemma_no_pairs(none@);
    }
    match r {
        Ok(v) => assert(v@.len() == 0),
        Err(_) => assert(false),
    }
    // 65 headers are too many, before any is read.
    let many: [u8; 4] = [0, 0, 0, 65];
    let r = scan_headers(&many);
    assert(r == Err::<Vec<(usize, usize, usize, usize)>, Fault>(Fault::Malformed));
}

/// One pair: "a" = "bc".
fn witness_pair() {
    let one: [u8; 15] = [0, 0, 0, 1, 0, 0, 0, 1, 97, 0, 0, 0, 2, 98, 99];
    let r = scan_headers(&one);
    proof {
        lemma_no_pairs(one@);
        assert(field(one@, 4) == Ok::<(int, int), Fault>((8, 1)));
        assert(field(one@, 9) == Ok::<(int, int), Fault>((13, 2)));
        lemma_pair_fits(one@, 0, Seq::empty(), 4, 8, 1, 13, 2);
    }
    match r {
        Ok(v) => {
            assert(v@.len() == 1);
            assert(v@[0] == (8usize, 1usize, 13usize, 2usize));
        },
        Err(_) => assert(false),
    }
}

/// Fields that run past the block, the largest length included.
fn witness_cut() {
    // The value runs one byte past the block.
    let cut: [u8; 14] = [0, 0, 0, 1, 0, 0, 0, 1, 97, 0, 0, 0, 2, 98];
    let r = scan_headers(&cut);
    proof {
        lemma_no_pairs(cut@);
        assert(field(cut@, 4) == Ok::<(int, int), Fault>((8, 1)));
        assert(field(cut@, 9) == Err::<(int, int), Fault>(Fault::Malformed));
        lemma_value_fails(cut@, 0, 1, Seq::empty(), 4, 8, 1, Fault::Malformed);
    }
    assert(r == Err::<Vec<(usize, usize, usize, usize)>, Fault>(Fault::Malformed));
    // The value's length field is cut short.
    let short: [u8; 11] = [0, 0, 0, 1, 0, 0, 0, 1, 97, 0, 0];
    let r = scan_headers(&short);
    proof {
        lemma_no_pairs(short@);
        assert(field(short@, 4) == Ok::<(int, int), Fault>((8, 1)));
        assert(field(short@, 9) == Err::<(int, int), Fault>(Fault::Short));
        lemma_value_fails(short@, 0, 1, Seq::empty(), 4, 8, 1, Fault::Short);
    }
    assert(r == Err::<Vec<(usize, usize, usize, usize)>, Fault>(Fault::Short));
    // A name length of 2^32 - 1 does not wrap.
    let huge: [u8; 9] = [0, 0, 0, 1, 0xff, 0xff, 0xff, 0xff, 0];
    let r = scan_headers(&huge);
    proof {
        lemma_no_pairs(huge@);
        assert(field(huge@, 4) == Err::<(int, int), Fault>(Fault::Malformed));
        lemma_name_fails(huge@, 0, 1, Seq::empty(), 4, Fault::Malformed);
    }
    assert(r == Err::<Vec<(usize, usize, usize, usize)>, Fault>(Fault::Malformed));
}

}
