use vstd::prelude::*;

verus! {

// The start of the run of '/' bytes that ends just before index n of s.
spec fn slash_run_start(s: Seq<u8>, n: int) -> int
    decreases n,
{
    if n <= 0 { 0 } else if s[n - 1] == 47 { slash_run_start(s, n - 1) } else { n }
}

proof fn lemma_slash_run_start(s: Seq<u8>, n: int)
    requires 0 <= n <= s.len(),
    ensures
        0 <= slash_run_start(s, n) <= n,
        forall|j: int| slash_run_start(s, n) <= j < n ==> s[j] == 47,
        slash_run_start(s, n) == 0 || s[slash_run_start(s, n) - 1] != 47,
    decreases n,
{
    if n > 0 && s[n - 1] == 47 {
        lemma_slash_run_start(s, n - 1);
    }
}

/* EXECUTABLE_ITEMS */

fn put_str(field: &mut [u8], s: &[u8])
    requires
        old(field)@.len() >= 1,
    ensures
        final(field)@.len() == old(field)@.len(),
        // Shorter than the field: copied, a NUL after it, the rest untouched.
        s@.len() < old(field)@.len() ==> forall|k: int| 0 <= k < old(field)@.len() ==> #[trigger] final(field)@[k] == if k < s@.len() { s@[k] } else if k == s@.len() { 0u8 } else { old(field)@[k] },
        // Exactly the field, or longer with no '/' at the cut: the first bytes of s fill the field.
        s@.len() == old(field)@.len() || (s@.len() > old(field)@.len() && s@[old(field)@.len() - 1] != 47) ==> forall|k: int| 0 <= k < old(field)@.len() ==> #[trigger] final(field)@[k] == s@[k],
        // Longer with a '/' at the cut: the first bytes of s with a NUL at the start of the '/' run that ends the field.
        s@.len() > old(field)@.len() && s@[old(field)@.len() - 1] == 47 ==> forall|k: int| 0 <= k < old(field)@.len() ==> #[trigger] final(field)@[k] == if k == slash_run_start(s@, old(field)@.len() - 1) { 0u8 } else { s@[k] },
{
/* EXECUTABLE_BODY */
}

fn main() {
    let mut f = [7u8; 4];
    put_str(&mut f, &[1u8, 2]);
    assert(f[0] == 1 && f[1] == 2 && f[2] == 0 && f[3] == 7);
    let mut f = [7u8; 3];
    put_str(&mut f, &[1u8, 2, 3]);
    assert(f[0] == 1 && f[1] == 2 && f[2] == 3);
    let mut f = [7u8; 3];
    put_str(&mut f, &[1u8, 2, 3, 4]);
    assert(f[0] == 1 && f[1] == 2 && f[2] == 3);
    let mut f = [7u8; 4];
    put_str(&mut f, &[1u8, b'/', b'/', b'/', 5]);
    assert(slash_run_start(seq![1u8, 47, 47, 47, 5], 3) == 1) by (compute_only);
    proof { lemma_slash_run_start(seq![1u8, 47, 47, 47, 5], 3); }
    assert(f[0] == 1 && f[1] == 0 && f[2] == 47 && f[3] == 47);
    let mut f = [7u8; 3];
    put_str(&mut f, &[b'/', b'/', b'/', 5]);
    assert(slash_run_start(seq![47u8, 47, 47, 5], 2) == 0) by (compute_only);
    assert(f[0] == 0 && f[1] == 47 && f[2] == 47);
    let mut f = [7u8; 1];
    put_str(&mut f, &[]);
    assert(f[0] == 0);
    let mut f = [7u8; 1];
    put_str(&mut f, &[b'/', b'/']);
    assert(slash_run_start(seq![47u8, 47], 0) == 0) by (compute_only);
    assert(f[0] == 0);
}

}
