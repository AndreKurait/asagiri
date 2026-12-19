use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// Linux RLIMIT_NOFILE is 7. The default nofile limit is 1048576 hard, with
// soft 1048576 (a container) or 1024 (a build step); anything else was asked for.
spec fn is_default(e: (u32, u64, u64)) -> bool {
    e.0 == 7 && e.2 == 1_048_576 && (e.1 == 1_048_576 || e.1 == 1024)
}

// Capping applies only below the default and above zero.
spec fn capping(rlim_max: u64) -> bool {
    0 < rlim_max < 1_048_576
}

// One default entry capped: hard becomes rlim_max, soft at most rlim_max.
spec fn after(e: (u32, u64, u64), rlim_max: u64) -> (u32, u64, u64) {
    if is_default(e) {
        (e.0, if e.1 > rlim_max { rlim_max } else { e.1 }, rlim_max)
    } else {
        e
    }
}

fn cap_default_nofile(rlimits: &mut [(u32, u64, u64)], rlim_max: u64) -> (result: bool)
    ensures
        final(rlimits)@.len() == old(rlimits)@.len(),
        capping(rlim_max) ==> forall|j: int| 0 <= j < final(rlimits)@.len() ==> #[trigger] final(rlimits)@[j] == after(old(rlimits)@[j], rlim_max),
        !capping(rlim_max) ==> final(rlimits)@ == old(rlimits)@,
        result == (capping(rlim_max) && exists|j: int| 0 <= j < old(rlimits)@.len() && is_default(#[trigger] old(rlimits)@[j])),
        forall|j: int| 0 <= j < final(rlimits)@.len() ==> (#[trigger] final(rlimits)@[j]).0 == old(rlimits)@[j].0,
        forall|j: int| 0 <= j < final(rlimits)@.len() && !is_default(old(rlimits)@[j]) ==> #[trigger] final(rlimits)@[j] == old(rlimits)@[j],
{
/* EXECUTABLE_BODY */
}

fn main() {
    let mut lims = [(6u32, 100u64, 200u64), (7u32, 1_048_576u64, 1_048_576u64)];
    let capped = cap_default_nofile(&mut lims, 524_288);
    assert(capped);
    assert(lims[0] == (6u32, 100u64, 200u64));
    assert(lims[1] == (7u32, 524_288u64, 524_288u64));

    let mut step = [(7u32, 1024u64, 1_048_576u64)];
    let capped = cap_default_nofile(&mut step, 524_288);
    assert(capped);
    assert(step[0] == (7u32, 1024u64, 524_288u64));

    let mut tiny = [(7u32, 1024u64, 1_048_576u64)];
    let capped = cap_default_nofile(&mut tiny, 512);
    assert(capped);
    assert(tiny[0] == (7u32, 512u64, 512u64));

    let mut high = [(7u32, 1_048_576u64, 1_048_576u64)];
    let capped = cap_default_nofile(&mut high, 1_048_576);
    assert(!capped);
    let capped = cap_default_nofile(&mut high, 2_097_152);
    assert(!capped);
    let capped = cap_default_nofile(&mut high, 0);
    assert(!capped);
    assert(high[0] == (7u32, 1_048_576u64, 1_048_576u64));

    let mut just_below = [(7u32, 1_048_576u64, 1_048_576u64)];
    let capped = cap_default_nofile(&mut just_below, 1_048_575);
    assert(capped);
    assert(just_below[0] == (7u32, 1_048_575u64, 1_048_575u64));

    let mut explicit = [(7u32, 65_536u64, 65_536u64), (7u32, 600_000u64, 600_000u64), (7u32, 65_536u64, 1_048_576u64), (8u32, 1024u64, 1_048_576u64)];
    let capped = cap_default_nofile(&mut explicit, 524_288);
    assert(!capped);
    assert(explicit[0] == (7u32, 65_536u64, 65_536u64));
    assert(explicit[1] == (7u32, 600_000u64, 600_000u64));
    assert(explicit[2] == (7u32, 65_536u64, 1_048_576u64));
    assert(explicit[3] == (8u32, 1024u64, 1_048_576u64));

    let mut empty: [(u32, u64, u64); 0] = [];
    let capped = cap_default_nofile(&mut empty, 524_288);
    assert(!capped);
}

}
