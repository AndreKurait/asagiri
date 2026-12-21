use vstd::prelude::*;

verus! {

// One release of `held` holders: `held - 1` remain while that is at least
// one, otherwise none remains and the mount is unmounted (`None`).
spec fn step(held: int) -> Option<int> {
    if held > 1 { Some(held - 1) } else { None }
}

// The holders left after `releases` releases of a mount that `held`
// acquires hold: each release is one `step`; once none is left, a further
// release finds no entry and unmounts again.
spec fn after(held: int, releases: nat) -> Option<int>
    decreases releases,
{
    if releases == 0 {
        Some(held)
    } else {
        match after(held, (releases - 1) as nat) {
            Some(n) => step(n),
            None => None,
        }
    }
}

// Of k acquires, each of the first k - 1 releases leaves holders and the
// k-th leaves none: the mount is unmounted on the last release only, and
// every release after it unmounts again.
proof fn last_release_unmounts(k: int, j: nat)
    requires
        k >= 1,
    ensures
        0 < j < k ==> after(k, j) == Some(k - j),
        j >= k ==> after(k, j) == None::<int>,
    decreases j,
{
    if j > 0 {
        last_release_unmounts(k, (j - 1) as nat);
    }
}

fn holders_after_release(held: usize) -> (result: Option<usize>)
    ensures
        held > 1 ==> result == Some((held - 1) as usize),
        held <= 1 ==> result == None::<usize>,
        match result { Some(n) => step(held as int) == Some(n as int), None => step(held as int) == None::<int> },
{
/* EXECUTABLE_BODY */
}

fn main() {
    let zero = holders_after_release(0);
    assert(zero == None::<usize>);
    let one = holders_after_release(1);
    assert(one == None::<usize>);
    let two = holders_after_release(2);
    assert(two == Some(1usize));
    let most = holders_after_release(usize::MAX);
    assert(most == Some((usize::MAX - 1) as usize));
    proof {
        last_release_unmounts(2, 1);
        last_release_unmounts(2, 2);
        last_release_unmounts(2, 3);
    }
    assert(after(2, 1) == Some(1int));
    assert(after(2, 2) == None::<int>);
    assert(after(2, 3) == None::<int>);
}

}
