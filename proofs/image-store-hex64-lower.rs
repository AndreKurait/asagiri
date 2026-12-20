use vstd::prelude::*;

verus! {

/// 0-9, a-f or A-F.
spec fn is_hex(c: u8) -> bool {
    (48 <= c <= 57) || (97 <= c <= 102) || (65 <= c <= 70)
}

/// 0-9 or a-f.
spec fn is_lower_hex(c: u8) -> bool {
    (48 <= c <= 57) || (97 <= c <= 102)
}

/// ASCII lowercase: A-Z become a-z, every other byte stays.
spec fn lower(c: u8) -> u8 {
    if 65 <= c <= 90 { (c + 32) as u8 } else { c }
}

/// Exactly 64 hex digits of either case.
spec fn hex64(name: Seq<u8>) -> bool {
    name.len() == 64 && forall|i: int| 0 <= i < 64 ==> is_hex(#[trigger] name[i])
}

fn hex64_lower_bytes(name: &[u8]) -> (result: Option<Vec<u8>>)
    ensures
        result.is_some() == hex64(name@),
        result.is_some() ==> result.unwrap()@.len() == name@.len(),
        result.is_some() ==> forall|i: int| 0 <= i < name@.len() ==> #[trigger] result.unwrap()@[i] == lower(name@[i]),
        result.is_some() ==> forall|i: int| 0 <= i < name@.len() ==> is_lower_hex(#[trigger] result.unwrap()@[i]),
{
/* EXECUTABLE_BODY */
}

fn main() {
    // 0-9a-f four times
    let lowered: [u8; 64] = [48, 49, 50, 51, 52, 53, 54, 55, 56, 57, 97, 98, 99, 100, 101, 102, 48, 49, 50, 51, 52, 53, 54, 55, 56, 57, 97, 98, 99, 100, 101, 102, 48, 49, 50, 51, 52, 53, 54, 55, 56, 57, 97, 98, 99, 100, 101, 102, 48, 49, 50, 51, 52, 53, 54, 55, 56, 57, 97, 98, 99, 100, 101, 102];
    let r = hex64_lower_bytes(&lowered);
    assert(r.is_some());
    assert(r.unwrap()@ =~= lowered@);
    // 0-9A-F four times gives the lowercase text
    let upper: [u8; 64] = [48, 49, 50, 51, 52, 53, 54, 55, 56, 57, 65, 66, 67, 68, 69, 70, 48, 49, 50, 51, 52, 53, 54, 55, 56, 57, 65, 66, 67, 68, 69, 70, 48, 49, 50, 51, 52, 53, 54, 55, 56, 57, 65, 66, 67, 68, 69, 70, 48, 49, 50, 51, 52, 53, 54, 55, 56, 57, 65, 66, 67, 68, 69, 70];
    let r = hex64_lower_bytes(&upper);
    assert(r.is_some());
    assert(r.unwrap()@ =~= lowered@);
    // 63 digits
    let short: [u8; 63] = [48; 63];
    let r = hex64_lower_bytes(&short);
    assert(r.is_none());
    // 65 digits
    let long: [u8; 65] = [48; 65];
    let r = hex64_lower_bytes(&long);
    assert(r.is_none());
    // a G as the last of 64
    let g: [u8; 64] = [48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 71];
    let r = hex64_lower_bytes(&g);
    assert(!is_hex(g@[63]));
    assert(r.is_none());
    // a dot as the first of 64
    let dot: [u8; 64] = [46, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48];
    let r = hex64_lower_bytes(&dot);
    assert(!is_hex(dot@[0]));
    assert(r.is_none());
    let empty: [u8; 0] = [];
    let r = hex64_lower_bytes(&empty);
    assert(r.is_none());
}

}
