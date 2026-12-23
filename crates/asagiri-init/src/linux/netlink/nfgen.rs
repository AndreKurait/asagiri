//! `struct nfgenmsg`: the address family, version 0 (`NFNETLINK_V0`), and
//! `res_id` in network byte order, ahead of every nfnetlink message's
//! attributes.

pub(super) fn nfgen(family: u8, res_id: u16) -> [u8; 4] {
    [family, 0, (res_id >> 8) as u8, res_id as u8]
}
