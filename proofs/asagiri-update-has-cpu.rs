use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

/// The big-endian u32 at `at` (`u32::from_be_bytes`).
spec fn be32(s: Seq<u8>, at: int) -> u32 {
    ((s[at] as u32) << 24u32) | ((s[at + 1] as u32) << 16u32) | ((s[at + 2] as u32) << 8u32) | (s[at + 3] as u32)
}

/// The little-endian u32 at `at` (`u32::from_le_bytes`).
spec fn le32(s: Seq<u8>, at: int) -> u32 {
    (s[at] as u32) | ((s[at + 1] as u32) << 8u32) | ((s[at + 2] as u32) << 16u32) | ((s[at + 3] as u32) << 24u32)
}

/// The fat_arch entry `j` (of `step` bytes, after the 8-byte header) lies inside
/// the bytes read and starts with the cputype `want`.
spec fn slice_is(s: Seq<u8>, want: u32, step: int, j: int) -> bool {
    8 + j * step + 4 <= s.len() && be32(s, 8 + j * step) == want
}

/// One of the first `n` fat_arch entries is a slice of `want`.
spec fn some_slice(s: Seq<u8>, want: u32, step: int, n: int) -> bool
    decreases n,
{
    if n <= 0 { false } else { some_slice(s, want, step, n - 1) || slice_is(s, want, step, n - 1) }
}

/// How many fat_arch entries are looked at: nfat_arch, at most 64; none when the
/// header is cut short.
spec fn slice_count(s: Seq<u8>) -> int {
    if s.len() < 8 { 0 } else if be32(s, 4) < 64 { be32(s, 4) as int } else { 64 }
}

/// The answer for every byte string and cputype.
spec fn has_cpu_spec(s: Seq<u8>, want: u32) -> bool {
    if s.len() < 4 {
        false
    } else if be32(s, 0) == 0xcffa_edfeu32 {
        s.len() >= 8 && le32(s, 4) == want
    } else if be32(s, 0) == 0xcafe_babeu32 {
        some_slice(s, want, 20, slice_count(s))
    } else if be32(s, 0) == 0xcafe_babfu32 {
        some_slice(s, want, 32, slice_count(s))
    } else {
        false
    }
}

proof fn lemma_be32(s: Seq<u8>, at: int, b0: u8, b1: u8, b2: u8, b3: u8, v: u32)
    requires
        0 <= at,
        at + 4 <= s.len(),
        s[at] == b0 && s[at + 1] == b1 && s[at + 2] == b2 && s[at + 3] == b3,
        (((b0 as u32) << 24u32) | ((b1 as u32) << 16u32) | ((b2 as u32) << 8u32) | (b3 as u32)) == v,
    ensures
        be32(s, at) == v,
{
}

proof fn lemma_le32(s: Seq<u8>, at: int, b0: u8, b1: u8, b2: u8, b3: u8, v: u32)
    requires
        0 <= at,
        at + 4 <= s.len(),
        s[at] == b0 && s[at + 1] == b1 && s[at + 2] == b2 && s[at + 3] == b3,
        ((b0 as u32) | ((b1 as u32) << 8u32) | ((b2 as u32) << 16u32) | ((b3 as u32) << 24u32)) == v,
    ensures
        le32(s, at) == v,
{
}

proof fn lemma_some_slice_grows(s: Seq<u8>, want: u32, step: int, m: int, n: int)
    requires
        0 <= m <= n,
        some_slice(s, want, step, m),
    ensures
        some_slice(s, want, step, n),
    decreases n - m,
{
    if m < n {
        lemma_some_slice_grows(s, want, step, m, n - 1);
    }
}

fn has_cpu(head: &[u8], want: u32) -> (result: bool)
    ensures
        result == has_cpu_spec(head@, want),
        head@.len() < 4 ==> !result,
        result && head@.len() >= 4 && be32(head@, 0) == 0xcffa_edfeu32 ==> head@.len() >= 8 && le32(head@, 4) == want,
        result && head@.len() >= 4 && be32(head@, 0) != 0xcffa_edfeu32 ==> be32(head@, 0) == 0xcafe_babeu32 || be32(head@, 0) == 0xcafe_babfu32,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let short: [u8; 3] = [0xcf, 0xfa, 0xed];
    let r1 = has_cpu(&short, 0x0100_000c);
    assert(!r1);
    // A thin arm64 binary: MH_MAGIC_64 then cputype 0x0100000c little-endian.
    let thin: [u8; 16] = [0xcf, 0xfa, 0xed, 0xfe, 0x0c, 0, 0, 0x01, 0, 0, 0, 0, 0, 0, 0, 0];
    proof {
        assert((((0xcfu8 as u32) << 24u32) | ((0xfau8 as u32) << 16u32) | ((0xedu8 as u32) << 8u32) | (0xfeu8 as u32)) == 0xcffa_edfeu32) by (compute);
        lemma_be32(thin@, 0, 0xcfu8, 0xfau8, 0xedu8, 0xfeu8, 0xcffa_edfeu32);
        assert(((0x0cu8 as u32) | ((0x00u8 as u32) << 8u32) | ((0x00u8 as u32) << 16u32) | ((0x01u8 as u32) << 24u32)) == 0x0100_000cu32) by (compute);
        lemma_le32(thin@, 4, 0x0cu8, 0x00u8, 0x00u8, 0x01u8, 0x0100_000cu32);
    }
    let r2 = has_cpu(&thin, 0x0100_000c);
    assert(r2);
    let r3 = has_cpu(&thin, 0x0100_0007);
    assert(!r3);
    // MH_MAGIC_64 cut before its cputype.
    let thin_cut: [u8; 6] = [0xcf, 0xfa, 0xed, 0xfe, 0x0c, 0];
    proof {
        assert((((0xcfu8 as u32) << 24u32) | ((0xfau8 as u32) << 16u32) | ((0xedu8 as u32) << 8u32) | (0xfeu8 as u32)) == 0xcffa_edfeu32) by (compute);
        lemma_be32(thin_cut@, 0, 0xcfu8, 0xfau8, 0xedu8, 0xfeu8, 0xcffa_edfeu32);
    }
    let r4 = has_cpu(&thin_cut, 0x0100_000c);
    assert(!r4);
    // Universal, two 20-byte entries: x86_64 (0x01000007) then arm64 (0x0100000c).
    let fat: [u8; 48] = [
        0xca, 0xfe, 0xba, 0xbe, 0, 0, 0, 2,
        0x01, 0, 0, 0x07, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0x01, 0, 0, 0x0c, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    ];
    proof {
        assert((((0xcau8 as u32) << 24u32) | ((0xfeu8 as u32) << 16u32) | ((0xbau8 as u32) << 8u32) | (0xbeu8 as u32)) == 0xcafe_babeu32) by (compute);
        lemma_be32(fat@, 0, 0xcau8, 0xfeu8, 0xbau8, 0xbeu8, 0xcafe_babeu32);
        assert((((0x00u8 as u32) << 24u32) | ((0x00u8 as u32) << 16u32) | ((0x00u8 as u32) << 8u32) | (0x02u8 as u32)) == 2u32) by (compute);
        lemma_be32(fat@, 4, 0x00u8, 0x00u8, 0x00u8, 0x02u8, 2u32);
        assert((((0x01u8 as u32) << 24u32) | ((0x00u8 as u32) << 16u32) | ((0x00u8 as u32) << 8u32) | (0x07u8 as u32)) == 0x0100_0007u32) by (compute);
        lemma_be32(fat@, 8, 0x01u8, 0x00u8, 0x00u8, 0x07u8, 0x0100_0007u32);
        assert((((0x01u8 as u32) << 24u32) | ((0x00u8 as u32) << 16u32) | ((0x00u8 as u32) << 8u32) | (0x0cu8 as u32)) == 0x0100_000cu32) by (compute);
        lemma_be32(fat@, 28, 0x01u8, 0x00u8, 0x00u8, 0x0cu8, 0x0100_000cu32);
        assert(slice_count(fat@) == 2);
        assert(slice_is(fat@, 0x0100_000cu32, 20, 1));
        assert(slice_is(fat@, 0x0100_0007u32, 20, 0));
        reveal_with_fuel(some_slice, 3);
    }
    let r5 = has_cpu(&fat, 0x0100_000c);
    assert(r5);
    let r6 = has_cpu(&fat, 0x0100_0007);
    assert(r6);
    proof {
        assert(!slice_is(fat@, 0x0100_0008u32, 20, 0));
        assert(!slice_is(fat@, 0x0100_0008u32, 20, 1));
        reveal_with_fuel(some_slice, 3);
    }
    let r7 = has_cpu(&fat, 0x0100_0008);
    assert(!r7);
    // The same header cut after the first entry's cputype: the arm64 entry is not read.
    let fat_cut: [u8; 12] = [0xca, 0xfe, 0xba, 0xbe, 0, 0, 0, 2, 0x01, 0, 0, 0x07];
    proof {
        assert((((0xcau8 as u32) << 24u32) | ((0xfeu8 as u32) << 16u32) | ((0xbau8 as u32) << 8u32) | (0xbeu8 as u32)) == 0xcafe_babeu32) by (compute);
        lemma_be32(fat_cut@, 0, 0xcau8, 0xfeu8, 0xbau8, 0xbeu8, 0xcafe_babeu32);
        assert((((0x00u8 as u32) << 24u32) | ((0x00u8 as u32) << 16u32) | ((0x00u8 as u32) << 8u32) | (0x02u8 as u32)) == 2u32) by (compute);
        lemma_be32(fat_cut@, 4, 0x00u8, 0x00u8, 0x00u8, 0x02u8, 2u32);
        assert((((0x01u8 as u32) << 24u32) | ((0x00u8 as u32) << 16u32) | ((0x00u8 as u32) << 8u32) | (0x07u8 as u32)) == 0x0100_0007u32) by (compute);
        lemma_be32(fat_cut@, 8, 0x01u8, 0x00u8, 0x00u8, 0x07u8, 0x0100_0007u32);
        assert(slice_count(fat_cut@) == 2);
        assert(!slice_is(fat_cut@, 0x0100_000cu32, 20, 0));
        assert(!slice_is(fat_cut@, 0x0100_000cu32, 20, 1));
        reveal_with_fuel(some_slice, 3);
    }
    let r8 = has_cpu(&fat_cut, 0x0100_000c);
    assert(!r8);
    // A 64-bit universal header with one 32-byte entry.
    let fat64: [u8; 12] = [0xca, 0xfe, 0xba, 0xbf, 0, 0, 0, 1, 0x01, 0, 0, 0x0c];
    proof {
        assert((((0xcau8 as u32) << 24u32) | ((0xfeu8 as u32) << 16u32) | ((0xbau8 as u32) << 8u32) | (0xbfu8 as u32)) == 0xcafe_babfu32) by (compute);
        lemma_be32(fat64@, 0, 0xcau8, 0xfeu8, 0xbau8, 0xbfu8, 0xcafe_babfu32);
        assert((((0x00u8 as u32) << 24u32) | ((0x00u8 as u32) << 16u32) | ((0x00u8 as u32) << 8u32) | (0x01u8 as u32)) == 1u32) by (compute);
        lemma_be32(fat64@, 4, 0x00u8, 0x00u8, 0x00u8, 0x01u8, 1u32);
        assert((((0x01u8 as u32) << 24u32) | ((0x00u8 as u32) << 16u32) | ((0x00u8 as u32) << 8u32) | (0x0cu8 as u32)) == 0x0100_000cu32) by (compute);
        lemma_be32(fat64@, 8, 0x01u8, 0x00u8, 0x00u8, 0x0cu8, 0x0100_000cu32);
        assert(slice_count(fat64@) == 1);
        assert(slice_is(fat64@, 0x0100_000cu32, 32, 0));
        reveal_with_fuel(some_slice, 2);
    }
    let r9 = has_cpu(&fat64, 0x0100_000c);
    assert(r9);
    // A shell script.
    let script: [u8; 10] = [0x23, 0x21, 0x2f, 0x62, 0x69, 0x6e, 0x2f, 0x73, 0x68, 0x0a];
    proof {
        assert((((0x23u8 as u32) << 24u32) | ((0x21u8 as u32) << 16u32) | ((0x2fu8 as u32) << 8u32) | (0x62u8 as u32)) == 0x2321_2f62u32) by (compute);
        lemma_be32(script@, 0, 0x23u8, 0x21u8, 0x2fu8, 0x62u8, 0x2321_2f62u32);
    }
    let r10 = has_cpu(&script, 0x0100_000c);
    assert(!r10);
}

}
