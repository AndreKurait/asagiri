//! The verdict on a request's body framing, from what its Content-Length and
//! Transfer-Encoding headers say (RFC 9112 §6.1-6.3, and Docker's answers).

/// What a request's framing headers leave of the end of its body.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Framing {
    /// One reading only: no body, one length, or a single `chunked`.
    Sound,
    /// A transfer coding other than a single `chunked` (Docker answers 501).
    Coding,
    /// Lengths that differ, or a length beside a transfer coding.
    Ambiguous,
    /// A transfer coding in an HTTP/1.0 request, which has none.
    CodingInHttp10,
    /// A Content-Length that is not a decimal number.
    InvalidLength,
}

/// The verdict for `lengths` Content-Length and `codings` Transfer-Encoding
/// headers, given whether the lengths are all the same text, whether the
/// first length is a valid number, whether the first coding is `chunked`
/// and whether the request is HTTP/1.0. A coding fault wins over the others.
pub(super) fn framing_verdict(lengths: usize, lengths_agree: bool, first_length_valid: bool, codings: usize, first_coding_chunked: bool, http10: bool) -> Framing {
    if codings > 1 || (codings > 0 && !first_coding_chunked) {
        return Framing::Coding;
    }
    if !lengths_agree || (lengths > 0 && codings > 0) {
        return Framing::Ambiguous;
    }
    if http10 && codings > 0 {
        return Framing::CodingInHttp10;
    }
    if lengths > 0 && !first_length_valid {
        return Framing::InvalidLength;
    }
    Framing::Sound
}
