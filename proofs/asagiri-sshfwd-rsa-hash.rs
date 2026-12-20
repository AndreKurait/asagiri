use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// Bit `n` of the sign request's flags word.
spec fn bit(flags: u32, n: u32) -> bool {
    (flags >> n) & 1u32 == 1u32
}

// The hash a sign request with these flags gets: SHA-256 whenever the
// SSH_AGENT_RSA_SHA2_256 mask (2) meets the flags, else SHA-512 whenever the
// SSH_AGENT_RSA_SHA2_512 mask (4) does, else none (never SHA-1).
spec fn chosen(flags: u32) -> Option<RsaHash> {
    if flags & 2u32 != 0u32 {
        Some(RsaHash::Sha256)
    } else if flags & 4u32 != 0u32 {
        Some(RsaHash::Sha512)
    } else {
        None
    }
}

// The two masks test exactly bit 1 and bit 2; no other bit of the flags
// changes the choice.
proof fn lemma_chosen_by_bits_1_and_2(flags: u32)
    ensures
        (flags & 2u32 != 0u32) == bit(flags, 1),
        (flags & 4u32 != 0u32) == bit(flags, 2),
        chosen(flags) == (if bit(flags, 1) { Some(RsaHash::Sha256) } else if bit(flags, 2) { Some(RsaHash::Sha512) } else { None }),
{
    assert((flags & 2u32 != 0u32) == ((flags >> 1u32) & 1u32 == 1u32)) by (bit_vector);
    assert((flags & 4u32 != 0u32) == ((flags >> 2u32) & 1u32 == 1u32)) by (bit_vector);
}

fn rsa_hash(flags: u32) -> (result: Option<RsaHash>)
    ensures
        result == chosen(flags),
        flags & 2u32 != 0u32 ==> result == Some(RsaHash::Sha256),
        flags & 2u32 == 0u32 && flags & 4u32 != 0u32 ==> result == Some(RsaHash::Sha512),
        result is None <==> (flags & 2u32 == 0u32 && flags & 4u32 == 0u32),
{
/* EXECUTABLE_BODY */
}

fn main() {
    assert(0u32 & 2u32 == 0u32 && 0u32 & 4u32 == 0u32) by (bit_vector);
    let none = rsa_hash(0);
    assert(none == None::<RsaHash>);
    assert(1u32 & 2u32 == 0u32 && 1u32 & 4u32 == 0u32) by (bit_vector);
    let sha1_only = rsa_hash(1);
    assert(sha1_only == None::<RsaHash>);
    assert(2u32 & 2u32 != 0u32) by (bit_vector);
    let sha256 = rsa_hash(2);
    assert(sha256 == Some(RsaHash::Sha256));
    assert(4u32 & 2u32 == 0u32 && 4u32 & 4u32 != 0u32) by (bit_vector);
    let sha512 = rsa_hash(4);
    assert(sha512 == Some(RsaHash::Sha512));
    assert(6u32 & 2u32 != 0u32) by (bit_vector);
    let both = rsa_hash(6);
    assert(both == Some(RsaHash::Sha256));
    assert(8u32 & 2u32 == 0u32 && 8u32 & 4u32 == 0u32) by (bit_vector);
    let other = rsa_hash(8);
    assert(other == None::<RsaHash>);
    assert(5u32 & 2u32 == 0u32 && 5u32 & 4u32 != 0u32) by (bit_vector);
    let odd_512 = rsa_hash(5);
    assert(odd_512 == Some(RsaHash::Sha512));
    assert(0xffff_ffffu32 & 2u32 != 0u32) by (bit_vector);
    let all = rsa_hash(u32::MAX);
    assert(all == Some(RsaHash::Sha256));
}

}
