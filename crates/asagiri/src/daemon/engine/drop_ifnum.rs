//! Gives back the number `network` took. By number as well as by name: the
//! network may have joined again, under another number, since. Proved for
//! every list by proofs/asagiri-engine-drop-ifnum.rs.

pub(super) fn drop_ifnum(taken: &mut Vec<(String, u32)>, network: &str, n: u32) {
    let mut index = 0usize;
    while index < taken.len() {
        if taken[index].0.as_str() == network && taken[index].1 == n {
            taken.remove(index);
        } else {
            index += 1;
        }
    }
}
