use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

/// No restart is pending, or `restarted` can say Windows restarted since it was asked for.
spec fn may_pass<F: Fn(u64) -> bool>(restart_after: Option<u64>, restarted: F) -> bool {
    match restart_after {
        Some(at) => call_ensures(restarted, (at,), true),
        None => true,
    }
}

fn wsl_step(answer: Wsl, restart_after: Option<u64>, components_on_at: Option<u64>, restarted: impl Fn(u64) -> bool, components_off: impl FnOnce() -> bool) -> (result: WslStep)
    requires
        !(answer is Missing) && restart_after is Some ==> call_requires(restarted, (restart_after->0,)),
        answer is There && may_pass(restart_after, restarted) ==> call_requires(components_off, ()),
        answer is There && may_pass(restart_after, restarted) && call_ensures(components_off, (), true)
            && components_on_at is Some ==> call_requires(restarted, (components_on_at->0,)),
    ensures
        answer is Missing ==> result == WslStep::Welcome,
        result is Restart ==> !(answer is Missing) && restart_after is Some
            && call_ensures(restarted, (restart_after->0,), false),
        result matches WslStep::Choose(why) ==> answer == Wsl::Silent(why) && may_pass(restart_after, restarted),
        result is Welcome ==> answer is Missing || (answer is There && may_pass(restart_after, restarted)
            && call_ensures(components_off, (), true)
            && (components_on_at is Some ==> call_ensures(restarted, (components_on_at->0,), false))),
        result is StillOff ==> answer is There && may_pass(restart_after, restarted) && call_ensures(components_off, (), true)
            && components_on_at is Some && call_ensures(restarted, (components_on_at->0,), true),
        result is Ready ==> answer is There && may_pass(restart_after, restarted) && call_ensures(components_off, (), false),
{
/* EXECUTABLE_BODY */
}

fn main() {
    let unasked = |at: u64| -> (r: bool) requires false { true };
    let off_unasked = || -> (r: bool) requires false { true };
    let r = wsl_step(Wsl::Missing, Some(5), Some(5), unasked, off_unasked);
    assert(r == WslStep::Welcome);

    let never = |at: u64| -> (r: bool) ensures !r { false };
    let off_unasked = || -> (r: bool) requires false { true };
    let r = wsl_step(Wsl::There, Some(123), None, never, off_unasked);
    assert(r == WslStep::Restart);

    let always = |at: u64| -> (r: bool) ensures r { true };
    let off_unasked = || -> (r: bool) requires false { true };
    let r = wsl_step(Wsl::Silent(String::from_str("slow")), Some(5), None, always, off_unasked);
    assert(r matches WslStep::Choose(why) && why@ == "slow"@);

    let never = |at: u64| -> (r: bool) ensures !r { false };
    let off_unasked = || -> (r: bool) requires false { true };
    let r = wsl_step(Wsl::Silent(String::from_str("slow")), Some(5), None, never, off_unasked);
    assert(r == WslStep::Restart);

    let always = |at: u64| -> (r: bool) ensures r { true };
    let off = || -> (r: bool) ensures r { true };
    let r = wsl_step(Wsl::There, None, None, always, off);
    assert(r == WslStep::Welcome);

    let always = |at: u64| -> (r: bool) ensures r { true };
    let on = || -> (r: bool) ensures !r { false };
    let r = wsl_step(Wsl::There, Some(5), Some(5), always, on);
    assert(r == WslStep::Ready);

    let always = |at: u64| -> (r: bool) ensures r { true };
    let off = || -> (r: bool) ensures r { true };
    let r = wsl_step(Wsl::There, Some(5), Some(5), always, off);
    assert(r == WslStep::StillOff);

    let never = |at: u64| -> (r: bool) ensures !r { false };
    let off = || -> (r: bool) ensures r { true };
    let r = wsl_step(Wsl::There, None, Some(123), never, off);
    assert(r == WslStep::Welcome);

    let unasked = |at: u64| -> (r: bool) requires false { true };
    let on = || -> (r: bool) ensures !r { false };
    let r = wsl_step(Wsl::There, None, Some(123), unasked, on);
    assert(r == WslStep::Ready);

    let unasked = |at: u64| -> (r: bool) requires false { true };
    let off = || -> (r: bool) ensures r { true };
    let r = wsl_step(Wsl::There, None, None, unasked, off);
    assert(r == WslStep::Welcome);
}

}
