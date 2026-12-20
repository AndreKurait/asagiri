use vstd::prelude::*;

verus! {

/// This store saw the blob unpack to `diff_id`.
spec fn seen_as(known: Option<&str>, diff_id: Seq<char>) -> bool {
    match known {
        Some(seen) => seen@ == diff_id,
        None => false,
    }
}

fn unpack_matches(line: &str, diff_id: &str, known: Option<&str>) -> (result: bool)
    ensures
        line@ != "present"@ ==> result == (line@ == diff_id@),
        line@ == "present"@ ==> result == seen_as(known, diff_id@),
        known is None && line@ == "present"@ ==> !result,
{
/* EXECUTABLE_BODY */
}

fn main() {
    proof {
        reveal_strlit("sha256:aa");
        reveal_strlit("sha256:bb");
        reveal_strlit("present");
    }
    let d = "sha256:aa";
    let other = "sha256:bb";
    let computed = unpack_matches(d, d, None);
    assert(computed);
    let wrong = unpack_matches(other, d, Some(d));
    assert(!wrong);
    let unknown = unpack_matches("present", d, None);
    assert(!unknown);
    let elsewhere = unpack_matches("present", d, Some(other));
    assert(!elsewhere);
    let seen = unpack_matches("present", d, Some(d));
    assert(seen);
    let present_id = unpack_matches("present", "present", None);
    assert(!present_id);
    let present_seen = unpack_matches("present", "present", Some("present"));
    assert(present_seen);
}

}
