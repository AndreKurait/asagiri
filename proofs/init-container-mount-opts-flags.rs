use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// Where the comma-separated word starting at `i` ends (`str::split(',')`).
spec fn word_end(s: Seq<u8>, i: int) -> int
    decreases s.len() - i,
{
    if i < 0 || i >= s.len() {
        s.len() as int
    } else if s[i] == 0x2cu8 {
        i
    } else {
        word_end(s, i + 1)
    }
}

proof fn word_end_bounds(s: Seq<u8>, i: int)
    requires
        0 <= i <= s.len(),
    ensures
        i <= word_end(s, i) <= s.len(),
        word_end(s, i) < s.len() ==> s[word_end(s, i)] == 0x2cu8,
    decreases s.len() - i,
{
    if i < s.len() && s[i] != 0x2cu8 {
        word_end_bounds(s, i + 1);
    }
}

// Linux's flag for one mountinfo option word; 0 for any other word.
spec fn word_flag(w: Seq<u8>) -> u64 {
    if w =~= seq![b'n', b'o', b's', b'u', b'i', b'd'] {
        0x2
    } else if w =~= seq![b'n', b'o', b'd', b'e', b'v'] {
        0x4
    } else if w =~= seq![b'n', b'o', b'e', b'x', b'e', b'c'] {
        0x8
    } else if w =~= seq![b'n', b'o', b'a', b't', b'i', b'm', b'e'] {
        0x400
    } else if w =~= seq![b'n', b'o', b'd', b'i', b'r', b'a', b't', b'i', b'm', b'e'] {
        0x800
    } else if w =~= seq![b'r', b'e', b'l', b'a', b't', b'i', b'm', b'e'] {
        0x20_0000
    } else if w =~= seq![b's', b't', b'r', b'i', b'c', b't', b'a', b't', b'i', b'm', b'e'] {
        0x100_0000
    } else {
        0
    }
}

// The OR of the flags of the words from the one starting at `i` to the last.
spec fn flags_from(s: Seq<u8>, i: int) -> u64
    decreases s.len() - i,
{
    if i < 0 || i > s.len() {
        0
    } else {
        let e = word_end(s, i);
        let f = word_flag(s.subrange(i, e));
        if e >= s.len() || e < i {
            // (e < i never holds: it only makes the termination evident.)
            f
        } else {
            f | flags_from(s, e + 1)
        }
    }
}

// MS_NOSUID | MS_NODEV | MS_NOEXEC | MS_NOATIME | MS_NODIRATIME | MS_RELATIME | MS_STRICTATIME.
spec fn known(f: u64) -> bool {
    f & !0x120_0c0eu64 == 0
}

proof fn or_assoc(a: u64, b: u64, c: u64)
    ensures
        (a | b) | c == a | (b | c),
{
    assert((a | b) | c == a | (b | c)) by (bit_vector);
}

proof fn word_flag_known(w: Seq<u8>)
    ensures
        known(word_flag(w)),
{
    assert(0x2u64 & !0x120_0c0eu64 == 0 && 0x4u64 & !0x120_0c0eu64 == 0 && 0x8u64 & !0x120_0c0eu64 == 0
        && 0x400u64 & !0x120_0c0eu64 == 0 && 0x800u64 & !0x120_0c0eu64 == 0 && 0x20_0000u64 & !0x120_0c0eu64 == 0
        && 0x100_0000u64 & !0x120_0c0eu64 == 0 && 0u64 & !0x120_0c0eu64 == 0) by (bit_vector);
}

proof fn or_zero(a: u64)
    ensures
        a | 0u64 == a,
{
    assert(a | 0u64 == a) by (bit_vector);
}

proof fn zero_or(a: u64)
    ensures
        0u64 | a == a,
{
    assert(0u64 | a == a) by (bit_vector);
}

proof fn or_known(f: u64, g: u64)
    requires
        known(f),
        known(g),
    ensures
        known(f | g),
{
    assert((f | g) & !0x120_0c0eu64 == 0) by (bit_vector)
        requires
            f & !0x120_0c0eu64 == 0,
            g & !0x120_0c0eu64 == 0;
}

proof fn flags_from_known(s: Seq<u8>, i: int)
    ensures
        known(flags_from(s, i)),
    decreases s.len() - i,
{
    assert(0u64 & !0x120_0c0eu64 == 0) by (bit_vector);
    if !(i < 0 || i > s.len()) {
        let e = word_end(s, i);
        word_end_bounds(s, i);
        word_flag_known(s.subrange(i, e));
        if !(e >= s.len() || e < i) {
            flags_from_known(s, e + 1);
            or_known(word_flag(s.subrange(i, e)), flags_from(s, e + 1));
        }
    }
}

fn mount_opts_bits(opts: &[u8]) -> (result: u64)
    ensures
        // The OR of the flags of every comma-separated word, whatever their order.
        result == flags_from(opts@, 0),
        // No bit but the seven flags.
        known(result),
{
/* EXECUTABLE_BODY */
}

fn main() {
    // The test's mountinfo options: rw adds nothing.
    let o: [u8; 50] = [b'r', b'w', b',', b'n', b'o', b's', b'u', b'i', b'd', b',', b'n', b'o', b'd', b'e', b'v', b',', b'n', b'o', b'e', b'x', b'e', b'c', b',', b'r', b'e', b'l', b'a', b't', b'i', b'm', b'e', b',', b'n', b'o', b'a', b't', b'i', b'm', b'e', b',', b'n', b'o', b'd', b'i', b'r', b'a', b't', b'i', b'm', b'e'];
    assert(o@ =~= seq![b'r', b'w', b',', b'n', b'o', b's', b'u', b'i', b'd', b',', b'n', b'o', b'd', b'e', b'v', b',', b'n', b'o', b'e', b'x', b'e', b'c', b',', b'r', b'e', b'l', b'a', b't', b'i', b'm', b'e', b',', b'n', b'o', b'a', b't', b'i', b'm', b'e', b',', b'n', b'o', b'd', b'i', b'r', b'a', b't', b'i', b'm', b'e']);
    assert(flags_from(seq![b'r', b'w', b',', b'n', b'o', b's', b'u', b'i', b'd', b',', b'n', b'o', b'd', b'e', b'v', b',', b'n', b'o', b'e', b'x', b'e', b'c', b',', b'r', b'e', b'l', b'a', b't', b'i', b'm', b'e', b',', b'n', b'o', b'a', b't', b'i', b'm', b'e', b',', b'n', b'o', b'd', b'i', b'r', b'a', b't', b'i', b'm', b'e'], 0) == 0x20_0c0eu64) by (compute);
    let r = mount_opts_bits(&o);
    assert(r == 0x20_0c0eu64);
    // strictatime alone; a prefix or a longer word is no flag.
    let o: [u8; 25] = [b's', b't', b'r', b'i', b'c', b't', b'a', b't', b'i', b'm', b'e', b',', b'n', b'o', b's', b'u', b'i', b'd', b'x', b',', b'n', b'o', b'd', b'e', b'v'];
    assert(o@ =~= seq![b's', b't', b'r', b'i', b'c', b't', b'a', b't', b'i', b'm', b'e', b',', b'n', b'o', b's', b'u', b'i', b'd', b'x', b',', b'n', b'o', b'd', b'e', b'v']);
    assert(flags_from(seq![b's', b't', b'r', b'i', b'c', b't', b'a', b't', b'i', b'm', b'e', b',', b'n', b'o', b's', b'u', b'i', b'd', b'x', b',', b'n', b'o', b'd', b'e', b'v'], 0) == 0x100_0004u64) by (compute);
    let r = mount_opts_bits(&o);
    assert(r == 0x100_0004u64);
    // Empty words, a trailing comma and an unknown word.
    let o: [u8; 11] = [b',', b',', b'n', b'o', b'e', b'x', b'e', b'c', b',', b'r', b'o'];
    assert(o@ =~= seq![b',', b',', b'n', b'o', b'e', b'x', b'e', b'c', b',', b'r', b'o']);
    assert(flags_from(seq![b',', b',', b'n', b'o', b'e', b'x', b'e', b'c', b',', b'r', b'o'], 0) == 0x8u64) by (compute);
    let r = mount_opts_bits(&o);
    assert(r == 0x8u64);
    let o: [u8; 6] = [b'n', b'o', b'd', b'e', b'v', b','];
    assert(o@ =~= seq![b'n', b'o', b'd', b'e', b'v', b',']);
    assert(flags_from(seq![b'n', b'o', b'd', b'e', b'v', b','], 0) == 0x4u64) by (compute);
    let r = mount_opts_bits(&o);
    assert(r == 0x4u64);
    let o: [u8; 0] = [];
    assert(flags_from(o@, 0) == 0u64) by {
        assert(o@ =~= Seq::<u8>::empty());
        assert(word_end(o@, 0) == 0);
        assert(o@.subrange(0, 0) =~= Seq::<u8>::empty());
    }
    let r = mount_opts_bits(&o);
    assert(r == 0u64);
}

}
