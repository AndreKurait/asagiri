//! A device code such as WDJB-MJHT in one whitespace-separated word: the
//! word without the bytes at either end that are neither an ASCII letter,
//! digit nor `-`, when that is four uppercase letters or digits, `-`, and
//! four more. The answer is where it sits in the word.

pub(super) fn device_code_range(word: &[u8]) -> Option<(usize, usize)> {
    let mut start = 0usize;
    while start < word.len() && !matches!(word[start], b'0'..=b'9' | b'A'..=b'Z' | b'a'..=b'z' | b'-') {
        start += 1;
    }
    let mut end = word.len();
    while end > start && !matches!(word[end - 1], b'0'..=b'9' | b'A'..=b'Z' | b'a'..=b'z' | b'-') {
        end -= 1;
    }
    if end - start != 9 {
        return None;
    }
    let mut index = 0usize;
    while index < 9 {
        let byte = word[start + index];
        let fits = if index == 4 { byte == b'-' } else { matches!(byte, b'A'..=b'Z' | b'0'..=b'9') };
        if !fits {
            return None;
        }
        index += 1;
    }
    Some((start, end))
}
