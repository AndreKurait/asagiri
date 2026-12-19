//! Whether `msg` is a response (QR, the top bit of byte 2, set) whose
//! question section, from byte 12, is `question` byte for byte, so that a
//! forwarded query is only answered by a reply to the very same question.

pub(super) fn response_matches_question(msg: &[u8], question: &[u8]) -> bool {
    if msg.len() < 12 || msg.len() - 12 < question.len() {
        return false;
    }
    msg[2] & 0x80 != 0 && msg[12..12 + question.len()] == *question
}
