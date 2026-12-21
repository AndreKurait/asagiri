//! What the known Windows host addresses answer for one address without a
//! new `ipconfig.exe` probe: `Some(answer)`, or `None` when a probe must
//! decide. `listed` says the address is in the list, `from_windows` that
//! `asagiri-win` pushed the list live, and `fresh` that it was refreshed
//! within the TTL the caller chose for `explicit_bind`.
//!
//! An explicit `-p <IP>:port:cport` after Linux `bind()` returned
//! EADDRNOTAVAIL trusts a hit without probing only when refreshed moments
//! ago (pushed by `asagiri-win`'s `before_container_op` or probed earlier in
//! the same `ports::start`). On a miss it always runs one fresh probe unless
//! `ipconfig.exe` itself just ran moments ago (`!from_windows && fresh`), so
//! a DHCP or Wi-Fi change within `asagiri-win`'s background sync window
//! never fails `-p <new_ip>:port:cport` with EADDRNOTAVAIL.
//!
//! The internal `wsl_ipv4` mirrored-mode check (on `-p 8080:80` / `0.0.0.0`)
//! answers both hits and NAT-mode misses at once, with no spawn, while
//! `asagiri-win` or a recent probe is fresh.

pub(super) fn cached_host_ip_answer(loopback: bool, listed: bool, from_windows: bool, fresh: bool, explicit_bind: bool) -> Option<bool> {
    if loopback {
        return Some(true);
    }
    if explicit_bind {
        if listed && fresh {
            return Some(true);
        }
        if !listed && !from_windows && fresh {
            return Some(false);
        }
        None
    } else if fresh {
        Some(listed)
    } else {
        None
    }
}
