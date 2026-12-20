use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// The transfer codings are acceptable: none, or one that is `chunked`.
spec fn coding_ok(codings: usize, first_coding_chunked: bool) -> bool {
    codings == 0 || (codings == 1 && first_coding_chunked)
}

// The end of the body can be read one way only.
spec fn unambiguous(lengths: usize, lengths_agree: bool, codings: usize) -> bool {
    lengths_agree && (lengths == 0 || codings == 0)
}

fn framing_verdict(lengths: usize, lengths_agree: bool, first_length_valid: bool, codings: usize, first_coding_chunked: bool, http10: bool) -> (result: Framing)
    ensures
        (result == Framing::Coding) == !coding_ok(codings, first_coding_chunked),
        (result == Framing::Ambiguous) == (coding_ok(codings, first_coding_chunked) && !unambiguous(lengths, lengths_agree, codings)),
        (result == Framing::CodingInHttp10) == (coding_ok(codings, first_coding_chunked) && unambiguous(lengths, lengths_agree, codings) && http10 && codings > 0),
        (result == Framing::InvalidLength) == (coding_ok(codings, first_coding_chunked) && unambiguous(lengths, lengths_agree, codings) && !(http10 && codings > 0) && lengths > 0 && !first_length_valid),
        (result == Framing::Sound) == (coding_ok(codings, first_coding_chunked) && unambiguous(lengths, lengths_agree, codings) && !(http10 && codings > 0) && (lengths == 0 || first_length_valid)),
        result == Framing::Sound ==> lengths == 0 || codings == 0,
        result == Framing::Sound ==> codings <= 1,
        result == Framing::Sound && http10 ==> codings == 0,
{
/* EXECUTABLE_BODY */
}

fn main() {
    // No framing headers: no body.
    let r = framing_verdict(0, true, true, 0, false, false);
    assert(r == Framing::Sound);
    let r = framing_verdict(0, true, true, 0, false, true);
    assert(r == Framing::Sound);
    // One valid length, or repeats of the same one.
    let r = framing_verdict(1, true, true, 0, false, true);
    assert(r == Framing::Sound);
    let r = framing_verdict(usize::MAX, true, true, 0, false, false);
    assert(r == Framing::Sound);
    // One chunked coding in HTTP/1.1.
    let r = framing_verdict(0, true, true, 1, true, false);
    assert(r == Framing::Sound);
    // Two codings, even both chunked, or one other coding: 501, also beside a length.
    let r = framing_verdict(0, true, true, 2, true, false);
    assert(r == Framing::Coding);
    let r = framing_verdict(0, true, true, 1, false, false);
    assert(r == Framing::Coding);
    let r = framing_verdict(2, false, false, usize::MAX, false, true);
    assert(r == Framing::Coding);
    // Differing lengths, or a length beside chunked.
    let r = framing_verdict(2, false, true, 0, false, false);
    assert(r == Framing::Ambiguous);
    let r = framing_verdict(1, true, true, 1, true, false);
    assert(r == Framing::Ambiguous);
    let r = framing_verdict(1, true, false, 1, true, true);
    assert(r == Framing::Ambiguous);
    // Chunked in HTTP/1.0.
    let r = framing_verdict(0, true, true, 1, true, true);
    assert(r == Framing::CodingInHttp10);
    // A length that is not a number.
    let r = framing_verdict(1, true, false, 0, false, false);
    assert(r == Framing::InvalidLength);
    let r = framing_verdict(3, true, false, 0, false, true);
    assert(r == Framing::InvalidLength);
}

}
