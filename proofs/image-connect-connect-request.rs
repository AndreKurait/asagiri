use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

/// The address type and address of a request.
spec fn address_part(address: ConnectAddress) -> Seq<u8> {
    match address {
        ConnectAddress::V4(octets) => seq![1u8] + octets@,
        ConnectAddress::V6(octets) => seq![4u8] + octets@,
        ConnectAddress::Domain(host) => seq![3u8, (host@.len() % 256) as u8] + host@,
    }
}

/// The whole request RFC 1928 section 4 defines.
spec fn request(address: ConnectAddress, port: u16) -> Seq<u8> {
    seq![5u8, 1u8, 0u8] + address_part(address) + seq![(port / 256) as u8, (port % 256) as u8]
}

fn connect_request(address: ConnectAddress<'_>, port: u16) -> (result: Vec<u8>)
    ensures
        result@ == request(address, port),
        result@.len() == match address {
            ConnectAddress::V4(_) => 10,
            ConnectAddress::V6(_) => 22,
            ConnectAddress::Domain(host) => 7 + host@.len(),
        },
        result@[0] == 5u8 && result@[1] == 1u8 && result@[2] == 0u8,
        match address {
            ConnectAddress::Domain(host) => host@.len() <= 255 ==> result@[4] as int == host@.len()
                && result@.subrange(5, 5 + host@.len() as int) == host@,
            _ => true,
        },
        result@[result@.len() - 2] as int * 256 + result@[result@.len() - 1] as int == port as int,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let r = connect_request(ConnectAddress::V4([127, 0, 0, 1]), 1080);
    assert(r@.len() == 10);
    assert(r@[3] == 1u8 && r@[4] == 127u8 && r@[7] == 1u8);
    assert(r@[8] == 4u8 && r@[9] == 56u8);
    let r = connect_request(ConnectAddress::V6([0; 16]), 443);
    assert(r@.len() == 22);
    assert(r@[3] == 4u8 && r@[20] == 1u8 && r@[21] == 187u8);
    // "ab"
    let host: [u8; 2] = [97, 98];
    let r = connect_request(ConnectAddress::Domain(&host), 65535);
    assert(r@.len() == 9);
    assert(r@[3] == 3u8 && r@[4] == 2u8 && r@[5] == 97u8 && r@[6] == 98u8);
    assert(r@[7] == 255u8 && r@[8] == 255u8);
    let empty: [u8; 0] = [];
    let r = connect_request(ConnectAddress::Domain(&empty), 0);
    assert(r@.len() == 7);
    assert(r@[4] == 0u8 && r@[5] == 0u8 && r@[6] == 0u8);
}

}
