use vstd::prelude::*;

verus! {

/// The length the sockaddr claims (`sa_len`, its first byte), cut to the bytes there are.
pub open spec fn sa_len(raw: Seq<u8>) -> int {
    if (raw[0] as int) < raw.len() { raw[0] as int } else { raw.len() as int }
}

/// Octet `i` of the address: byte `4 + i` when it lies inside `sa_len`, else zero.
pub open spec fn octet(raw: Seq<u8>, i: int) -> u8 {
    if 4 + i < sa_len(raw) { raw[4 + i] } else { 0 }
}

fn parse_bsd_sockaddr_ipv4(raw: &[u8], min_len: usize) -> (result: Option<[u8; 4]>)
    ensures
        raw@.len() == 0 ==> result is None,
        raw@.len() > 0 && (sa_len(raw@) < min_len || sa_len(raw@) <= 4) ==> result is None,
        raw@.len() > 0 && sa_len(raw@) >= min_len && sa_len(raw@) > 4 ==> result is Some,
        match result {
            Some(out) => forall|i: int| 0 <= i < 4 ==> out@[i] == octet(raw@, i),
            None => true,
        },
{
/* EXECUTABLE_BODY */
}

fn main() {
    let empty: &[u8] = &[];
    let none = parse_bsd_sockaddr_ipv4(empty, 0);
    assert(none is None);
    let header_only: &[u8] = &[4, 2, 0, 0];
    let short = parse_bsd_sockaddr_ipv4(header_only, 0);
    assert(short is None);
    let mask24: &[u8] = &[7, 2, 0, 0, 255, 255, 255];
    let under_min = parse_bsd_sockaddr_ipv4(mask24, 8);
    assert(under_min is None);
    let at_min = parse_bsd_sockaddr_ipv4(mask24, 7);
    assert(at_min == Some([255u8, 255u8, 255u8, 0u8]));
    let mask8: &[u8] = &[5, 2, 0, 0, 255];
    let one = parse_bsd_sockaddr_ipv4(mask8, 5);
    assert(one == Some([255u8, 0u8, 0u8, 0u8]));
    let full: &[u8] = &[16, 2, 0, 0, 192, 168, 64, 1, 0, 0, 0, 0, 0, 0, 0, 0];
    let address = parse_bsd_sockaddr_ipv4(full, 8);
    assert(address == Some([192u8, 168u8, 64u8, 1u8]));
    let claims_more: &[u8] = &[255, 2, 0, 0, 10, 1];
    let cut = parse_bsd_sockaddr_ipv4(claims_more, 5);
    assert(cut == Some([10u8, 1u8, 0u8, 0u8]));
    let claims_less: &[u8] = &[6, 2, 0, 0, 10, 1, 2, 3];
    let within = parse_bsd_sockaddr_ipv4(claims_less, 5);
    assert(within == Some([10u8, 1u8, 0u8, 0u8]));
}

}
