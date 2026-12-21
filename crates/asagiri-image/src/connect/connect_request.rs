//! The RFC 1928 SOCKS5 `CONNECT` request: version 5, command 1, a reserved
//! zero, then the address type and address (`0x01` and 4 octets, `0x04` and
//! 16 octets, or `0x03`, a length byte and a host name the proxy resolves),
//! then the port in network byte order. `socks_target` refuses a host name
//! longer than 255 bytes before it gets here. Proved for every address and
//! port by proofs/image-connect-connect-request.rs.

/// The address a `CONNECT` request names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ConnectAddress<'a> {
    V4([u8; 4]),
    V6([u8; 16]),
    Domain(&'a [u8]),
}

pub(super) fn connect_request(address: ConnectAddress<'_>, port: u16) -> Vec<u8> {
    let mut req = Vec::with_capacity(64);
    req.extend_from_slice(&[0x05, 0x01, 0x00]);
    match address {
        ConnectAddress::V4(octets) => {
            req.push(0x01);
            req.extend_from_slice(&octets);
        }
        ConnectAddress::Domain(host) => {
            req.push(0x03);
            req.push(host.len() as u8);
            req.extend_from_slice(host);
        }
        ConnectAddress::V6(octets) => {
            req.push(0x04);
            req.extend_from_slice(&octets);
        }
    }
    req.push((port >> 8) as u8);
    req.push(port as u8);
    req
}
