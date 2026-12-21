//! The 32-bit words of a Linux `rps_cpus` bitmask for the online CPU ids,
//! least significant word first: None with fewer than two CPUs; with four or
//! more the first online CPU is left out (it polls `virtio-net`), with two or
//! three every one is in. Bit `id % 32` of word `id / 32` is set exactly for
//! the selected ids, and there are as many words as the highest one needs.

pub(super) fn rps_mask_words(online_cpus: &[usize]) -> Option<Vec<u32>> {
    if online_cpus.len() <= 1 {
        return None;
    }
    let start = if online_cpus.len() >= 4 { 1 } else { 0 };
    let mut max_cpu = online_cpus[start];
    let mut index = start + 1;
    while index < online_cpus.len() {
        if online_cpus[index] > max_cpu {
            max_cpu = online_cpus[index];
        }
        index += 1;
    }
    let words = max_cpu / 32 + 1;
    let mut chunks: Vec<u32> = Vec::new();
    while chunks.len() < words {
        chunks.push(0);
    }
    index = start;
    while index < online_cpus.len() {
        let cpu = online_cpus[index];
        let word = cpu / 32;
        let bit = 1u32 << (cpu % 32);
        chunks[word] |= bit;
        index += 1;
    }
    Some(chunks)
}
