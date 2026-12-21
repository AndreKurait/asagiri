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

/// The bytes of the Administrators group's SID, `S-1-5-32-544`.
spec fn admins_sid() -> Seq<u8> {
    seq![0x53u8, 0x2d, 0x31, 0x2d, 0x35, 0x2d, 0x33, 0x32, 0x2d, 0x35, 0x34, 0x34]
}

/// The original: Medium integrity or above, and the user is this user or
/// SYSTEM, or the owner is Administrators.
spec fn trusted(user: Seq<char>, owner: Option<Seq<char>>, rid: u32, me: Option<Seq<char>>) -> bool {
    rid >= 0x2000 && (
        (match me { Some(m) => ascii_eq(encode_utf8(user), encode_utf8(m)), None => false })
        || ascii_eq(encode_utf8(user), system_sid())
        || (match owner { Some(o) => ascii_eq(encode_utf8(o), admins_sid()), None => false })
    )
}

spec fn view_of(s: Option<&str>) -> Option<Seq<char>> {
    match s { Some(t) => Some(t@), None => None }
}

/* EXECUTABLE_ITEMS */

fn is_trusted_token(user_sid: &str, owner_sid: Option<&str>, integrity_rid: u32, current_user_sid: Option<&str>) -> (result: bool)
    ensures
        result <==> trusted(user_sid@, view_of(owner_sid), integrity_rid, view_of(current_user_sid)),
        integrity_rid < 0x2000 ==> !result,
        SECURITY_MANDATORY_MEDIUM_RID == 0x2000,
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
        reveal_strlit("s-1-5-32-544");
        is_ascii_chars_encode_utf8("s-1-5-32-544"@);
        reveal_strlit("S-1-5-21-1-2-3-1000");
        is_ascii_chars_encode_utf8("S-1-5-21-1-2-3-1000"@);
        reveal_strlit("s-1-5-21-1-2-3-1000");
        is_ascii_chars_encode_utf8("s-1-5-21-1-2-3-1000"@);
        reveal_strlit("S-1-5-21-1-2-3-1001");
        is_ascii_chars_encode_utf8("S-1-5-21-1-2-3-1001"@);
        reveal_strlit("");
        is_ascii_chars_encode_utf8(""@);
        // This user and another differ in their last byte.
        assert(lower(encode_utf8("S-1-5-21-1-2-3-1001"@)[18]) != lower(encode_utf8("S-1-5-21-1-2-3-1000"@)[18]));
    }
    let me = Some("S-1-5-21-1-2-3-1000");
    let own = is_trusted_token("S-1-5-21-1-2-3-1000", Some("S-1-5-21-1-2-3-1000"), 0x2000, me);
    assert(own);
    let own_case = is_trusted_token("s-1-5-21-1-2-3-1000", None, 0x2000, me);
    assert(own_case);
    let own_admin = is_trusted_token("S-1-5-21-1-2-3-1000", Some("S-1-5-32-544"), 0x3000, me);
    assert(own_admin);
    let system = is_trusted_token("S-1-5-18", Some("S-1-5-18"), 0x4000, me);
    assert(system);
    let system_lower = is_trusted_token("s-1-5-18", None, 0x2000, None);
    assert(system_lower);
    let other_admin = is_trusted_token("S-1-5-21-1-2-3-1001", Some("S-1-5-32-544"), 0x3000, me);
    assert(other_admin);
    let other_admin_lower = is_trusted_token("S-1-5-21-1-2-3-1001", Some("s-1-5-32-544"), 0x2000, None);
    assert(other_admin_lower);
    let other = is_trusted_token("S-1-5-21-1-2-3-1001", Some("S-1-5-21-1-2-3-1001"), 0x2000, me);
    assert(!other);
    let other_no_me = is_trusted_token("S-1-5-21-1-2-3-1000", Some("S-1-5-21-1-2-3-1000"), 0x2000, None);
    assert(!other_no_me);
    let low = is_trusted_token("S-1-5-21-1-2-3-1000", Some("S-1-5-21-1-2-3-1000"), 0x1fff, me);
    assert(!low);
    let low_system = is_trusted_token("S-1-5-18", Some("S-1-5-32-544"), 0x1000, me);
    assert(!low_system);
    let untrusted = is_trusted_token("S-1-5-21-1-2-3-1000", Some("S-1-5-21-1-2-3-1000"), 0, me);
    assert(!untrusted);
    let local_service = is_trusted_token("S-1-5-19", Some("S-1-5-19"), 0x4000, me);
    assert(!local_service);
    let no_owner = is_trusted_token("S-1-5-19", None, u32::MAX, None);
    assert(!no_owner);
    let empty_me = is_trusted_token("", None, 0x2000, Some(""));
    assert(empty_me);
    let empty_user = is_trusted_token("", None, 0x2000, me);
    assert(!empty_user);
}

}
