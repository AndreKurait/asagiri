use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// Linux errno values: ENOENT 2, ENOEXEC 8, EACCES 13, ENOTDIR 20, EISDIR 21
// (asm-generic, the same on every Linux architecture Asagiri builds for).
spec fn refusal(errno: Option<i32>, exists: bool, dir: bool, init: bool) -> (i32, ExecRefusal) {
    match errno {
        Some(e) => {
            if (e == 13 || e == 21) && dir {
                (126i32, ExecRefusal::DirDenied)
            } else if e == 13 {
                (126i32, ExecRefusal::Denied)
            } else if e == 8 {
                if init { (126i32, ExecRefusal::QuotedFormat) } else { (255i32, ExecRefusal::Format) }
            } else if e == 2 {
                if exists {
                    if init { (127i32, ExecRefusal::InterpreterMissing) } else { (255i32, ExecRefusal::InterpreterMissing) }
                } else {
                    (127i32, ExecRefusal::Missing)
                }
            } else if e == 20 {
                (127i32, ExecRefusal::NotDir)
            } else {
                (127i32, ExecRefusal::Other)
            }
        },
        None => (127i32, ExecRefusal::Other),
    }
}

fn exec_refusal(errno: Option<i32>, exists: bool, dir: bool, init: bool) -> (result: (i32, ExecRefusal))
    ensures
        result == refusal(errno, exists, dir, init),
        errno == Some(13i32) && dir ==> result == (126i32, ExecRefusal::DirDenied),
        errno == Some(21i32) && dir ==> result == (126i32, ExecRefusal::DirDenied),
        errno == Some(13i32) && !dir ==> result == (126i32, ExecRefusal::Denied),
        errno == Some(8i32) && init ==> result == (126i32, ExecRefusal::QuotedFormat),
        errno == Some(8i32) && !init ==> result == (255i32, ExecRefusal::Format),
        errno == Some(2i32) && exists && init ==> result == (127i32, ExecRefusal::InterpreterMissing),
        errno == Some(2i32) && exists && !init ==> result == (255i32, ExecRefusal::InterpreterMissing),
        errno == Some(2i32) && !exists ==> result == (127i32, ExecRefusal::Missing),
        errno == Some(20i32) ==> result == (127i32, ExecRefusal::NotDir),
        errno == Some(21i32) && !dir ==> result == (127i32, ExecRefusal::Other),
        errno == None::<i32> ==> result == (127i32, ExecRefusal::Other),
        (forall|e: i32| errno == Some(e) && e != 2 && e != 8 && e != 13 && e != 20 && e != 21 ==> result == (127i32, ExecRefusal::Other)),
        result.0 == 126 || result.0 == 127 || result.0 == 255,
        result.0 == 255 ==> !init,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let a = exec_refusal(Some(13), true, false, false);
    assert(a == (126i32, ExecRefusal::Denied));
    let b = exec_refusal(Some(13), true, true, false);
    assert(b == (126i32, ExecRefusal::DirDenied));
    let c = exec_refusal(Some(21), true, true, true);
    assert(c == (126i32, ExecRefusal::DirDenied));
    let d = exec_refusal(Some(21), true, false, false);
    assert(d == (127i32, ExecRefusal::Other));
    let e = exec_refusal(Some(2), false, false, false);
    assert(e == (127i32, ExecRefusal::Missing));
    let f = exec_refusal(Some(8), true, false, false);
    assert(f == (255i32, ExecRefusal::Format));
    let g = exec_refusal(Some(8), true, false, true);
    assert(g == (126i32, ExecRefusal::QuotedFormat));
    let h = exec_refusal(Some(2), true, false, false);
    assert(h == (255i32, ExecRefusal::InterpreterMissing));
    let i = exec_refusal(Some(2), true, false, true);
    assert(i == (127i32, ExecRefusal::InterpreterMissing));
    let j = exec_refusal(Some(20), false, false, true);
    assert(j == (127i32, ExecRefusal::NotDir));
    let k = exec_refusal(None, true, true, true);
    assert(k == (127i32, ExecRefusal::Other));
    let l = exec_refusal(Some(1), true, true, false);
    assert(l == (127i32, ExecRefusal::Other));
    let m = exec_refusal(Some(-13), true, true, false);
    assert(m == (127i32, ExecRefusal::Other));
}

}
