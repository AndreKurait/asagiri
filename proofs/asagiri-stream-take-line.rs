use vstd::prelude::*;

verus! {

/// `n` bytes of `b` are one line's worth: up to and including the first
/// newline (`done`), or all of `b` when it has none.
spec fn line_cut(b: Seq<u8>, n: int, done: bool) -> bool {
    if done {
        1 <= n <= b.len() && b[n - 1] == 10u8 && forall|j: int| 0 <= j < n - 1 ==> b[j] != 10u8
    } else {
        n == b.len() && forall|j: int| 0 <= j < b.len() ==> b[j] != 10u8
    }
}

fn take_line(buf: &[u8], have: usize, room: usize) -> (result: Option<(usize, bool)>)
    ensures
        match result {
            Some((n, done)) => line_cut(buf@, n as int, done),
            None => true,
        },
        match result {
            Some((n, _)) => have as int + n as int <= room as int,
            None => true,
        },
        result is None <==> exists|n: int, done: bool| line_cut(buf@, n, done) && have as int + n > room as int,
        forall|n: int, done: bool| line_cut(buf@, n, done) && have as int + n <= room as int
            ==> result == Some((n as usize, done)),
        buf@.len() > 0 && result is Some ==> result->Some_0.0 >= 1,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let line = [b'a', b'\n', b'b'];
    let r = take_line(&line, 0, 8192);
    assert(r == Some((2usize, true)));
    let r = take_line(&line, 8190, 8192);
    assert(r == Some((2usize, true)));
    let r = take_line(&line, 8191, 8192);
    assert(r is None);
    let part = [b'a', b'b'];
    let r = take_line(&part, 0, 2);
    assert(r == Some((2usize, false)));
    let r = take_line(&part, usize::MAX, usize::MAX);
    assert(r is None);
    let empty: [u8; 0] = [];
    let r = take_line(&empty, 5, 5);
    assert(r == Some((0usize, false)));
}

}
