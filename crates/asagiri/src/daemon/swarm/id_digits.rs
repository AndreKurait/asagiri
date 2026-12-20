//! The 25 lowercase base-36 digits of a swarmkit-style object ID, least
//! significant first. 36^25 > 2^128, so every `u128` keeps all its digits.

pub(super) fn id_digits(n: u128) -> [u8; 25] {
    let mut out = [0u8; 25];
    let mut rest = n;
    let mut i = 0;
    while i < 25 {
        let d = (rest % 36) as u8;
        out[i] = if d < 10 { b'0' + d } else { b'a' + d - 10 };
        rest /= 36;
        i += 1;
    }
    out
}
