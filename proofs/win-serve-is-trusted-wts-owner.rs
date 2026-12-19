use vstd::prelude::*;
use vstd::utf8::*;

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

/// The bytes of SYSTEM's SID, `S-1-5-18`.
spec fn system_sid() -> Seq<u8> {
    seq![0x53u8, 0x2d, 0x31, 0x2d, 0x35, 0x2d, 0x31, 0x38]
}

/* EXECUTABLE_ITEMS */

fn is_trusted_wts_owner(user_sid: &str, session_id: u32) -> (result: bool)
    ensures
        result <==> (ascii_eq(encode_utf8(user_sid@), system_sid()) && session_id == 0),
        session_id != 0 ==> !result,
{
/* EXECUTABLE_BODY */
}

fn main() {
    proof {
        reveal_strlit("S-1-5-18");
        is_ascii_chars_encode_utf8("S-1-5-18"@);
        reveal_strlit("s-1-5-18");
        is_ascii_chars_encode_utf8("s-1-5-18"@);
        reveal_strlit("S-1-5-19");
        is_ascii_chars_encode_utf8("S-1-5-19"@);
        reveal_strlit("S-1-5-32-544");
        is_ascii_chars_encode_utf8("S-1-5-32-544"@);
        reveal_strlit("S-1-5-21-1-2-3-1000");
        is_ascii_chars_encode_utf8("S-1-5-21-1-2-3-1000"@);
        reveal_strlit("S-1-5-18 ");
        is_ascii_chars_encode_utf8("S-1-5-18 "@);
        reveal_strlit("");
        is_ascii_chars_encode_utf8(""@);
        assert(encode_utf8("S-1-5-18"@) =~= system_sid());
    }
    let system = is_trusted_wts_owner("S-1-5-18", 0);
    assert(system);
    let lower_case = is_trusted_wts_owner("s-1-5-18", 0);
    assert(lower_case);
    let other_session = is_trusted_wts_owner("S-1-5-18", 1);
    assert(!other_session);
    let last_session = is_trusted_wts_owner("S-1-5-18", u32::MAX);
    assert(!last_session);
    let local_service = is_trusted_wts_owner("S-1-5-19", 0);
    assert(!local_service);
    let admins = is_trusted_wts_owner("S-1-5-32-544", 0);
    assert(!admins);
    let user = is_trusted_wts_owner("S-1-5-21-1-2-3-1000", 0);
    assert(!user);
    let longer = is_trusted_wts_owner("S-1-5-18 ", 0);
    assert(!longer);
    let empty = is_trusted_wts_owner("", 0);
    assert(!empty);
}

}
