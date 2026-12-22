use vstd::prelude::*;

verus! {

spec fn min(a: int, b: int) -> int { if a <= b { a } else { b } }

fn credit_after_add(credit: usize, n: usize, window: usize) -> (result: usize)
    ensures
        // The credit grows by exactly n, held at the window.
        result as int == min(credit as int + n as int, window as int),
        result <= window,
        result as int <= credit as int + n as int,
        // Below the window a report never lowers the credit, and one of
        // more than the room left fills it exactly.
        credit <= window ==> credit <= result,
        credit as int + n as int >= window as int ==> result == window,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let window: usize = 4_194_304;
    let refill = credit_after_add(window - 1000, 400, window);
    assert(refill == 4_193_704usize);
    let exact = credit_after_add(window - 1000, 1000, window);
    assert(exact == 4_194_304usize);
    let over = credit_after_add(window - 1000, 4_294_967_295, window);
    assert(over == 4_194_304usize);
    let nothing = credit_after_add(0, 0, window);
    assert(nothing == 0usize);
    let widest = credit_after_add(usize::MAX, usize::MAX, window);
    assert(widest == 4_194_304usize);
}

}
