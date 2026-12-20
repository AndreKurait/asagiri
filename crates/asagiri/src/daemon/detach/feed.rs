//! One chunk of attached input through the detach-key scan: bytes pass on
//! until the whole detach sequence has been typed, even when it arrives split
//! between transport frames. `pending` holds the start of the sequence seen
//! so far and is kept between calls.

pub(super) fn feed(sequence: &[u8], pending: &mut Vec<u8>, input: &[u8]) -> (Vec<u8>, bool) {
    if sequence.is_empty() {
        let mut all = Vec::new();
        all.extend_from_slice(input);
        return (all, false);
    }
    let mut output = Vec::with_capacity(input.len());
    let mut index = 0;
    while index < input.len() {
        let byte = input[index];
        index += 1;
        if pending.is_empty() && byte != sequence[0] {
            output.push(byte);
        } else {
            pending.push(byte);
            while !sequence.starts_with(pending) {
                output.push(pending.remove(0));
            }
            if pending.as_slice() == sequence {
                pending.clear();
                return (output, true);
            }
        }
    }
    (output, false)
}
