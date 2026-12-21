use vstd::prelude::*;

verus! {

/// How many bytes from `i` on, before `b`, are NUL (0) or space (32).
spec fn blank_run(s: Seq<u8>, i: int, b: int) -> int
    decreases b - i,
{
    if i < b && (s[i] == 0 || s[i] == 32) {
        1 + blank_run(s, i + 1, b)
    } else {
        0
    }
}

spec fn has_nul(s: Seq<u8>, from: int, to: int) -> bool {
    exists|j: int| from <= j < to && s[j] == 0
}

fn fix_numeric_field(h: &mut [u8; 512], a: usize, b: usize) -> (result: bool)
    requires
        a < b <= 512,
    ensures
        // Nothing outside the field changes.
        forall|j: int| 0 <= j < 512 && !(a <= j < b) ==> final(h)@[j] == old(h)@[j],
        // A field of NULs and spaces only becomes zeros and one NUL.
        blank_run(old(h)@, a as int, b as int) == b - a ==> result
            && (forall|j: int| a <= j < b - 1 ==> final(h)@[j] == 48u8) && final(h)@[b - 1] == 0u8,
        // A leading run with a NUL in it becomes zeros, the rest stays.
        blank_run(old(h)@, a as int, b as int) < b - a && has_nul(old(h)@, a as int, a + blank_run(old(h)@, a as int, b as int)) ==> result
            && (forall|j: int| a <= j < a + blank_run(old(h)@, a as int, b as int) ==> final(h)@[j] == 48u8)
            && (forall|j: int| a + blank_run(old(h)@, a as int, b as int) <= j < b ==> final(h)@[j] == old(h)@[j]),
        // Otherwise nothing changes.
        blank_run(old(h)@, a as int, b as int) < b - a && !has_nul(old(h)@, a as int, a + blank_run(old(h)@, a as int, b as int)) ==> !result
            && final(h)@ == old(h)@,
{
/* EXECUTABLE_BODY */
}

fn main() {
    // An empty size field (all NULs) reads as 0: eleven zeros and a NUL.
    let mut empty = [0u8; 512];
    proof {
        reveal_with_fuel(blank_run, 13);
        assert(empty@[124] == 0u8);
    }
    let changed = fix_numeric_field(&mut empty, 124, 136);
    assert(changed);
    assert(empty[124] == 48u8 && empty[134] == 48u8 && empty[135] == 0u8);
    assert(empty[123] == 0u8 && empty[136] == 0u8);
    // A NUL before the digit "7" becomes a zero; the digit stays.
    let mut lead_nul = [0u8; 512];
    lead_nul[101] = 55;
    proof {
        assert(lead_nul@[100] == 0u8 && lead_nul@[101] == 55u8);
        assert(has_nul(lead_nul@, 100, 101));
    }
    let mended = fix_numeric_field(&mut lead_nul, 100, 102);
    assert(mended);
    assert(lead_nul[100] == 48u8 && lead_nul[101] == 55u8);
    // A space before the digit is what tar-rs reads too: unchanged.
    let mut lead_space = [0u8; 512];
    lead_space[100] = 32;
    lead_space[101] = 55;
    proof {
        assert(lead_space@[100] == 32u8 && lead_space@[101] == 55u8);
    }
    let left = fix_numeric_field(&mut lead_space, 100, 102);
    assert(!left);
    assert(lead_space[100] == 32u8 && lead_space[101] == 55u8);
    // A one-byte field holding a space is empty: its NUL.
    let mut one = [0u8; 512];
    one[7] = 32;
    proof {
        assert(one@[7] == 32u8);
    }
    let short = fix_numeric_field(&mut one, 7, 8);
    assert(short);
    assert(one[7] == 0u8);
}

}
