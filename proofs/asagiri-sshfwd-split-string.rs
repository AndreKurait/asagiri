use vstd::prelude::*;

verus! {

fn split_string(n: u32, b: &[u8]) -> (result: Option<(&[u8], &[u8])>)
    ensures
        result.is_some() == (n as int <= b@.len()),
        match result { Some((body, _)) => body@ == b@.subrange(0, n as int), None => true },
        match result { Some((_, rest)) => rest@ == b@.subrange(n as int, b@.len() as int), None => true },
        match result { Some((body, rest)) => body@ + rest@ == b@, None => true },
{
/* EXECUTABLE_BODY */
}

fn main() {
    let b: [u8; 5] = [1, 2, 3, 4, 5];
    let r = split_string(2, &b);
    assert(r.is_some());
    let (body, rest) = r.unwrap();
    assert(body@ =~= seq![1u8, 2]);
    assert(rest@ =~= seq![3u8, 4, 5]);
    let whole = split_string(5, &b);
    assert(whole.is_some());
    let (body, rest) = whole.unwrap();
    assert(body@.len() == 5 && rest@.len() == 0);
    let none = split_string(0, &b);
    assert(none.is_some());
    assert(none.unwrap().0@.len() == 0);
    let short = split_string(6, &b);
    assert(short.is_none());
    let most = split_string(u32::MAX, &b);
    assert(most.is_none());
    let empty: [u8; 0] = [];
    let nothing = split_string(0, &empty);
    assert(nothing.is_some());
    let missing = split_string(1, &empty);
    assert(missing.is_none());
}

}
