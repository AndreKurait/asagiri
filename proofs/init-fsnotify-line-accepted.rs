use vstd::prelude::*;

verus! {

/// A newline, carriage return or NUL.
spec fn bad_byte(b: u8) -> bool {
    b == 10 || b == 13 || b == 0
}

/// A `..` component starts at `i`: two dots between slashes or the path's
/// ends (what `path.split('/').any(|part| part == "..")` finds).
spec fn dotdot_at(p: Seq<u8>, i: int) -> bool {
    &&& 0 <= i && i + 1 < p.len()
    &&& i == 0 || p[i - 1] == 47
    &&& p[i] == 46 && p[i + 1] == 46
    &&& i + 2 == p.len() || p[i + 2] == 47
}

/// Short enough for the kernel, no control byte, no `..` component.
spec fn clean(p: Seq<u8>) -> bool {
    &&& p.len() < 4096
    &&& forall|i: int| 0 <= i < p.len() ==> !bad_byte(#[trigger] p[i])
    &&& forall|i: int| !dotdot_at(p, i)
}

/// "/mnt/mac/" followed by at least one byte.
spec fn under_mac(p: Seq<u8>) -> bool {
    p.len() > 9 && p.subrange(0, 9) == seq![47u8, 109u8, 110u8, 116u8, 47u8, 109u8, 97u8, 99u8, 47u8]
}

/// "/mnt/mac" itself.
spec fn mac_root(p: Seq<u8>) -> bool {
    p == seq![47u8, 109u8, 110u8, 116u8, 47u8, 109u8, 97u8, 99u8]
}

/// The op is the one ASCII letter `c`.
spec fn op_is(op: Seq<u8>, c: u8) -> bool {
    op.len() == 1 && op[0] == c
}

spec fn accepted(op: Seq<u8>, p: Seq<u8>, wsl: bool) -> bool {
    clean(p) && (
        ((op_is(op, 67) || op_is(op, 77) || op_is(op, 65) || op_is(op, 68)) && (under_mac(p) || wsl))
        || ((op_is(op, 76) || op_is(op, 69)) && mac_root(p))
        || ((op_is(op, 80) || op_is(op, 85)) && wsl)
    )
}

fn line_accepted(op: &[u8], path: &[u8], wsl_drive: bool) -> (result: bool)
    ensures
        result == accepted(op@, path@, wsl_drive),
        result ==> clean(path@),
        result ==> op@.len() == 1,
        !wsl_drive && result ==> under_mac(path@) || mac_root(path@),
{
/* EXECUTABLE_BODY */
}

fn main() {
    let file: [u8; 12] = [47, 109, 110, 116, 47, 109, 97, 99, 47, 85, 47, 97]; // /mnt/mac/U/a
    let m: [u8; 1] = [77];
    let r = line_accepted(&m, &file, false);
    proof { assert(file@.subrange(0, 9) =~= seq![47u8, 109u8, 110u8, 116u8, 47u8, 109u8, 97u8, 99u8, 47u8]); }
    assert(r);
    // An unknown op, or an op of two bytes.
    let x: [u8; 1] = [88];
    let r = line_accepted(&x, &file, false);
    assert(!r);
    let mm: [u8; 2] = [77, 77];
    let r = line_accepted(&mm, &file, true);
    assert(!r);
    // "/mnt/mac/" alone is not under it; "/mnt/mac" is the root for L and E only.
    let slash: [u8; 9] = [47, 109, 110, 116, 47, 109, 97, 99, 47];
    let r = line_accepted(&m, &slash, false);
    assert(!r);
    let root: [u8; 8] = [47, 109, 110, 116, 47, 109, 97, 99];
    let l: [u8; 1] = [76];
    let r = line_accepted(&l, &root, false);
    proof { assert(root@ =~= seq![47u8, 109u8, 110u8, 116u8, 47u8, 109u8, 97u8, 99u8]); }
    assert(r);
    let r = line_accepted(&m, &root, false);
    assert(!r);
    let r = line_accepted(&l, &file, false);
    assert(!r);
    // "/mnt/mac/../e": a `..` component; "/mnt/mac/..e" is a name.
    let up: [u8; 13] = [47, 109, 110, 116, 47, 109, 97, 99, 47, 46, 46, 47, 101];
    let r = line_accepted(&m, &up, false);
    proof { assert(dotdot_at(up@, 9)); }
    assert(!r);
    let name: [u8; 12] = [47, 109, 110, 116, 47, 109, 97, 99, 47, 46, 46, 101];
    let r = line_accepted(&m, &name, false);
    proof { assert(name@.subrange(0, 9) =~= seq![47u8, 109u8, 110u8, 116u8, 47u8, 109u8, 97u8, 99u8, 47u8]); }
    assert(r);
    // A trailing `..`, and a newline.
    let tail: [u8; 11] = [47, 109, 110, 116, 47, 109, 97, 99, 47, 46, 46];
    let r = line_accepted(&m, &tail, true);
    proof { assert(dotdot_at(tail@, 9)); }
    assert(!r);
    let nl: [u8; 11] = [47, 109, 110, 116, 47, 109, 97, 99, 47, 97, 10];
    let r = line_accepted(&m, &nl, true);
    proof { assert(bad_byte(nl@[10])); }
    assert(!r);
    // P and U need a WSL drive path; so does M outside /mnt/mac.
    let etc: [u8; 4] = [47, 101, 116, 99];
    let p: [u8; 1] = [80];
    let r = line_accepted(&p, &etc, true);
    assert(r);
    let r = line_accepted(&p, &file, false);
    assert(!r);
    let r = line_accepted(&m, &etc, false);
    assert(!r);
    let r = line_accepted(&m, &etc, true);
    assert(r);
}

}
