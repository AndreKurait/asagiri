use vstd::prelude::*;

verus! {

/// d's identity is readable and d is self-issued: its issuer is its subject.
spec fn self_issued(d_identity: Option<(&[u8], &[u8], &[u8])>) -> bool {
    match d_identity {
        Some((issuer, subject, _)) => issuer@ =~= subject@,
        None => false,
    }
}

/// c's identity has the subject and public key of d's.
spec fn same_name_and_key(c_identity: Option<(&[u8], &[u8], &[u8])>, d_identity: Option<(&[u8], &[u8], &[u8])>) -> bool {
    match (c_identity, d_identity) {
        (Some((_, subject, key)), Some((_, d_subject, d_key))) => subject@ =~= d_subject@ && key@ =~= d_key@,
        _ => false,
    }
}

fn same_root_of(c: &[u8], d: &[u8], c_identity: Option<(&[u8], &[u8], &[u8])>, d_identity: Option<(&[u8], &[u8], &[u8])>) -> (result: bool)
    ensures
        c_identity.is_some() && self_issued(d_identity) ==> result == same_name_and_key(c_identity, d_identity),
        !(c_identity.is_some() && self_issued(d_identity)) ==> result == (c@ =~= d@),
{
/* EXECUTABLE_BODY */
}

fn main() {
    let root: [u8; 3] = [1, 1, 7];
    let reissue: [u8; 3] = [1, 1, 8];
    let cross: [u8; 3] = [2, 1, 7];
    let other: [u8; 3] = [3, 3, 9];
    let r: &[u8] = &[1];
    let x: &[u8] = &[2];
    let o: &[u8] = &[3];
    let k: &[u8] = &[7];
    let ko: &[u8] = &[9];
    let root_id = Some((r, r, k));
    let cross_id = Some((x, r, k));
    let other_id = Some((o, o, ko));
    // A distrusted self-issued root takes its re-issue and the
    // cross-certificate for its key with it.
    let a = same_root_of(&reissue, &root, root_id, root_id);
    assert(a);
    let b = same_root_of(&cross, &root, cross_id, root_id);
    assert(b);
    // A distrusted cross-certificate matches only its own bytes.
    let c = same_root_of(&root, &cross, root_id, cross_id);
    assert(!c);
    let d = same_root_of(&cross, &cross, cross_id, cross_id);
    assert(d);
    // Another name or key is never matched.
    let e = same_root_of(&other, &root, other_id, root_id);
    assert(!e);
    let same_subject_other_key = Some((r, r, ko));
    let f = same_root_of(&reissue, &root, same_subject_other_key, root_id);
    assert(!f);
    // Unreadable certificates are compared whole.
    let one: [u8; 1] = [1];
    let two: [u8; 1] = [2];
    let g = same_root_of(&one, &one, None, None);
    assert(g);
    let h = same_root_of(&one, &two, None, None);
    assert(!h);
    let i = same_root_of(&reissue, &root, None, root_id);
    assert(!i);
    let j = same_root_of(&root, &root, root_id, None);
    assert(j);
}

}
