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

/// `LocalSystem`
spec fn local_system() -> Seq<u8> {
    seq![0x4cu8, 0x6f, 0x63, 0x61, 0x6c, 0x53, 0x79, 0x73, 0x74, 0x65, 0x6d]
}

/// `.\LocalSystem`
spec fn dot_local_system() -> Seq<u8> {
    seq![0x2eu8, 0x5c, 0x4c, 0x6f, 0x63, 0x61, 0x6c, 0x53, 0x79, 0x73, 0x74, 0x65, 0x6d]
}

/// `NT AUTHORITY\SYSTEM`
spec fn nt_system() -> Seq<u8> {
    seq![0x4eu8, 0x54, 0x20, 0x41, 0x55, 0x54, 0x48, 0x4f, 0x52, 0x49, 0x54, 0x59, 0x5c, 0x53, 0x59, 0x53, 0x54, 0x45, 0x4d]
}

/// `NT AUTHORITY\LocalSystem`
spec fn nt_local_system() -> Seq<u8> {
    seq![0x4eu8, 0x54, 0x20, 0x41, 0x55, 0x54, 0x48, 0x4f, 0x52, 0x49, 0x54, 0x59, 0x5c, 0x4c, 0x6f, 0x63, 0x61, 0x6c, 0x53, 0x79, 0x73, 0x74, 0x65, 0x6d]
}

/// One of the four spellings that name LocalSystem.
spec fn system_account(a: Seq<u8>) -> bool {
    ascii_eq(a, local_system()) || ascii_eq(a, dot_local_system()) || ascii_eq(a, nt_system())
        || ascii_eq(a, nt_local_system())
}

/* EXECUTABLE_ITEMS */

/// The lowercase tables are the four spellings, lowered.
proof fn lemma_tables()
    ensures
        LOCAL_SYSTEM@.len() == local_system().len(),
        forall|i: int| #![auto] 0 <= i < local_system().len() ==> LOCAL_SYSTEM@[i] == lower(local_system()[i]),
        DOT_LOCAL_SYSTEM@.len() == dot_local_system().len(),
        forall|i: int| #![auto] 0 <= i < dot_local_system().len() ==> DOT_LOCAL_SYSTEM@[i] == lower(dot_local_system()[i]),
        NT_SYSTEM@.len() == nt_system().len(),
        forall|i: int| #![auto] 0 <= i < nt_system().len() ==> NT_SYSTEM@[i] == lower(nt_system()[i]),
        NT_LOCAL_SYSTEM@.len() == nt_local_system().len(),
        forall|i: int| #![auto] 0 <= i < nt_local_system().len() ==> NT_LOCAL_SYSTEM@[i] == lower(nt_local_system()[i]),
{
    assert(LOCAL_SYSTEM@ =~= seq![0x6cu8, 0x6f, 0x63, 0x61, 0x6c, 0x73, 0x79, 0x73, 0x74, 0x65, 0x6d]);
    assert(DOT_LOCAL_SYSTEM@ =~= seq![0x2eu8, 0x5c, 0x6c, 0x6f, 0x63, 0x61, 0x6c, 0x73, 0x79, 0x73, 0x74, 0x65, 0x6d]);
    assert(NT_SYSTEM@ =~= seq![0x6eu8, 0x74, 0x20, 0x61, 0x75, 0x74, 0x68, 0x6f, 0x72, 0x69, 0x74, 0x79, 0x5c, 0x73, 0x79, 0x73, 0x74, 0x65, 0x6d]);
    assert(NT_LOCAL_SYSTEM@ =~= seq![0x6eu8, 0x74, 0x20, 0x61, 0x75, 0x74, 0x68, 0x6f, 0x72, 0x69, 0x74, 0x79, 0x5c, 0x6c, 0x6f, 0x63, 0x61, 0x6c, 0x73, 0x79, 0x73, 0x74, 0x65, 0x6d]);
}

fn is_system_account_name(account: &[u8]) -> (result: bool)
    ensures
        result <==> system_account(account@),
        result ==> account@.len() == 11 || account@.len() == 13 || account@.len() == 19 || account@.len() == 24,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let plain = [0x4cu8, 0x6f, 0x63, 0x61, 0x6c, 0x53, 0x79, 0x73, 0x74, 0x65, 0x6d];
    let r = is_system_account_name(&plain);
    assert(r) by { assert(plain@ =~= local_system()); }
    // NT AUTHORITY\system
    let nt = [0x4eu8, 0x54, 0x20, 0x41, 0x55, 0x54, 0x48, 0x4f, 0x52, 0x49, 0x54, 0x59, 0x5c, 0x73, 0x79, 0x73, 0x74, 0x65, 0x6d];
    let r = is_system_account_name(&nt);
    assert(r) by { assert(ascii_eq(nt@, nt_system())); }
    // .\otheruser
    let other = [0x2eu8, 0x5c, 0x6f, 0x74, 0x68, 0x65, 0x72, 0x75, 0x73, 0x65, 0x72];
    let r = is_system_account_name(&other);
    assert(!r) by { assert(lower(other@[0]) != lower(local_system()[0])); }
    // LocalSystemX: one byte too many
    let longer = [0x4cu8, 0x6f, 0x63, 0x61, 0x6c, 0x53, 0x79, 0x73, 0x74, 0x65, 0x6d, 0x58];
    let r = is_system_account_name(&longer);
    assert(!r);
    let empty: [u8; 0] = [];
    let r = is_system_account_name(&empty);
    assert(!r);
}

}
