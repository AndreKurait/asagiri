use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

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

/// containerd's reading of the fields, with Localhost refused.
spec fn meaning(profile: Option<(SeccompType, Seq<u8>)>, path: Seq<u8>, privileged: bool) -> SeccompChoice {
    if privileged {
        SeccompChoice::Default
    } else {
        match profile {
            Some((kind, r)) =>
                if r.len() > 0 && kind != SeccompType::Localhost {
                    SeccompChoice::RefuseRefMismatch
                } else if kind == SeccompType::RuntimeDefault {
                    SeccompChoice::Default
                } else if kind == SeccompType::Unconfined {
                    SeccompChoice::Unconfined
                } else if kind == SeccompType::Localhost {
                    SeccompChoice::RefuseLocalhost(0)
                } else {
                    SeccompChoice::RefuseUnknownType
                },
            None =>
                if path.len() == 0 || is(path, runtime_default()) || is(path, docker_default()) {
                    SeccompChoice::Default
                } else if is(path, unconfined()) {
                    SeccompChoice::Unconfined
                } else if starts(path, localhost()) {
                    SeccompChoice::RefuseLocalhost(10)
                } else {
                    SeccompChoice::RefuseUnknownPath
                },
        }
    }
}

spec fn view(profile: Option<(SeccompType, &[u8])>) -> Option<(SeccompType, Seq<u8>)> {
    match profile {
        Some((kind, r)) => Some((kind, r@)),
        None => None,
    }
}

spec fn asks_localhost(profile: Option<(SeccompType, &[u8])>, path: Seq<u8>) -> bool {
    match profile {
        Some((kind, _)) => kind == SeccompType::Localhost,
        None => starts(path, localhost()),
    }
}

fn seccomp_choice(profile: Option<(SeccompType, &[u8])>, path: &[u8], privileged: bool) -> (result: SeccompChoice)
    ensures
        result == meaning(view(profile), path@, privileged),
        // A privileged container reads no profile.
        privileged ==> result == SeccompChoice::Default,
        // A Localhost request from an unprivileged container is never given
        // the default filter or Unconfined in its place.
        !privileged && asks_localhost(profile, path@) ==> result != SeccompChoice::Default && result != SeccompChoice::Unconfined,
        // The refused reference starts inside its text, after one ASCII
        // `localhost/` for the deprecated path, so slicing never panics.
        match result {
            SeccompChoice::RefuseLocalhost(at) => match profile {
                Some((_, r)) => at == 0,
                None => at == 10 && starts(path@, localhost()),
            },
            _ => true,
        },
{
/* EXECUTABLE_BODY */
}

fn main() {
    let empty: [u8; 0] = [];
    let rd: [u8; 15] = [114, 117, 110, 116, 105, 109, 101, 47, 100, 101, 102, 97, 117, 108, 116];
    let dd: [u8; 14] = [100, 111, 99, 107, 101, 114, 47, 100, 101, 102, 97, 117, 108, 116];
    let un: [u8; 10] = [117, 110, 99, 111, 110, 102, 105, 110, 101, 100];
    // "localhost//k" and "localhost/"
    let lk: [u8; 12] = [108, 111, 99, 97, 108, 104, 111, 115, 116, 47, 47, 107];
    let lo: [u8; 10] = [108, 111, 99, 97, 108, 104, 111, 115, 116, 47];
    let k: [u8; 2] = [47, 107];
    let r = seccomp_choice(None, &empty, false);
    assert(r == SeccompChoice::Default);
    let r = seccomp_choice(None, &rd, false);
    assert(r == SeccompChoice::Default);
    let r = seccomp_choice(None, &dd, false);
    assert(r == SeccompChoice::Default);
    let r = seccomp_choice(None, &un, false);
    assert(r == SeccompChoice::Unconfined);
    let r = seccomp_choice(None, &lk, false);
    assert(r == SeccompChoice::RefuseLocalhost(10));
    let r = seccomp_choice(None, &lo, false);
    assert(r == SeccompChoice::RefuseLocalhost(10));
    let r = seccomp_choice(None, &k, false);
    assert(r == SeccompChoice::RefuseUnknownPath);
    let r = seccomp_choice(None, &lk, true);
    assert(r == SeccompChoice::Default);
    let r = seccomp_choice(Some((SeccompType::Localhost, &k)), &empty, false);
    assert(r == SeccompChoice::RefuseLocalhost(0));
    let r = seccomp_choice(Some((SeccompType::Localhost, &empty)), &un, false);
    assert(r == SeccompChoice::RefuseLocalhost(0));
    let r = seccomp_choice(Some((SeccompType::Localhost, &k)), &empty, true);
    assert(r == SeccompChoice::Default);
    let r = seccomp_choice(Some((SeccompType::RuntimeDefault, &k)), &empty, false);
    assert(r == SeccompChoice::RefuseRefMismatch);
    let r = seccomp_choice(Some((SeccompType::Unconfined, &k)), &empty, false);
    assert(r == SeccompChoice::RefuseRefMismatch);
    let r = seccomp_choice(Some((SeccompType::Unknown, &k)), &empty, false);
    assert(r == SeccompChoice::RefuseRefMismatch);
    let r = seccomp_choice(Some((SeccompType::Unknown, &empty)), &empty, false);
    assert(r == SeccompChoice::RefuseUnknownType);
    let r = seccomp_choice(Some((SeccompType::RuntimeDefault, &empty)), &un, false);
    assert(r == SeccompChoice::Default);
    let r = seccomp_choice(Some((SeccompType::Unconfined, &empty)), &rd, false);
    assert(r == SeccompChoice::Unconfined);
}

}
