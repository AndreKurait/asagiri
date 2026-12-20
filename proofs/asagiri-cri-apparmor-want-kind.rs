use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

/// `localhost/`
spec fn localhost() -> Seq<u8> {
    seq![108u8, 111, 99, 97, 108, 104, 111, 115, 116, 47]
}

spec fn runtime_default() -> Seq<u8> {
    seq![114u8, 117, 110, 116, 105, 109, 101, 47, 100, 101, 102, 97, 117, 108, 116]
}

spec fn docker_default() -> Seq<u8> {
    seq![100u8, 111, 99, 107, 101, 114, 47, 100, 101, 102, 97, 117, 108, 116]
}

spec fn unconfined() -> Seq<u8> {
    seq![117u8, 110, 99, 111, 110, 102, 105, 110, 101, 100]
}

spec fn starts(s: Seq<u8>, p: Seq<u8>) -> bool {
    s.len() >= p.len() && forall|i: int| 0 <= i < p.len() ==> #[trigger] s[i] == p[i]
}

/// `s` is exactly the bytes of `p`.
spec fn is(s: Seq<u8>, p: Seq<u8>) -> bool {
    s.len() == p.len() && starts(s, p)
}

/// Where the name of a Localhost profile starts: after one `localhost/`.
spec fn name_at(s: Seq<u8>) -> usize {
    if starts(s, localhost()) { 10 } else { 0 }
}

/// containerd's reading of the fields.
spec fn meaning(profile: Option<(Requested, Seq<u8>)>, legacy: Seq<u8>) -> WantKind {
    match profile {
        Some((kind, r)) =>
            if kind == Requested::Localhost {
                WantKind::Localhost(name_at(r))
            } else if kind == Requested::Unknown {
                WantKind::UnknownType
            } else if r.len() > 0 {
                WantKind::RefWithoutLocalhost
            } else if kind == Requested::RuntimeDefault {
                WantKind::RuntimeDefault
            } else {
                WantKind::Unconfined
            },
        None =>
            if legacy.len() == 0 || is(legacy, runtime_default()) || is(legacy, docker_default()) {
                WantKind::RuntimeDefault
            } else if is(legacy, unconfined()) {
                WantKind::Unconfined
            } else if starts(legacy, localhost()) {
                WantKind::Localhost(10)
            } else {
                WantKind::UnknownLegacy
            },
    }
}

spec fn view(profile: Option<(Requested, &[u8])>) -> Option<(Requested, Seq<u8>)> {
    match profile {
        Some((kind, r)) => Some((kind, r@)),
        None => None,
    }
}

fn want_kind(profile: Option<(Requested, &[u8])>, legacy: &[u8]) -> (result: WantKind)
    ensures
        result == meaning(view(profile), legacy@),
        // A Localhost name starts inside its text, after exactly one ASCII
        // `localhost/` or at 0, so slicing there never panics.
        match result {
            WantKind::Localhost(at) => {
                let text = match profile { Some((_, r)) => r@, None => legacy@ };
                at <= text.len() && (at == 0 || (at == 10 && starts(text, localhost())))
            },
            _ => true,
        },
        // The structured profile, when set, decides alone.
        profile.is_some() ==> result != WantKind::UnknownLegacy,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let empty: [u8; 0] = [];
    let r = want_kind(None, &empty);
    assert(r == WantKind::RuntimeDefault);
    let rd: [u8; 15] = [114, 117, 110, 116, 105, 109, 101, 47, 100, 101, 102, 97, 117, 108, 116];
    let r = want_kind(None, &rd);
    assert(r == WantKind::RuntimeDefault) by { assert(rd@ =~= runtime_default()); }
    let dd: [u8; 14] = [100, 111, 99, 107, 101, 114, 47, 100, 101, 102, 97, 117, 108, 116];
    let r = want_kind(None, &dd);
    assert(r == WantKind::RuntimeDefault) by { assert(dd@ =~= docker_default()); }
    let un: [u8; 10] = [117, 110, 99, 111, 110, 102, 105, 110, 101, 100];
    let r = want_kind(None, &un);
    assert(r == WantKind::Unconfined) by { assert(un@ =~= unconfined()); }
    // "localhost/x" and "localhost/" (an empty name, refused later)
    let lx: [u8; 11] = [108, 111, 99, 97, 108, 104, 111, 115, 116, 47, 120];
    let r = want_kind(None, &lx);
    assert(r == WantKind::Localhost(10));
    let lo: [u8; 10] = [108, 111, 99, 97, 108, 104, 111, 115, 116, 47];
    let r = want_kind(None, &lo);
    assert(r == WantKind::Localhost(10));
    // "x": a name needs localhost/
    let x: [u8; 1] = [120];
    let r = want_kind(None, &x);
    assert(r == WantKind::UnknownLegacy);
    // the structured field wins over "unconfined"
    let r = want_kind(Some((Requested::RuntimeDefault, &empty)), &un);
    assert(r == WantKind::RuntimeDefault);
    let r = want_kind(Some((Requested::Unconfined, &empty)), &lx);
    assert(r == WantKind::Unconfined);
    // Localhost with and without the prefix
    let r = want_kind(Some((Requested::Localhost, &lx)), &empty);
    assert(r == WantKind::Localhost(10));
    let r = want_kind(Some((Requested::Localhost, &x)), &lx);
    assert(r == WantKind::Localhost(0));
    let r = want_kind(Some((Requested::Localhost, &empty)), &empty);
    assert(r == WantKind::Localhost(0));
    // a ref with another type, and an unknown type
    let r = want_kind(Some((Requested::RuntimeDefault, &x)), &empty);
    assert(r == WantKind::RefWithoutLocalhost);
    let r = want_kind(Some((Requested::Unconfined, &x)), &empty);
    assert(r == WantKind::RefWithoutLocalhost);
    let r = want_kind(Some((Requested::Unknown, &x)), &empty);
    assert(r == WantKind::UnknownType);
    let r = want_kind(Some((Requested::Unknown, &empty)), &empty);
    assert(r == WantKind::UnknownType);
}

}
