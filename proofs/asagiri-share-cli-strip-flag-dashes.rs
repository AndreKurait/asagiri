use vstd::prelude::*;

verus! {

// "-" then a body that does not start with '-'.
spec fn one_dash_flag(s: Seq<u8>) -> bool {
    s.len() >= 2 && s[0] == b'-' && s[1] != b'-'
}

// "--" then a body that does not start with '-'.
spec fn two_dash_flag(s: Seq<u8>) -> bool {
    s.len() >= 3 && s[0] == b'-' && s[1] == b'-' && s[2] != b'-'
}

fn flag_dashes(a: &[u8]) -> (result: Option<usize>)
    ensures
        result == Some(1usize) <==> one_dash_flag(a@),
        result == Some(2usize) <==> two_dash_flag(a@),
        result == None::<usize> <==> !one_dash_flag(a@) && !two_dash_flag(a@),
        match result {
            Some(n) => (n == 1 || n == 2) && n < a@.len()
                && (forall|i: int| 0 <= i < n ==> a@[i] == b'-') && a@[n as int] != b'-',
            None => true,
        },
{
/* EXECUTABLE_BODY */
}

fn main() {
    let r = flag_dashes(&[b'-', b'-', b'e', b'x']);
    assert(r == Some(2usize));
    let r = flag_dashes(&[b'-', b'e', b'x']);
    assert(r == Some(1usize));
    let r = flag_dashes(&[b'-', b'h']);
    assert(r == Some(1usize));
    let r = flag_dashes(&[b'-', b'-', b'=']);
    assert(r == Some(2usize));
    let r = flag_dashes(&[b'-', b'-', b'-', b'e', b'x']);
    assert(r == None::<usize>);
    let r = flag_dashes(&[b'-', b'-']);
    assert(r == None::<usize>);
    let r = flag_dashes(&[b'-']);
    assert(r == None::<usize>);
    let r = flag_dashes(&[]);
    assert(r == None::<usize>);
    let r = flag_dashes(&[b'w', b'e', b'b']);
    assert(r == None::<usize>);
    let r = flag_dashes(&[b'x', b'-', b'y']);
    assert(r == None::<usize>);
}

}
