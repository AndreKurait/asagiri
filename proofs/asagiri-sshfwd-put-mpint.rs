use vstd::prelude::*;

verus! {

// A big-endian number without its leading zero bytes.
spec fn trimmed(v: Seq<u8>) -> Seq<u8>
    decreases v.len(),
{
    if v.len() > 0 && v[0] == 0 { trimmed(v.subrange(1, v.len() as int)) } else { v }
}

// The bytes of an mpint for the non-negative number `v` (RFC 4251 section 5).
spec fn mpint(v: Seq<u8>) -> Seq<u8> {
    let t = trimmed(v);
    if t.len() > 0 && t[0] >= 128 { seq![0u8] + t } else { t }
}

// The four big-endian bytes of `n` (what `u32::to_be_bytes` gives).
spec fn be4(n: u32) -> Seq<u8> {
    seq![(n / 16777216) as u8, (n / 65536 % 256) as u8, (n / 256 % 256) as u8, (n % 256) as u8]
}

proof fn be4_bytes(n: u32)
    ensures
        (n >> 24u32) as u8 == be4(n)[0],
        (n >> 16u32) as u8 == be4(n)[1],
        (n >> 8u32) as u8 == be4(n)[2],
        n as u8 == be4(n)[3],
{
    assert(((n >> 24u32) as u8) == ((n / 16777216u32) as u8)) by (bit_vector);
    assert(((n >> 16u32) as u8) == ((n / 65536u32 % 256u32) as u8)) by (bit_vector);
    assert(((n >> 8u32) as u8) == ((n / 256u32 % 256u32) as u8)) by (bit_vector);
    assert((n as u8) == ((n % 256u32) as u8)) by (bit_vector);
}

// The trimmed number is a suffix of the input; it is empty or starts nonzero.
proof fn trimmed_shape(v: Seq<u8>)
    ensures
        trimmed(v).len() <= v.len(),
        trimmed(v) == v.subrange(v.len() - trimmed(v).len(), v.len() as int),
        trimmed(v).len() > 0 ==> trimmed(v)[0] != 0,
        (forall|j: int| 0 <= j < v.len() ==> v[j] == 0) ==> trimmed(v).len() == 0,
    decreases v.len(),
{
    if v.len() > 0 && v[0] == 0 {
        let rest = v.subrange(1, v.len() as int);
        trimmed_shape(rest);
        assert(rest.subrange(rest.len() - trimmed(rest).len(), rest.len() as int) =~= v.subrange(v.len() - trimmed(v).len(), v.len() as int));
        if forall|j: int| 0 <= j < v.len() ==> v[j] == 0 {
            assert forall|j: int| 0 <= j < rest.len() implies rest[j] == 0 by {
                assert(rest[j] == v[j + 1]);
            }
        }
    } else {
        assert(v.subrange(0, v.len() as int) =~= v);
    }
}

fn put_mpint(out: &mut Vec<u8>, v: &[u8])
    requires
        // Rust never makes a slice longer than isize::MAX bytes.
        v@.len() <= isize::MAX,
    ensures
        final(out)@ == old(out)@ + be4(mpint(v@).len() as u32) + mpint(v@),
        mpint(v@).len() == 0 || mpint(v@)[0] < 128,
        mpint(v@).len() >= 2 && mpint(v@)[0] == 0 ==> mpint(v@)[1] >= 128,
        (forall|j: int| 0 <= j < v@.len() ==> v@[j] == 0) ==> final(out)@ == old(out)@ + seq![0u8, 0, 0, 0],
{
/* EXECUTABLE_BODY */
}

fn main() {
    let mut out: Vec<u8> = Vec::new();
    out.push(9);
    put_mpint(&mut out, &[0u8, 0x80]);
    proof {
        reveal_with_fuel(trimmed, 3);
        assert(seq![0u8, 0x80].subrange(1, 2) =~= seq![0x80u8]);
        assert(mpint(seq![0u8, 0x80]) =~= seq![0u8, 0x80]);
        assert(be4(2u32) =~= seq![0u8, 0, 0, 2]);
    }
    assert(out@ =~= seq![9u8, 0, 0, 0, 2, 0, 0x80]);
    let mut out: Vec<u8> = Vec::new();
    put_mpint(&mut out, &[0u8, 0, 0x7f, 1]);
    proof {
        assert(seq![0u8, 0, 0x7f, 1].subrange(1, 4) =~= seq![0u8, 0x7f, 1]);
        assert(seq![0u8, 0x7f, 1].subrange(1, 3) =~= seq![0x7fu8, 1]);
        assert(mpint(seq![0u8, 0, 0x7f, 1]) =~= seq![0x7fu8, 1]);
    }
    assert(out@ =~= seq![0u8, 0, 0, 2, 0x7f, 1]);
    let mut out: Vec<u8> = Vec::new();
    put_mpint(&mut out, &[0u8, 0]);
    assert(out@ =~= seq![0u8, 0, 0, 0]);
    let empty: [u8; 0] = [];
    let mut out: Vec<u8> = Vec::new();
    put_mpint(&mut out, &empty);
    assert(out@ =~= seq![0u8, 0, 0, 0]);
}

}
