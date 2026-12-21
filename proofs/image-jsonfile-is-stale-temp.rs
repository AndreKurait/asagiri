use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// ".corrupt-"
spec fn corrupt() -> Seq<u8> {
    seq![46u8, 99u8, 111u8, 114u8, 114u8, 117u8, 112u8, 116u8, 45u8]
}

// ".tmp"
spec fn tmp() -> Seq<u8> {
    seq![46u8, 116u8, 109u8, 112u8]
}

// `p` occurs in `s` at `i`.
spec fn occurs_at(s: Seq<u8>, i: int, p: Seq<u8>) -> bool {
    0 <= i && i + p.len() <= s.len() && s.subrange(i, i + p.len()) == p
}

// `file` starts with `name` and a '.', ends with ".tmp" and holds no ".corrupt-".
spec fn stale(file: Seq<u8>, name: Seq<u8>) -> bool {
    &&& file.len() > name.len()
    &&& file.subrange(0, name.len() as int) == name
    &&& file[name.len() as int] == 46u8
    &&& occurs_at(file, file.len() - 4, tmp())
    &&& forall|i: int| !occurs_at(file, i, corrupt())
}

fn is_stale_temp(file: &[u8], name: &[u8]) -> (result: bool)
    ensures
        result == stale(file@, name@),
        result ==> file@ != name@,
{
/* EXECUTABLE_BODY */
}

fn main() {
    // name "l.j"; files "l.j.1.2.tmp", "l.j.tmp", "l.j", "l.j.corrupt-1.tmp", "o.j.1.tmp", "l.jx.tmp"
    let name: [u8; 3] = [108, 46, 106];
    let temp: [u8; 11] = [108, 46, 106, 46, 49, 46, 50, 46, 116, 109, 112];
    let r = is_stale_temp(&temp, &name);
    assert(temp@.subrange(0, 3) == name@);
    assert(temp@.subrange(7, 11) == tmp());
    assert(r);
    let short: [u8; 7] = [108, 46, 106, 46, 116, 109, 112];
    let r = is_stale_temp(&short, &name);
    assert(short@.subrange(0, 3) == name@);
    assert(short@.subrange(3, 7) == tmp());
    assert(r);
    let itself: [u8; 3] = [108, 46, 106];
    let r = is_stale_temp(&itself, &name);
    assert(!r);
    let kept: [u8; 17] = [108, 46, 106, 46, 99, 111, 114, 114, 117, 112, 116, 45, 49, 46, 116, 109, 112];
    let r = is_stale_temp(&kept, &name);
    assert(kept@.subrange(3, 12) == corrupt());
    assert(occurs_at(kept@, 3, corrupt()));
    assert(!r);
    let other: [u8; 9] = [111, 46, 106, 46, 49, 46, 116, 109, 112];
    let r = is_stale_temp(&other, &name);
    assert(other@.subrange(0, 3)[0] != name@[0]);
    assert(!r);
    let longer: [u8; 8] = [108, 46, 106, 120, 46, 116, 109, 112];
    let r = is_stale_temp(&longer, &name);
    assert(!r);
    let not_tmp: [u8; 8] = [108, 46, 106, 46, 49, 46, 116, 120];
    let r = is_stale_temp(&not_tmp, &name);
    assert(!r);
}

}
