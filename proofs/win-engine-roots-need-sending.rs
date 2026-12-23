use vstd::prelude::*;

verus! {

fn roots_need_sending(last: Option<&str>, digest: &str, force: bool) -> (result: bool)
    ensures
        force ==> result,
        last.is_none() ==> result,
        !force && last.is_some() ==> (result <==> last.unwrap()@ != digest@),
        !result <==> (!force && last.is_some() && last.unwrap()@ == digest@),
{
/* EXECUTABLE_BODY */
}

fn main() {
    let first = roots_need_sending(None, "a", false);
    assert(first);
    let same = roots_need_sending(Some("a"), "a", false);
    assert(!same);
    let changed = roots_need_sending(Some("a"), "b", false);
    assert(changed);
    let forced = roots_need_sending(Some("a"), "a", true);
    assert(forced);
    let forced_first = roots_need_sending(None, "", true);
    assert(forced_first);
    let empty_same = roots_need_sending(Some(""), "", false);
    assert(!empty_same);
}

}
