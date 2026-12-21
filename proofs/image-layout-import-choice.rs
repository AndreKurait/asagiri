use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

/// `/`, `:` or `@`: what makes a name a full reference.
spec fn is_sep(b: u8) -> bool {
    b == 47u8 || b == 58u8 || b == 64u8
}

/// `str::contains(['/', ':', '@'])`.
spec fn full_ref(s: Seq<u8>) -> bool {
    exists|i: int| 0 <= i < s.len() && is_sep(#[trigger] s[i])
}

/// `s.strip_prefix(p)` succeeds and the rest is empty or starts with a
/// separator.
spec fn under_prefix(s: Seq<u8>, p: Seq<u8>) -> bool {
    s.len() >= p.len()
        && (forall|i: int| 0 <= i < p.len() ==> s[i] == #[trigger] p[i])
        && (s.len() == p.len() || is_sep(s[p.len() as int]))
}

/// containerd's translate, kept only when it returns the name unchanged
/// (image name) or anything (ref name).
spec fn choice(image: Seq<u8>, r: Seq<u8>, p: Seq<u8>, overwrite: bool) -> ImportChoice {
    if p.len() == 0 {
        ImportChoice::Unnamed
    } else if image.len() > 0 {
        if full_ref(image) && (overwrite || under_prefix(image, p)) { ImportChoice::ImageName } else { ImportChoice::Unnamed }
    } else if r.len() > 0 {
        if !full_ref(r) {
            ImportChoice::Tagged
        } else if overwrite || under_prefix(r, p) {
            ImportChoice::RefName
        } else {
            ImportChoice::Unnamed
        }
    } else {
        ImportChoice::Unnamed
    }
}

fn import_choice(image_name: &[u8], ref_name: &[u8], prefix: &[u8], overwrite: bool) -> (result: ImportChoice)
    ensures
        result == choice(image_name@, ref_name@, prefix@, overwrite),
        prefix@.len() == 0 ==> result == ImportChoice::Unnamed,
        image_name@.len() > 0 ==> result == ImportChoice::ImageName || result == ImportChoice::Unnamed,
        result == ImportChoice::Tagged ==> image_name@.len() == 0 && ref_name@.len() > 0 && !full_ref(ref_name@),
        (result == ImportChoice::ImageName || result == ImportChoice::RefName) && !overwrite ==> under_prefix(if image_name@.len() > 0 { image_name@ } else { ref_name@ }, prefix@),
{
/* EXECUTABLE_BODY */
}

fn main() {
    let empty: [u8; 0] = [];
    // "v1" under "p": a bare tag.
    let v1: [u8; 2] = [118, 49];
    let p: [u8; 1] = [112];
    let r = import_choice(&empty, &v1, &p, true);
    assert(!is_sep(v1@[0]) && !is_sep(v1@[1]));
    assert(r == ImportChoice::Tagged);
    let r = import_choice(&empty, &v1, &empty, true);
    assert(r == ImportChoice::Unnamed);
    // "p/x" under "p": a full reference inside the prefix.
    let px: [u8; 3] = [112, 47, 120];
    let r = import_choice(&empty, &px, &p, false);
    assert(is_sep(px@[1]));
    assert(r == ImportChoice::RefName);
    let r = import_choice(&px, &v1, &p, false);
    assert(r == ImportChoice::ImageName);
    // "q/x" under "p": outside, kept only with overwrite.
    let qx: [u8; 3] = [113, 47, 120];
    let r = import_choice(&empty, &qx, &p, false);
    assert(is_sep(qx@[1]) && qx@[0] != p@[0]);
    assert(r == ImportChoice::Unnamed);
    let r = import_choice(&qx, &empty, &p, true);
    assert(r == ImportChoice::ImageName);
    // "pq/x" under "p": a longer component is not inside the prefix.
    let pqx: [u8; 4] = [112, 113, 47, 120];
    let r = import_choice(&empty, &pqx, &p, false);
    assert(is_sep(pqx@[2]) && !is_sep(pqx@[1]));
    assert(r == ImportChoice::Unnamed);
    // A bare image name is not used, nor the ref name after it.
    let r = import_choice(&v1, &px, &p, true);
    assert(r == ImportChoice::Unnamed);
    // "p:" under "p:": the whole name is the prefix.
    let pc: [u8; 2] = [112, 58];
    let r = import_choice(&empty, &pc, &pc, false);
    assert(is_sep(pc@[1]));
    assert(r == ImportChoice::RefName);
    let r = import_choice(&empty, &empty, &p, true);
    assert(r == ImportChoice::Unnamed);
}

}
