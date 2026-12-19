//! Whether a client's cgroup is its container init's cgroup or below it:
//! equal, or `init` followed by `/` and anything. `/a/bc` is not below `/a/b`.

pub(super) fn same_or_below(client: &[u8], init: &[u8]) -> bool {
    if client.len() < init.len() {
        return false;
    }
    let mut index = 0;
    while index < init.len() {
        if client[index] != init[index] {
            return false;
        }
        index += 1;
    }
    client.len() == init.len() || client[init.len()] == b'/'
}
