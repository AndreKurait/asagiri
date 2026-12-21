use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

fn restart_after_admin(code: i32, answers: impl FnOnce() -> bool, components_off: impl FnOnce() -> bool) -> (result: bool)
    requires
        code != 3010 ==> call_requires(answers, ()),
        code != 3010 && call_ensures(answers, (), true) ==> call_requires(components_off, ()),
    ensures
        code == 3010 ==> result,
        code != 3010 ==> exists|answered: bool| call_ensures(answers, (), answered) && (if answered {
            exists|off: bool| call_ensures(components_off, (), off) && result == off
        } else {
            result
        }),
        !result ==> code != 3010 && call_ensures(answers, (), true) && call_ensures(components_off, (), false),
{
/* EXECUTABLE_BODY */
}

fn main() {
    let unasked = || -> (r: bool) requires false { true };
    let off_unasked = || -> (r: bool) requires false { false };
    let r = restart_after_admin(3010, unasked, off_unasked);
    assert(r);

    let silent = || -> (r: bool) ensures !r { false };
    let off_unasked = || -> (r: bool) requires false { false };
    let r = restart_after_admin(0, silent, off_unasked);
    assert(r);

    let there = || -> (r: bool) ensures r { true };
    let off = || -> (r: bool) ensures r { true };
    let r = restart_after_admin(0, there, off);
    assert(r);

    let there = || -> (r: bool) ensures r { true };
    let on = || -> (r: bool) ensures !r { false };
    let r = restart_after_admin(0, there, on);
    assert(!r);

    let there = || -> (r: bool) ensures r { true };
    let on = || -> (r: bool) ensures !r { false };
    let r = restart_after_admin(3009, there, on);
    assert(!r);

    let there = || -> (r: bool) ensures r { true };
    let on = || -> (r: bool) ensures !r { false };
    let r = restart_after_admin(3011, there, on);
    assert(!r);

    let there = || -> (r: bool) ensures r { true };
    let on = || -> (r: bool) ensures !r { false };
    let r = restart_after_admin(-3010, there, on);
    assert(!r);
}

}
