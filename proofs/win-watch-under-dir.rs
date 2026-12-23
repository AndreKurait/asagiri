use vstd::prelude::*;

verus! {

/// What `u8::to_ascii_lowercase` makes of a byte.
spec fn lower(b: u8) -> u8 {
    if 65 <= b <= 90 { (b + 32) as u8 } else { b }
}

/// `path` starts with `parent`, up to ASCII case.
spec fn prefix_ci(path: Seq<u8>, parent: Seq<u8>) -> bool {
    path.len() >= parent.len() && forall|i: int| 0 <= i < parent.len() ==> lower(#[trigger] path[i]) == lower(parent[i])
}

/// Byte 92 is `\`.
spec fn covers(parent: Seq<u8>, path: Seq<u8>, exclude_self: bool) -> bool {
    prefix_ci(path, parent)
        && !(exclude_self && path.len() == parent.len())
        && ((parent.len() > 0 && parent.last() == 92) || path.len() == parent.len() || path[parent.len() as int] == 92)
}

fn under_dir(parent: &[u8], path: &[u8], exclude_self: bool) -> (result: bool)
    ensures
        result == covers(parent@, path@, exclude_self),
        result ==> path@.len() >= parent@.len(),
        exclude_self && path@.len() == parent@.len() ==> !result,
        result && path@.len() > parent@.len() && !(parent@.len() > 0 && parent@.last() == 92) ==> path@[parent@.len() as int] == 92,
{
/* EXECUTABLE_BODY */
}

fn main() {
    // C:\app
    let app: [u8; 6] = [67, 58, 92, 97, 112, 112];
    // c:\APP\src
    let src: [u8; 10] = [99, 58, 92, 65, 80, 80, 92, 115, 114, 99];
    let r = under_dir(&app, &src, true);
    assert(r);
    // C:\application is not below C:\app.
    let application: [u8; 14] = [67, 58, 92, 97, 112, 112, 108, 105, 99, 97, 116, 105, 111, 110];
    let r = under_dir(&app, &application, false);
    assert(!r);
    // C:\app itself: covered as a file path, not as another recursive watch.
    let r = under_dir(&app, &app, false);
    assert(r);
    let r = under_dir(&app, &app, true);
    assert(!r);
    // C:\ covers C:\app.
    let root: [u8; 3] = [67, 58, 92];
    let r = under_dir(&root, &app, true);
    assert(r);
    // A shorter path is never below.
    let r = under_dir(&app, &root, false);
    assert(!r);
    // D:\app is another drive.
    let d_app: [u8; 6] = [68, 58, 92, 97, 112, 112];
    let r = under_dir(&app, &d_app, false);
    assert(lower(d_app@[0]) != lower(app@[0]));
    assert(!r);
    // Non-ASCII bytes compare exactly: 0xe6 is not 0xc6.
    let wide: [u8; 3] = [0xe6, 0xa1, 0xa5];
    let other: [u8; 3] = [0xc6, 0xa1, 0xa5];
    let r = under_dir(&wide, &other, false);
    assert(lower(other@[0]) != lower(wide@[0]));
    assert(!r);
}

}
