use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

/// `u8::is_ascii_graphic`: '!' (0x21) to '~' (0x7E).
spec fn graphic(b: u8) -> bool {
    33 <= b <= 126
}

/// A name the engine may pass to the kernel: 1 to 255 printable ASCII bytes.
spec fn good_name(name: Seq<u8>) -> bool {
    1 <= name.len() <= 255 && forall|i: int| 0 <= i < name.len() ==> graphic(#[trigger] name[i])
}

spec fn confining(host: HostKind) -> bool {
    host == HostKind::Loaded || host == HostKind::Failed
}

fn engine_choice(asked: Asked, name: &[u8], privileged: bool, host: HostKind) -> (result: Choice)
    ensures
        // A Localhost profile: a bad name fails on every host, then a host
        // that confines nothing refuses it, else it is used iff loaded
        // (privileged changes nothing).
        asked == Asked::Localhost && !good_name(name@) ==> result == Choice::BadName,
        asked == Asked::Localhost && good_name(name@) && !confining(host) ==> result == Choice::CannotApply,
        asked == Asked::Localhost && good_name(name@) && confining(host) ==> result == Choice::NameIfLoaded,
        // Anything else on a host that confines nothing: no option at all.
        asked != Asked::Localhost && !confining(host) ==> result == Choice::Empty,
        // On a confining host.
        asked == Asked::Unconfined && confining(host) ==> result == Choice::Unconfined,
        asked == Asked::RuntimeDefault && confining(host) && privileged ==> result == Choice::Unconfined,
        asked == Asked::RuntimeDefault && host == HostKind::Loaded && !privileged ==> result == Choice::Default,
        asked == Asked::RuntimeDefault && host == HostKind::Failed && !privileged ==> result == Choice::DefaultFailed,
        // The name is never read for the other two.
        asked != Asked::Localhost ==> result != Choice::BadName && result != Choice::NameIfLoaded,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let empty: [u8; 0] = [];
    let p: [u8; 1] = [112];
    // a name of exactly 255 bytes is fine, 256 is not
    let mut long: Vec<u8> = Vec::new();
    let mut k = 0usize;
    while k < 255
        invariant
            k <= 255,
            long@.len() == k,
            forall|j: int| 0 <= j < k ==> long@[j] == 120u8,
        decreases 255 - k,
    {
        long.push(120u8);
        k += 1;
    }
    let r = engine_choice(Asked::Localhost, long.as_slice(), false, HostKind::Loaded);
    assert(r == Choice::NameIfLoaded);
    long.push(120u8);
    let r = engine_choice(Asked::Localhost, long.as_slice(), false, HostKind::Loaded);
    assert(r == Choice::BadName);
    let r = engine_choice(Asked::Localhost, &empty, false, HostKind::Loaded);
    assert(r == Choice::BadName);
    // "a b" and "a~"
    let space: [u8; 3] = [97, 32, 98];
    let r = engine_choice(Asked::Localhost, &space, false, HostKind::Absent);
    assert(r == Choice::BadName) by { assert(!graphic(space@[1])); }
    let tilde: [u8; 2] = [97, 126];
    let r = engine_choice(Asked::Localhost, &tilde, true, HostKind::Failed);
    assert(r == Choice::NameIfLoaded);
    let r = engine_choice(Asked::Localhost, &p, false, HostKind::Absent);
    assert(r == Choice::CannotApply);
    let r = engine_choice(Asked::Localhost, &p, true, HostKind::NoPermission);
    assert(r == Choice::CannotApply);
    let r = engine_choice(Asked::RuntimeDefault, &empty, false, HostKind::Absent);
    assert(r == Choice::Empty);
    let r = engine_choice(Asked::Unconfined, &empty, true, HostKind::NoPermission);
    assert(r == Choice::Empty);
    let r = engine_choice(Asked::RuntimeDefault, &empty, false, HostKind::Loaded);
    assert(r == Choice::Default);
    let r = engine_choice(Asked::RuntimeDefault, &empty, true, HostKind::Loaded);
    assert(r == Choice::Unconfined);
    let r = engine_choice(Asked::RuntimeDefault, &empty, false, HostKind::Failed);
    assert(r == Choice::DefaultFailed);
    let r = engine_choice(Asked::RuntimeDefault, &empty, true, HostKind::Failed);
    assert(r == Choice::Unconfined);
    let r = engine_choice(Asked::Unconfined, &empty, false, HostKind::Failed);
    assert(r == Choice::Unconfined);
}

}
