//! Whether a DNS reply's answers, read from `question_end` (just past its
//! question), carry an A record in `198.18.0.0/15` other than `host`: the
//! answer count is the header's ANCOUNT; each record's name is labels up to
//! a root label or a 2-byte compression pointer; a record cut short before
//! its 10 fixed bytes or inside its data ends the walk with no. Proved for
//! every message by proofs/init-dns-fake-ip-answer.rs.

pub(super) fn fake_ip_answer(msg: &[u8], question_end: usize, host: [u8; 4]) -> bool {
    let mut pos = question_end;
    let ancount = msg[6] as usize * 256 + msg[7] as usize;
    let mut left = ancount;
    while left > 0 {
        left -= 1;
        loop {
            if pos >= msg.len() {
                return false;
            }
            let b = msg[pos];
            if b == 0 {
                pos += 1;
                break;
            }
            if b & 0xc0 == 0xc0 {
                pos += 2;
                break;
            }
            pos += 1 + (b as usize);
        }
        if pos + 10 > msg.len() {
            return false;
        }
        let rtype = msg[pos] as u16 * 256 + msg[pos + 1] as u16;
        let rdlen = msg[pos + 8] as usize * 256 + msg[pos + 9] as usize;
        pos += 10;
        if pos + rdlen > msg.len() {
            return false;
        }
        if rtype == 1
            && rdlen == 4
            && msg[pos] == 198
            && (msg[pos + 1] & 0xfe) == 18
            && !(msg[pos] == host[0] && msg[pos + 1] == host[1] && msg[pos + 2] == host[2] && msg[pos + 3] == host[3])
        {
            return true;
        }
        pos += rdlen;
    }
    false
}
