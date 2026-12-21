use vstd::prelude::*;

verus! {

/// The first selected position: the first online CPU is left out from four CPUs on.
spec fn first(n: int) -> int {
    if n >= 4 { 1 } else { 0 }
}

/// Some selected CPU (position `first..`) has this id.
spec fn selected(cpus: Seq<usize>, id: int) -> bool {
    exists|i: int| first(cpus.len() as int) <= i < cpus.len() && #[trigger] cpus[i] as int == id
}

spec fn bit_set(word: u32, b: int) -> bool {
    (word >> (b as u32)) & 1u32 == 1u32
}

proof fn lemma_or_bit(x: u32, s: u32, j: u32)
    requires
        s < 32,
        j < 32,
    ensures
        ((x | (1u32 << s)) >> j) & 1u32 == 1u32 <==> (((x >> j) & 1u32 == 1u32) || j == s),
{
    assert(((x | (1u32 << s)) >> j) & 1u32 == 1u32 <==> (((x >> j) & 1u32 == 1u32) || j == s)) by (bit_vector)
        requires s < 32u32, j < 32u32;
}

proof fn lemma_zero_bit(j: u32)
    requires
        j < 32,
    ensures
        !(((0u32 >> j) & 1u32) == 1u32),
{
    assert(!(((0u32 >> j) & 1u32) == 1u32)) by (bit_vector);
}

fn rps_mask_words(online_cpus: &[usize]) -> (result: Option<Vec<u32>>)
    ensures
        // Fewer than two CPUs: no steering.
        online_cpus@.len() <= 1 ==> result is None,
        online_cpus@.len() >= 2 ==> result is Some,
        // Exactly the selected ids are set: bit b of word k for id 32k + b.
        result matches Some(w) ==> forall|k: int, b: int| 0 <= k < w@.len() && 0 <= b < 32
            ==> (#[trigger] bit_set(w@[k], b) <==> selected(online_cpus@, 32 * k + b)),
        // Every selected id has its word, and the last word is the highest id's.
        result matches Some(w) ==> forall|i: int| first(online_cpus@.len() as int) <= i < online_cpus@.len()
            ==> (#[trigger] online_cpus@[i]) / 32 < w@.len(),
        result matches Some(w) ==> w@.len() >= 1 && exists|i: int| first(online_cpus@.len() as int) <= i < online_cpus@.len()
            && (#[trigger] online_cpus@[i]) / 32 == w@.len() - 1,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let none: Vec<usize> = Vec::new();
    let r = rps_mask_words(none.as_slice());
    assert(r is None);
    let mut one: Vec<usize> = Vec::new();
    one.push(0);
    let r = rps_mask_words(one.as_slice());
    assert(r is None);

    // Two CPUs: both in. Four: the first left out.
    let mut two: Vec<usize> = Vec::new();
    two.push(0);
    two.push(1);
    let r = rps_mask_words(two.as_slice());
    assert(r is Some);
    let mut four: Vec<usize> = Vec::new();
    four.push(0);
    four.push(2);
    four.push(4);
    four.push(33);
    let r = rps_mask_words(four.as_slice());
    match r {
        Some(w) => {
            assert(four@[3] / 32 == 1);
            assert(w@.len() == 2) by {
                assert(forall|i: int| 1 <= i < 4 ==> (#[trigger] four@[i]) / 32 <= 1);
            }
            // CPU 0 is out, CPU 33 is bit 1 of word 1.
            assert(!selected(four@, 0));
            assert(!bit_set(w@[0], 0));
            assert(selected(four@, 33));
            assert(bit_set(w@[1], 1));
        },
        None => {},
    }
}

}
