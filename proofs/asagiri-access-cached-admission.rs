use vstd::prelude::*;

verus! {

fn cached_admission(uid: u32, owner: u32, cached: Option<(bool, u128)>, recheck_ns: u128) -> (result: Option<bool>)
    ensures
        (uid == 0 || uid == owner) ==> result == Some(true),
        (uid != 0 && uid != owner) ==> match cached {
            Some((yes, elapsed_ns)) => if elapsed_ns < recheck_ns { result == Some(yes) } else { result == None::<bool> },
            None => result == None::<bool>,
        },
        result == Some(true) ==> (uid == 0 || uid == owner || (cached.is_some() && cached.unwrap().0 && cached.unwrap().1 < recheck_ns)),
{
/* EXECUTABLE_BODY */
}

fn main() {
    let r = cached_admission(0, 1000, None, 2_000_000_000);
    assert(r == Some(true));
    let r = cached_admission(0, 1000, Some((false, 0)), 2_000_000_000);
    assert(r == Some(true));
    let r = cached_admission(1000, 1000, Some((false, 0)), 2_000_000_000);
    assert(r == Some(true));
    let r = cached_admission(1001, 1000, None, 2_000_000_000);
    assert(r == None::<bool>);
    let r = cached_admission(1001, 1000, Some((true, 1_999_999_999)), 2_000_000_000);
    assert(r == Some(true));
    let r = cached_admission(1001, 1000, Some((false, 5)), 2_000_000_000);
    assert(r == Some(false));
    let r = cached_admission(1001, 1000, Some((true, 2_000_000_000)), 2_000_000_000);
    assert(r == None::<bool>);
    let r = cached_admission(1001, 1000, Some((true, u128::MAX)), 2_000_000_000);
    assert(r == None::<bool>);
    let r = cached_admission(1001, 1000, Some((true, 0)), 0);
    assert(r == None::<bool>);
}

}
