use vstd::prelude::*;

verus! {

/// ASCII lowercase of one byte, as `u8::to_ascii_lowercase`.
spec fn lower(b: u8) -> u8 {
    if 65 <= b && b <= 90 { (b + 32) as u8 } else { b }
}

/// `a` equals `b` as `<[u8]>::eq_ignore_ascii_case` (and so
/// `str::eq_ignore_ascii_case`) decides it.
spec fn ascii_eq(a: Seq<u8>, b: Seq<u8>) -> bool {
    a.len() == b.len() && forall|i: int| #![auto] 0 <= i < a.len() ==> lower(a[i]) == lower(b[i])
}

/// `Docker Inc`
spec fn docker_inc() -> Seq<u8> {
    seq![0x44u8, 0x6f, 0x63, 0x6b, 0x65, 0x72, 0x20, 0x49, 0x6e, 0x63]
}

/// `Docker Inc` in any ASCII case, then any number of `.` and nothing else.
spec fn docker_signer(s: Seq<u8>) -> bool {
    s.len() >= 10 && ascii_eq(s.subrange(0, 10), docker_inc())
        && forall|j: int| #![auto] 10 <= j < s.len() ==> s[j] == 0x2e
}

/* EXECUTABLE_ITEMS */

/// The lowercase table is `Docker Inc`, lowered.
proof fn lemma_table()
    ensures
        DOCKER_INC@.len() == 10,
        forall|i: int| #![auto] 0 <= i < 10 ==> DOCKER_INC@[i] == lower(docker_inc()[i]),
        lower(docker_inc()[9]) != 0x2e,
{
    assert(DOCKER_INC@ =~= seq![0x64u8, 0x6f, 0x63, 0x6b, 0x65, 0x72, 0x20, 0x69, 0x6e, 0x63]);
}

fn is_docker_signer_bytes(name: &[u8]) -> (result: bool)
    ensures
        result <==> docker_signer(name@),
{
/* EXECUTABLE_BODY */
}

fn main() {
    // Docker Inc
    let exact = [0x44u8, 0x6f, 0x63, 0x6b, 0x65, 0x72, 0x20, 0x49, 0x6e, 0x63];
    let r = is_docker_signer_bytes(&exact);
    assert(r) by { assert(exact@.subrange(0, 10) =~= docker_inc()); }
    // Docker Inc.
    let dot = [0x44u8, 0x6f, 0x63, 0x6b, 0x65, 0x72, 0x20, 0x49, 0x6e, 0x63, 0x2e];
    let r = is_docker_signer_bytes(&dot);
    assert(r) by { assert(dot@.subrange(0, 10) =~= docker_inc()); }
    // docker inc..
    let lower_dots = [0x64u8, 0x6f, 0x63, 0x6b, 0x65, 0x72, 0x20, 0x69, 0x6e, 0x63, 0x2e, 0x2e];
    let r = is_docker_signer_bytes(&lower_dots);
    assert(r) by { assert(ascii_eq(lower_dots@.subrange(0, 10), docker_inc())); }
    // Docker Inc X
    let suffix = [0x44u8, 0x6f, 0x63, 0x6b, 0x65, 0x72, 0x20, 0x49, 0x6e, 0x63, 0x20, 0x58];
    let r = is_docker_signer_bytes(&suffix);
    assert(!r) by { assert(suffix@[10] != 0x2e); }
    // Docker Inc . (a space before the dot is not trimmed again)
    let spaced = [0x44u8, 0x6f, 0x63, 0x6b, 0x65, 0x72, 0x20, 0x49, 0x6e, 0x63, 0x20, 0x2e];
    let r = is_docker_signer_bytes(&spaced);
    assert(!r) by { assert(spaced@[10] != 0x2e); }
    // Docker In
    let short = [0x44u8, 0x6f, 0x63, 0x6b, 0x65, 0x72, 0x20, 0x49, 0x6e];
    let r = is_docker_signer_bytes(&short);
    assert(!r);
    // Docker In.. (dots do not stand in for the c)
    let dots_for_c = [0x44u8, 0x6f, 0x63, 0x6b, 0x65, 0x72, 0x20, 0x49, 0x6e, 0x2e];
    let r = is_docker_signer_bytes(&dots_for_c);
    assert(!r) by { assert(lower(dots_for_c@[9]) != lower(docker_inc()[9])); }
    let empty: [u8; 0] = [];
    let r = is_docker_signer_bytes(&empty);
    assert(!r);
    let only_dots = [0x2eu8, 0x2e, 0x2e];
    let r = is_docker_signer_bytes(&only_dots);
    assert(!r);
}

}
