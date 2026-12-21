use vstd::prelude::*;

verus! {

// The ASCII bytes of "ustar", a NUL and "00": Go's USTAR magic and version at offset 257.
spec fn magic(j: int) -> u8 {
    if j == 0 { 117u8 } else if j == 1 { 115u8 } else if j == 2 { 116u8 } else if j == 3 { 97u8 } else if j == 4 { 114u8 } else if j == 5 { 0u8 } else { 48u8 }
}

// The block as Go sums it: magic and version in place, the checksum field (148..156) as eight spaces.
spec fn summed_block(b: Seq<u8>) -> Seq<u8> {
    Seq::new(512, |k: int| if 257 <= k < 265 { magic(k - 257) } else if 148 <= k < 156 { 32u8 } else { b[k] })
}

// The sum of the first n bytes of s.
spec fn byte_sum(s: Seq<u8>, n: int) -> int
    decreases n,
{
    if n <= 0 { 0 } else { byte_sum(s, n - 1) + s[n - 1] }
}

proof fn lemma_byte_sum_bound(s: Seq<u8>, n: int)
    requires 0 <= n <= s.len(),
    ensures 0 <= byte_sum(s, n) <= 255 * n,
    decreases n,
{
    if n > 0 { lemma_byte_sum_bound(s, n - 1); }
}

/* EXECUTABLE_ITEMS */

fn seal_sum(b: &mut [u8; 512]) -> (result: u32)
    ensures
        // Magic "ustar\0" and version "00".
        forall|k: int| 257 <= k < 265 ==> #[trigger] final(b)@[k] == magic(k - 257),
        // The checksum field is eight spaces.
        forall|k: int| 148 <= k < 156 ==> #[trigger] final(b)@[k] == 32u8,
        // Every other byte is unchanged.
        forall|k: int| 0 <= k < 512 && !(148 <= k < 156) && !(257 <= k < 265) ==> #[trigger] final(b)@[k] == old(b)@[k],
        // The result is the sum of all 512 bytes of the block so prepared.
        result as int == byte_sum(summed_block(old(b)@), 512),
        // At most 512 * 255, below 8^6 = 262144: six octal digits always hold it.
        result <= 130560,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let mut z = [0u8; 512];
    assert(z@ =~= seq![0u8; 512]);
    let zero = seal_sum(&mut z);
    assert(byte_sum(summed_block(seq![0u8; 512]), 512) == 911) by (compute_only);
    assert(zero == 911);
    assert(z[257] == 117 && z[262] == 0 && z[263] == 48 && z[264] == 48 && z[148] == 32 && z[155] == 32 && z[0] == 0 && z[147] == 0 && z[156] == 0 && z[511] == 0);
    let mut full = [255u8; 512];
    assert(full@ =~= seq![255u8; 512]);
    let most = seal_sum(&mut full);
    assert(byte_sum(summed_block(seq![255u8; 512]), 512) == 127391) by (compute_only);
    assert(most == 127391);
    assert(full[0] == 255 && full[151] == 32 && full[256] == 255 && full[265] == 255);
}

}
