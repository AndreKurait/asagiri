//! Which process a `.tmp-` entry of the layer store belongs to, so `retain`
//! keeps an unpack another live process is still writing. The byte
//! loops are `strip_prefix`, `rsplit_once('-')`, `split('-')` and
//! `str::parse::<i32>` written out, so the proof sees them.

/// The pid in `.tmp-mark-<hex>-<pid>` (the text after the last `-`) or in
/// `.tmp-<hex>-<pid>-<nonce>` (the second `-`-separated field after `.tmp-`),
/// when it is a whole decimal `i32` above 1 that is not `my_pid`; `None` for
/// any other name, pid 0 or 1 (always swept), our own pid or a pid that
/// does not parse.
#[allow(clippy::manual_is_ascii_check)]
pub(super) fn tmp_name_pid(name: &str, my_pid: i32) -> Option<i32> {
    let bytes = name.as_bytes();
    let len = bytes.len();
    if len < 5 || bytes[0] != b'.' || bytes[1] != b't' || bytes[2] != b'm' || bytes[3] != b'p' || bytes[4] != b'-' {
        return None;
    }
    let mut start;
    let mut end = len;
    if len >= 10 && bytes[5] == b'm' && bytes[6] == b'a' && bytes[7] == b'r' && bytes[8] == b'k' && bytes[9] == b'-' {
        // `rsplit_once('-')` of the rest: the text after its last '-'.
        start = len;
        while start > 10 && bytes[start - 1] != b'-' {
            start -= 1;
        }
        if start == 10 {
            return None;
        }
    } else {
        // `split('-')` of the rest: its second field, so the rest needs a '-'.
        start = 5;
        while start < len && bytes[start] != b'-' {
            start += 1;
        }
        if start == len {
            return None;
        }
        start += 1;
        end = start;
        while end < len && bytes[end] != b'-' {
            end += 1;
        }
    }
    // `str::parse::<i32>` of the field, which holds no '-': an optional '+',
    // then at least one digit and nothing else, at most i32::MAX.
    if start < end && bytes[start] == b'+' {
        start += 1;
    }
    if start == end {
        return None;
    }
    let mut pid: i32 = 0;
    while start < end {
        let digit = bytes[start];
        if !matches!(digit, b'0'..=b'9') {
            return None;
        }
        let value = (digit - b'0') as i32;
        if pid > 214_748_364 || (pid == 214_748_364 && value > 7) {
            return None;
        }
        pid = pid * 10 + value;
        start += 1;
    }
    // PID 1 is always alive and our own entries are leftovers: both are swept.
    if pid > 1 && pid != my_pid { Some(pid) } else { None }
}
