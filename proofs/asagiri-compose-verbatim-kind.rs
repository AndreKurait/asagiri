use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// The text starts with `\\?\`.
spec fn verbatim_prefix(s: Seq<u8>) -> bool {
    s.len() >= 4 && s[0] == 92u8 && s[1] == 92u8 && s[2] == 63u8 && s[3] == 92u8
}

// `\\?\UNC\`, the three letters in any ASCII case.
spec fn unc_form(s: Seq<u8>) -> bool {
    verbatim_prefix(s) && s.len() >= 8
        && (s[4] == 85u8 || s[4] == 117u8)
        && (s[5] == 78u8 || s[5] == 110u8)
        && (s[6] == 67u8 || s[6] == 99u8)
        && s[7] == 92u8
}

spec fn ascii_letter(c: u8) -> bool {
    (65u8 <= c && c <= 90u8) || (97u8 <= c && c <= 122u8)
}

// `\\?\` then an ASCII drive letter and `:`.
spec fn drive_form(s: Seq<u8>) -> bool {
    verbatim_prefix(s) && s.len() >= 6 && ascii_letter(s[4]) && s[5] == 58u8
}

// The first `n` bytes are ASCII.
spec fn ascii_head(s: Seq<u8>, n: int) -> bool {
    s.len() >= n && forall|j: int| 0 <= j < n ==> #[trigger] s[j] < 128u8
}

fn verbatim_kind(s: &[u8]) -> (result: Verbatim)
    ensures
        unc_form(s@) ==> result == Verbatim::Unc,
        !unc_form(s@) && drive_form(s@) ==> result == Verbatim::Drive,
        !unc_form(s@) && !drive_form(s@) ==> result == Verbatim::Plain,
        result == Verbatim::Unc ==> ascii_head(s@, 8),
        result == Verbatim::Drive ==> ascii_head(s@, 6),
{
/* EXECUTABLE_BODY */
}

fn main() {
    let unc: [u8; 9] = [92, 92, 63, 92, b'U', b'N', b'C', 92, b's'];
    let r = verbatim_kind(&unc);
    assert(r == Verbatim::Unc);
    let lower_unc: [u8; 8] = [92, 92, 63, 92, b'u', b'n', b'c', 92];
    let r = verbatim_kind(&lower_unc);
    assert(r == Verbatim::Unc);
    let mixed_unc: [u8; 8] = [92, 92, 63, 92, b'U', b'n', b'C', 92];
    let r = verbatim_kind(&mixed_unc);
    assert(r == Verbatim::Unc);
    let unc_no_slash: [u8; 8] = [92, 92, 63, 92, b'U', b'N', b'C', b'x'];
    let r = verbatim_kind(&unc_no_slash);
    assert(r == Verbatim::Plain);
    let short_unc: [u8; 7] = [92, 92, 63, 92, b'U', b'N', b'C'];
    let r = verbatim_kind(&short_unc);
    assert(r == Verbatim::Plain);
    let drive: [u8; 7] = [92, 92, 63, 92, b'C', b':', 92];
    let r = verbatim_kind(&drive);
    assert(r == Verbatim::Drive);
    let bare_drive: [u8; 6] = [92, 92, 63, 92, b'd', b':'];
    let r = verbatim_kind(&bare_drive);
    assert(r == Verbatim::Drive);
    let digit_drive: [u8; 6] = [92, 92, 63, 92, b'1', b':'];
    let r = verbatim_kind(&digit_drive);
    assert(r == Verbatim::Plain);
    let no_colon: [u8; 6] = [92, 92, 63, 92, b'C', b'x'];
    let r = verbatim_kind(&no_colon);
    assert(r == Verbatim::Plain);
    let device: [u8; 7] = [92, 92, b'.', 92, b'C', b':', 92];
    let r = verbatim_kind(&device);
    assert(r == Verbatim::Plain);
    let only_prefix: [u8; 5] = [92, 92, 63, 92, b'C'];
    let r = verbatim_kind(&only_prefix);
    assert(r == Verbatim::Plain);
    let unix: [u8; 2] = [b'/', b'w'];
    let r = verbatim_kind(&unix);
    assert(r == Verbatim::Plain);
    let empty: [u8; 0] = [];
    let r = verbatim_kind(&empty);
    assert(r == Verbatim::Plain);
    // A multi-byte character right after `\\?\`: no form, nothing is cut.
    let wide: [u8; 7] = [92, 92, 63, 92, 0xe6, 0xa1, 0xa5];
    let r = verbatim_kind(&wide);
    assert(r == Verbatim::Plain);
}

}
