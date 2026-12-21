//! The fixed header of an ONC RPC call record (RFC 5531 section 9) that
//! `Server::call` answers: the `Args` reads of the old code written out as
//! byte tests, so the proof sees them. `read_opaque` is the parent's, passed
//! in because a proved file holds one function. Proved for every record by
//! proofs/asagiri-nfs-read-opaque.rs.

/// What a call record's header asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Header {
    /// Too short, or not a CALL: no reply at all.
    Drop,
    /// Not RPC version 2: an RPC_MISMATCH reply for this xid.
    Mismatch(u32),
    /// A call: xid, program, version, procedure, and where its arguments
    /// start (after the credential and the verifier).
    Call(u32, u32, u32, u32, usize),
}

pub(super) fn rpc_header(record: &[u8], read_opaque: impl Fn(&[u8], usize) -> (usize, Option<&[u8]>)) -> Header {
    // The xid, then the message type: 0 is a CALL.
    if record.len() < 8 || record[4] != 0 || record[5] != 0 || record[6] != 0 || record[7] != 0 {
        return Header::Drop;
    }
    let xid = ((record[0] as u32) << 24) | ((record[1] as u32) << 16) | ((record[2] as u32) << 8) | (record[3] as u32);
    if record.len() < 12 {
        return Header::Drop;
    }
    if record[8] != 0 || record[9] != 0 || record[10] != 0 || record[11] != 2 {
        return Header::Mismatch(xid);
    }
    // Program, version, procedure and the credential's flavor.
    if record.len() < 28 {
        return Header::Drop;
    }
    let prog = ((record[12] as u32) << 24) | ((record[13] as u32) << 16) | ((record[14] as u32) << 8) | (record[15] as u32);
    let vers = ((record[16] as u32) << 24) | ((record[17] as u32) << 16) | ((record[18] as u32) << 8) | (record[19] as u32);
    let proc_ = ((record[20] as u32) << 24) | ((record[21] as u32) << 16) | ((record[22] as u32) << 8) | (record[23] as u32);
    let (credential_end, credential) = read_opaque(record, 28);
    // The verifier's flavor, then its body.
    if credential.is_none() || credential_end > record.len() || record.len() - credential_end < 4 {
        return Header::Drop;
    }
    let (verifier_end, verifier) = read_opaque(record, credential_end + 4);
    if verifier.is_none() {
        return Header::Drop;
    }
    Header::Call(xid, prog, vers, proc_, verifier_end)
}
