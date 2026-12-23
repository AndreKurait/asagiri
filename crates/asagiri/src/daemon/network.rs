//! Docker networks and address assignment (IPAM).
//!
//! `bridge` (the default, `asagiri0`, 172.17.0.0/16), `host` and `none` always
//! exist. User-defined bridge networks get their own bridge and a /16 from
//! 172.18.0.0 up, as Docker picks them, and are saved to `networks.json`.
//! `IPAM.Config` (`--subnet`, `--gateway`, `--ip-range`, `--aux-address`)
//! picks them instead, and containers may then ask for fixed addresses.
//! Settings → Network → Container addresses may give them a pool of their
//! own instead of Docker's (pool.rs).
//!
//! On a Linux host the pool keeps clear of the host's own networks, and of
//! the ones Docker Engine there brings back when it starts; a network whose
//! subnet one of them takes later moves, or is refused (`Network::settle`).
//!
//! `--ipv6` (Compose `enable_ipv6`) adds an IPv6 subnet beside the IPv4 one:
//! an IPv6 `IPAM.Config` entry, or a /64 from Asagiri's own ULA pool (a /48
//! under fd00::/8 per engine), as Docker's default address pools hand out.
//! The default `bridge` stays IPv4-only, as Docker's does.

mod checkpoint;

use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::PathBuf;
use std::time::SystemTime;

use serde::{Deserialize, Serialize};

mod host_bounds;
mod in_subnet;
mod in_subnet6_with;
mod mask6;
mod network_or_broadcast;
use host_bounds::host_bounds;
pub use in_subnet::in_subnet;
use in_subnet6_with::in_subnet6_with;
use mask6::mask6;
use network_or_broadcast::network_or_broadcast;

/// Merge ordered host parts without copying the occupied tree or scanning
/// entries before an IP range. Duplicates are fine for `first_gap`.
fn merged_hosts<T: Copy + Ord>(a: impl Iterator<Item = T>, b: impl Iterator<Item = T>) -> impl Iterator<Item = T> {
    let mut a = a.peekable();
    let mut b = b.peekable();
    std::iter::from_fn(move || match (a.peek(), b.peek()) {
        (Some(x), Some(y)) if x <= y => a.next(),
        (Some(_), Some(_)) => b.next(),
        (Some(_), None) => a.next(),
        (None, _) => b.next(),
    })
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Network {
    pub id: String,
    pub name: String,
    /// `bridge`, `macvlan`, `ipvlan`, `host` or `null`.
    pub driver: String,
    /// The device in the guest its containers are plugged into: a bridge,
    /// or the link a macvlan or ipvlan network's interfaces are made on
    /// (empty for host and none).
    pub bridge: String,
    pub subnet: [u8; 4],
    pub prefix: u8,
    /// All zeros on a macvlan or ipvlan network that was given none: it has
    /// no gateway of its own, and its first address goes to a container.
    pub gateway: [u8; 4],
    pub created_ns: u64,
    #[serde(default)]
    pub labels: serde_json::Value,
    #[serde(default)]
    pub internal: bool,
    /// The subnet came from `IPAM.Config`: only then may a container ask
    /// for an address of its own, as with Docker.
    #[serde(default)]
    pub user_subnet: bool,
    /// `--ip-range`: automatic addresses come from here only.
    #[serde(default)]
    pub ip_range: Option<([u8; 4], u8)>,
    /// `--aux-address name=ip`: never handed out.
    #[serde(default)]
    pub aux: BTreeMap<String, [u8; 4]>,
    /// `--opt` and `--ipam-opt`, kept for inspect.
    #[serde(default)]
    pub options: serde_json::Value,
    #[serde(default)]
    pub ipam_options: serde_json::Value,
    #[serde(default)]
    pub attachable: bool,
    /// An IPv6-only network (`--ipv4=false --ipv6`). It still has an IPv4
    /// subnet, inside Asagiri only: each container's address there is the
    /// name the guest keeps it by (DNS, MAC), but nothing is given it, the
    /// bridge or the container, and inspect shows none, as with Docker.
    #[serde(default)]
    pub no_ipv4: bool,
    /// The IPv6 side of an `--ipv6` network.
    #[serde(default)]
    pub v6: Option<V6>,
    /// Host parts handed out (runtime only).
    #[serde(skip)]
    used: BTreeSet<u32>,
}

/// An IPv6 network's subnet and addresses, the IPv4 fields' counterparts.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct V6 {
    pub subnet: [u8; 16],
    pub prefix: u8,
    pub gateway: [u8; 16],
    /// From `IPAM.Config`, not the pool. (A container may ask for an IPv6
    /// address of its own, `--ip6`, either way, as with Docker 29.)
    #[serde(default)]
    pub user_subnet: bool,
    #[serde(default)]
    pub ip_range: Option<([u8; 16], u8)>,
    #[serde(default)]
    pub aux: BTreeMap<String, [u8; 16]>,
    /// Host parts handed out (runtime only).
    #[serde(skip)]
    used: BTreeSet<u128>,
}

pub fn ip6_str(a: [u8; 16]) -> String {
    std::net::Ipv6Addr::from(a).to_string()
}

pub fn parse_ip6(s: &str) -> Option<[u8; 16]> {
    s.parse::<std::net::Ipv6Addr>().ok().map(|a| a.octets())
}

/// Whether `ip` lies in `subnet`/`prefix` (in_subnet6_with.rs, with this
/// file's `mask6`).
pub fn in_subnet6(ip: [u8; 16], subnet: [u8; 16], prefix: u8) -> bool {
    in_subnet6_with(ip, subnet, prefix, mask6)
}

pub fn overlaps6(a: ([u8; 16], u8), b: ([u8; 16], u8)) -> bool {
    in_subnet6(a.0, b.0, b.1) || in_subnet6(b.0, a.0, a.1)
}

impl V6 {
    /// Docker's `"fd00:1::/64"`.
    pub fn subnet_str(&self) -> String {
        format!("{}/{}", ip6_str(self.subnet), self.prefix)
    }

    pub fn ip_range_str(&self) -> Option<String> {
        self.ip_range.map(|(a, p)| format!("{}/{p}", ip6_str(a)))
    }

    fn reserved(&self, ip: [u8; 16]) -> bool {
        ip == self.gateway || self.aux.values().any(|a| *a == ip)
    }

    /// Host part of `ip` in the subnet.
    fn host(&self, ip: [u8; 16]) -> u128 {
        u128::from_be_bytes(ip).wrapping_sub(u128::from_be_bytes(self.subnet))
    }

    /// The highest host part: IPv6 has no broadcast address, so the last one
    /// is a host too, as Docker hands it out.
    fn last(&self) -> u128 {
        !mask6(self.prefix)
    }

    /// The next free address from ::1 up (or the range), past the gateway,
    /// the auxiliary addresses and `avoid`.
    fn allocate_avoiding(&mut self, avoid: &[[u8; 16]]) -> Option<[u8; 16]> {
        let base = u128::from_be_bytes(self.subnet);
        let (first, last) = match self.ip_range {
            Some((r, p)) => {
                // `wrapping_sub` and `saturating_add` because `networks.json`
                // holds plain bytes: an ip-range outside the subnet, or a span
                // past the top of the address space, must not panic or wrap
                // into a wrong range (the request path checks both; an old or
                // hand-edited file may not).
                let start = u128::from_be_bytes(r).wrapping_sub(base);
                (start.max(1), start.saturating_add(!mask6(p)).min(self.last()))
            }
            None => (1, self.last()),
        };
        // An unaligned subnet near the top of the address space (`networks.json`
        // holds plain bytes) has no host part past `u128::MAX`.
        let last = last.min(u128::MAX - base);
        if first > last {
            return None;
        }
        // Keep small/sparse networks allocation-free. On a dense network,
        // merge ordered entries instead of looking each one up again.
        let fast_last = first.saturating_add(15).min(last);
        let fast = (first..=fast_last).find(|h| !self.used.contains(h) && !self.reserved((base + h).to_be_bytes()) && !avoid.contains(&(base + h).to_be_bytes()));
        let host = match fast {
            Some(h) => h,
            None if fast_last == last => return None,
            None => {
                let first = fast_last + 1;
                let excluded: BTreeSet<u128> = std::iter::once(self.gateway).chain(self.aux.values().copied()).chain(avoid.iter().copied())
                    .map(|ip| u128::from_be_bytes(ip).wrapping_sub(base)).filter(|h| first <= *h && *h <= last).collect();
                super::address_gap::first_gap(merged_hosts(self.used.range(first..=last).copied(), excluded.into_iter()), first, last)?
            }
        };
        self.used.insert(host);
        Some((base + host).to_be_bytes())
    }

    fn release(&mut self, ip: [u8; 16]) {
        let h = self.host(ip);
        self.used.remove(&h);
    }
}

impl Network {
    /// The host address published ports bind when they name none; checked
    /// again on use, so a bad value kept by an older Asagiri fails rather than
    /// binding every address.
    pub fn host_binding_ip(&self) -> Result<Option<std::net::IpAddr>, String> {
        host_binding_in(&self.options)
    }

    /// Whether the bridge has no IPv4 address (`gateway_mode_ipv4=isolated`,
    /// or `inhibit_ipv4` on an internal network): the host is not on the
    /// network, and its containers ask Asagiri's resolver at 127.0.0.11 (#1001).
    pub fn no_gateway4(&self) -> bool {
        self.internal && (opt_str(&self.options, GATEWAY_MODE4_OPT) == Some("isolated") || opt_str(&self.options, INHIBIT_IPV4_OPT).and_then(go_bool) == Some(true))
    }

    pub fn builtin(&self) -> bool {
        matches!(self.name.as_str(), "bridge" | "host" | "none")
    }

    /// The MTU its options ask for, if they do; see [`mtu_option`].
    /// A macvlan or ipvlan network has the MTU of the link it is made on.
    pub fn mtu(&self) -> Option<u32> {
        mtu_option(&self.options, self.v6.is_some()).ok().flatten().filter(|_| !self.own_link())
    }

    /// Whether its containers may reach each other over it; see [`icc_option`].
    /// A stored value that is not a boolean means on (see `Networks::load`).
    pub fn icc(&self) -> bool {
        self.own_link() || icc_option(&self.options).unwrap_or(true)
    }

    /// A macvlan network's `-o macvlan_mode` (`bridge` when not given);
    /// `None` on any other network.
    pub fn macvlan_mode(&self) -> Option<&str> {
        (self.driver == "macvlan").then(|| self.options.get("macvlan_mode").and_then(|m| m.as_str()).unwrap_or("bridge"))
    }

    /// An ipvlan network's `-o ipvlan_mode` and `-o ipvlan_flag` (`l2` and
    /// `bridge` when not given); `None` on any other network.
    pub fn ipvlan(&self) -> Option<(&str, &str)> {
        let option = |k: &str, default: &'static str| self.options.get(k).and_then(|m| m.as_str()).unwrap_or(default);
        (self.driver == "ipvlan").then(|| (option("ipvlan_mode", "l2"), option("ipvlan_flag", "bridge")))
    }

    /// Docker's refusal of a MAC address on an ipvlan network: a link there
    /// has its parent's MAC and takes no other.
    pub fn check_mac(&self, mac: &str) -> Result<(), String> {
        if self.driver == "ipvlan" && !mac.is_empty() {
            return Err("ipvlan interfaces do not support custom mac address assignment".into());
        }
        Ok(())
    }

    /// A macvlan or ipvlan network: its containers have links of their own
    /// on a link of the network's, and reach each other and nothing else.
    /// No gateway, no default route, no published ports.
    pub fn own_link(&self) -> bool {
        matches!(self.driver.as_str(), "macvlan" | "ipvlan")
    }

    /// Docker's `"172.17.0.0/16"`.
    pub fn subnet_str(&self) -> String {
        format!("{}/{}", ip_str(self.subnet), self.prefix)
    }

    /// Docker's `"172.17.0.0/16"`.
    pub fn ip_range_str(&self) -> Option<String> {
        self.ip_range.map(|(a, p)| format!("{}/{p}", ip_str(a)))
    }

    /// Whether `ip` is in the subnet.
    pub fn contains(&self, ip: [u8; 4]) -> bool {
        in_subnet(ip, self.subnet, self.prefix)
    }

    /// Addresses no container may have: the gateway and the auxiliary ones.
    fn reserved(&self, ip: [u8; 4]) -> bool {
        ip == self.gateway || self.aux.values().any(|a| *a == ip)
    }

    /// The next free address, skipping the network, broadcast, gateway and
    /// auxiliary addresses and `avoid`; only from `--ip-range` when one is set.
    fn allocate_avoiding(&mut self, avoid: &[[u8; 4]]) -> Option<[u8; 4]> {
        // Every host part from `first` to `last`, and `base` plus it, fits in
        // u32, for every saved prefix byte and range (host_bounds.rs).
        let (base, first, last) = host_bounds(self.subnet, self.prefix, self.ip_range)?;
        let fast_last = first.saturating_add(15).min(last);
        let fast = (first..=fast_last).find(|h| !self.used.contains(h) && !self.reserved((base + h).to_be_bytes()) && !avoid.contains(&(base + h).to_be_bytes()));
        let host = match fast {
            Some(h) => h,
            None if fast_last == last => return None,
            None => {
                let first = fast_last + 1;
                let excluded: BTreeSet<u32> = std::iter::once(self.gateway).chain(self.aux.values().copied()).chain(avoid.iter().copied())
                    .map(|ip| u32::from_be_bytes(ip).wrapping_sub(base)).filter(|h| first <= *h && *h <= last).collect();
                super::address_gap::first_gap(merged_hosts(self.used.range(first..=last).copied(), excluded.into_iter()).map(u128::from), first as u128, last as u128)? as u32
            }
        };
        self.used.insert(host);
        Some((base + host).to_be_bytes())
    }

    /// Whether a container may ask for `ip` here (`--ip`, Compose
    /// `ipv4_address`), in Docker's words when not. Whether it is free is
    /// only known when the container starts.
    pub fn check_static(&self, ip: [u8; 4]) -> Result<(), String> {
        if self.bridge.is_empty() {
            return Err(format!("user specified IP address is supported only on bridge networks, not {}", self.name));
        }
        if self.builtin() {
            return Err("user specified IP address is supported on user defined networks only".into());
        }
        if !self.user_subnet {
            return Err("user specified IP address is supported only when connecting to networks with user configured subnets".into());
        }
        self.check_endpoint_ip(ip)
    }

    /// Whether `ip` is a usable address of this network's subnet. A checkpoint
    /// receiver may take back an automatically assigned one, which
    /// [`check_static`](Self::check_static) refuses; both use the same pool.
    pub(super) fn check_endpoint_ip(&self, ip: [u8; 4]) -> Result<(), String> {
        if self.bridge.is_empty() {
            return Err(format!("network {} has no address pool", self.name));
        }
        let size = 1u64 << (32 - self.prefix.min(32) as u32);
        let host = u32::from_be_bytes(ip).wrapping_sub(u32::from_be_bytes(self.subnet)) as u64;
        if !self.contains(ip) || host == 0 || host == size - 1 {
            return Err(format!("no configured subnet or ip-range contain the IP address {}", ip_str(ip)));
        }
        Ok(())
    }

    /// Whether a container may ask for `ip` here (`--ip6`, Compose
    /// `ipv6_address`), in Docker's words when not.
    pub fn check_static6(&self, ip: [u8; 16]) -> Result<(), String> {
        if self.bridge.is_empty() {
            return Err(format!("user specified IP address is supported only on bridge networks, not {}", self.name));
        }
        if self.builtin() {
            return Err("user specified IP address is supported on user defined networks only".into());
        }
        self.check_endpoint_ip6(ip)
    }

    /// [`check_endpoint_ip`](Self::check_endpoint_ip) for IPv6.
    pub(super) fn check_endpoint_ip6(&self, ip: [u8; 16]) -> Result<(), String> {
        let Some(v6) = &self.v6 else {
            return Err(format!("invalid endpoint settings: an IPv6 address was given, but network {} does not have IPv6 enabled", self.name));
        };
        // Docker 29 takes one on an automatically allocated IPv6 subnet too
        // (moby#51569), unlike IPv4.
        if !in_subnet6(ip, v6.subnet, v6.prefix) || v6.host(ip) == 0 {
            return Err(format!("no configured subnet or ip-range contain the IP address {}", ip6_str(ip)));
        }
        Ok(())
    }

    fn reserve6(&mut self, ip: [u8; 16]) -> Result<(), String> {
        if super::live_checkpoint_enabled() { self.check_endpoint_ip6(ip) } else { self.check_static6(ip) }?;
        let v6 = self.v6.as_mut().expect("checked");
        let h = v6.host(ip);
        if v6.reserved(ip) || !v6.used.insert(h) {
            return Err(format!("Address already in use: {}", ip6_str(ip)));
        }
        Ok(())
    }

    /// Takes `ip` for a container that asked for it.
    fn reserve(&mut self, ip: [u8; 4]) -> Result<(), String> {
        if super::live_checkpoint_enabled() { self.check_endpoint_ip(ip) } else { self.check_static(ip) }?;
        let host = u32::from_be_bytes(ip).wrapping_sub(u32::from_be_bytes(self.subnet));
        if self.reserved(ip) || !self.used.insert(host) {
            return Err(format!("Address already in use: {}", ip_str(ip)));
        }
        Ok(())
    }

    fn release(&mut self, ip: [u8; 4]) {
        let host = u32::from_be_bytes(ip).wrapping_sub(u32::from_be_bytes(self.subnet));
        self.used.remove(&host);
    }
}

#[derive(Debug)]
pub struct Networks {
    list: Vec<Network>,
    path: PathBuf,
    /// This engine's ULA /48 (fd + 40 bits), where `--ipv6` networks without
    /// a subnet get theirs: made from the engine's directory, so it stays
    /// the same across restarts and differs between engines.
    ula: [u8; 6],
}

/// The /48 for an engine at `root`: RFC 4193's fd00::/8 and a 40-bit global
/// ID, here from a hash of the path in place of a random one.
fn ula_prefix(root: &std::path::Path) -> [u8; 6] {
    use sha2::Digest;
    let h = sha2::Sha256::digest(root.to_string_lossy().as_bytes());
    [0xfd, h[0], h[1], h[2], h[3], h[4]]
}

/// The /64 an `--ipv6` network without a subnet gets: subnet ID from a hash
/// of the name, so a network made again gets the same one, moved on past
/// any taken one (by Asagiri, or routed on a Linux host).
fn free_subnet6(ula: [u8; 6], name: &str, taken: &[([u8; 16], u8)]) -> Option<([u8; 16], u8)> {
    use sha2::Digest;
    let h = sha2::Sha256::digest(name.as_bytes());
    let start = u16::from_be_bytes([h[0], h[1]]);
    let routes = host_routes6();
    (0..=u16::MAX).map(|i| start.wrapping_add(i)).find_map(|id| {
        let mut s = [0u8; 16];
        s[..6].copy_from_slice(&ula);
        s[6..8].copy_from_slice(&id.to_be_bytes());
        let cand = (s, 64u8);
        (!taken.iter().chain(&routes).any(|t| overlaps6(*t, cand))).then_some(cand)
    })
}

pub fn ip_str(a: [u8; 4]) -> String {
    format!("{}.{}.{}.{}", a[0], a[1], a[2], a[3])
}

fn now_ns() -> u64 {
    SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(0)
}

fn builtin(name: &str, driver: &str, bridge: &str, subnet: [u8; 4], gateway: [u8; 4]) -> Network {
    Network {
        // Stable ids, so clients that remember them keep working.
        id: format!("{:0<64}", name.bytes().map(|b| format!("{b:02x}")).collect::<String>()),
        name: name.into(),
        driver: driver.into(),
        bridge: bridge.into(),
        subnet,
        prefix: if bridge.is_empty() { 0 } else { 16 },
        gateway,
        created_ns: 0,
        labels: serde_json::json!({}),
        internal: false,
        user_subnet: false,
        ip_range: None,
        aux: BTreeMap::new(),
        options: serde_json::json!({}),
        ipam_options: serde_json::Value::Null,
        attachable: false,
        no_ipv4: false,
        v6: None,
        used: BTreeSet::new(),
    }
}

/// `--opt com.docker.network.bridge.name=…`. Asagiri names each bridge itself
/// (`asagiri0`, `asagiri1`, …) and the guest's firewall recognises its bridges by
/// that prefix (the forward filter, masquerading, the host.docker.internal
/// and DNS redirects, the loopback guard), so another name is refused rather
/// than reported and not applied.
pub const BRIDGE_NAME_OPT: &str = "com.docker.network.bridge.name";

/// `--opt com.docker.network.bridge.host_binding_ipv4=…`: the host IPv4
/// address a published port of this network binds when it names none itself.
pub const HOST_BINDING_OPT: &str = "com.docker.network.bridge.host_binding_ipv4";

/// `--opt com.docker.network.bridge.gateway_mode_ipv4=isolated` (Docker
/// 28): the bridge gets no IPv4 address, so the host has none on an
/// internal network for its containers to reach (#1001).
pub const GATEWAY_MODE4_OPT: &str = "com.docker.network.bridge.gateway_mode_ipv4";
/// `gateway_mode_ipv4`'s IPv6 counterpart.
pub const GATEWAY_MODE6_OPT: &str = "com.docker.network.bridge.gateway_mode_ipv6";
/// `--opt com.docker.network.bridge.inhibit_ipv4=true`: on an internal
/// network the same as `gateway_mode_ipv4=isolated`, as in Docker.
pub const INHIBIT_IPV4_OPT: &str = "com.docker.network.bridge.inhibit_ipv4";

/// An option's value as Docker reads it: a string (`--opt` gives only those).
fn opt_str<'a>(options: &'a serde_json::Value, key: &str) -> Option<&'a str> {
    options.get(key).map(|v| v.as_str().unwrap_or("?"))
}

/// Go's `strconv.ParseBool`, which Docker reads boolean bridge options with.
fn go_bool(v: &str) -> Option<bool> {
    match v {
        "1" | "t" | "T" | "true" | "TRUE" | "True" => Some(true),
        "0" | "f" | "F" | "false" | "FALSE" | "False" => Some(false),
        _ => None,
    }
}

/// The default host IPv4 address `options` give published ports: `None` when
/// the option is absent or empty (`""`, Docker's unset), or an error when it
/// is not a valid IPv4 address string.
pub fn host_binding_in(options: &serde_json::Value) -> Result<Option<std::net::IpAddr>, String> {
    let Some(v) = options.as_object().and_then(|m| m.get(HOST_BINDING_OPT)) else { return Ok(None) };
    let bad = || format!("invalid value for network option {HOST_BINDING_OPT}: {v} is not an IPv4 address");
    let s = v.as_str().ok_or_else(bad)?;
    if s.is_empty() {
        return Ok(None);
    }
    let ip = s.parse::<std::net::Ipv4Addr>().map_err(|_| bad())?;
    Ok(Some(std::net::IpAddr::V4(ip)))
}

/// The gateway options, checked as Docker's bridge driver checks them:
/// a known mode, a boolean `inhibit_ipv4`, and `isolated` only on an
/// internal network. Asagiri gives every other mode the default (`nat`), as
/// before. An isolated IPv6 gateway isn't done yet, so a network with IPv6
/// is refused it rather than given one anyway.
fn checked_gateway_options(options: &serde_json::Value, internal: bool, ipv6: bool) -> Result<(), String> {
    let mut isolated = [false; 2];
    for (i, key) in [GATEWAY_MODE4_OPT, GATEWAY_MODE6_OPT].into_iter().enumerate() {
        match opt_str(options, key) {
            None | Some("" | "nat" | "nat-unprotected" | "routed") => {}
            Some("isolated") => isolated[i] = true,
            Some(v) => return Err(format!("failed to parse {key} value: {v} (unknown gateway mode {v})")),
        }
    }
    if let Some(v) = opt_str(options, INHIBIT_IPV4_OPT)
        && go_bool(v).is_none()
    {
        return Err(format!("failed to parse {INHIBIT_IPV4_OPT} value: {v} (strconv.ParseBool: parsing {v:?}: invalid syntax)"));
    }
    if isolated.contains(&true) && !internal {
        return Err("gateway mode 'isolated' can only be used for an internal network".into());
    }
    if isolated[1] && ipv6 {
        return Err(format!("Asagiri does not support {GATEWAY_MODE6_OPT}=isolated yet: the bridge would still have its IPv6 address. Leave it out, or use an IPv4-only internal network with {GATEWAY_MODE4_OPT}=isolated"));
    }
    Ok(())
}

/// The options a network keeps, or why one of them cannot be applied. An
/// empty bridge name is Docker's "unset" and is dropped.
fn checked_options(options: serde_json::Value) -> Result<serde_json::Value, String> {
    host_binding_in(&options)?;
    let serde_json::Value::Object(mut map) = options else { return Ok(serde_json::json!({})) };
    match map.get(BRIDGE_NAME_OPT).map(|v| v.as_str().unwrap_or("?")) {
        None => {}
        Some("") => {
            map.remove(BRIDGE_NAME_OPT);
        }
        Some(name) => {
            return Err(format!(
                "Asagiri does not support the network option {BRIDGE_NAME_OPT} ({name}): Asagiri names each network's bridge itself (asagiri1, asagiri2, …), and its firewall rules depend on those names. Create the network without it (Asagiri does not support com.docker.network.bridge.name; bridge interface names are managed by the engine)"
            ));
        }
    }
    Ok(serde_json::Value::Object(map))
}

/// A network's options as inspect shows them: a bridge name that is not the
/// bridge's own (kept by a Asagiri that did not refuse it) is left out.
pub fn shown_options(n: &Network) -> serde_json::Value {
    let mut o = if n.options.is_object() { n.options.clone() } else { serde_json::json!({}) };
    if let Some(map) = o.as_object_mut()
        && map.get(BRIDGE_NAME_OPT).is_some_and(|v| v.as_str() != Some(n.bridge.as_str()))
    {
        map.remove(BRIDGE_NAME_OPT);
    }
    o
}

/// What `POST /networks/create` asks for beyond the name.
#[derive(Debug, Default)]
pub struct Settings {
    pub labels: serde_json::Value,
    /// `Driver: macvlan`: containers share a link of the network's own and
    /// reach each other, and nothing else, over it.
    pub macvlan: bool,
    /// `Driver: ipvlan`: the same, with ipvlan links.
    pub ipvlan: bool,
    pub internal: bool,
    pub attachable: bool,
    pub options: serde_json::Value,
    pub ipam_options: serde_json::Value,
    pub ipam: Option<Ipam>,
    /// `EnableIPv6`.
    pub ipv6: bool,
    /// `EnableIPv4: false`: IPv6 only (with `ipv6`).
    pub no_ipv4: bool,
    /// An IPv6 `IPAM.Config` entry; without one an IPv6 network gets a /64
    /// from the pool.
    pub ipam6: Option<Ipam6>,
}

/// The option Docker's bridge driver reads the MTU from.
pub const MTU_OPTION: &str = "com.docker.network.driver.mtu";

/// `--opt com.docker.network.driver.mtu=1400`, checked as Docker does when
/// it creates the bridge: a number (Go's `Atoi`), 0 for the default, else 68
/// to 65535, the range a bridge takes. IPv6 needs 1280, so Docker fails to
/// set up a smaller IPv6 bridge.
pub fn mtu_option(options: &serde_json::Value, ipv6: bool) -> Result<Option<u32>, String> {
    use std::num::IntErrorKind::{NegOverflow, PosOverflow};
    let Some(raw) = options.get(MTU_OPTION) else { return Ok(None) };
    let raw = raw.as_str().unwrap_or_default();
    let mtu: i64 = raw.parse().map_err(|e: std::num::ParseIntError| {
        // `Atoi`'s two errors: a number too large for an int, or no number.
        let why = if matches!(e.kind(), PosOverflow | NegOverflow) { "value out of range" } else { "invalid syntax" };
        format!("failed to parse {MTU_OPTION} value: {raw} (strconv.Atoi: parsing {raw:?}: {why})")
    })?;
    match mtu {
        0 => Ok(None),
        m if m < 0 => Err(format!("invalid MTU number: {m}")),
        68..=65535 if !ipv6 || mtu >= 1280 => Ok(Some(mtu as u32)),
        68..=65535 => Err(format!("invalid MTU number: {mtu} (an IPv6 network needs at least 1280)")),
        _ => Err(format!("invalid MTU number: {mtu} (a bridge takes 68 to 65535)")),
    }
}

/// The option Docker's bridge driver reads inter-container connectivity from.
pub const ICC_OPTION: &str = "com.docker.network.bridge.enable_icc";

/// `--opt com.docker.network.bridge.enable_icc=false`, read as Docker does,
/// with Go's `ParseBool`: on unless the option says otherwise.
pub fn icc_option(options: &serde_json::Value) -> Result<bool, String> {
    let Some(raw) = options.get(ICC_OPTION) else { return Ok(true) };
    match raw.as_str().unwrap_or_default() {
        "1" | "t" | "T" | "true" | "TRUE" | "True" => Ok(true),
        "0" | "f" | "F" | "false" | "FALSE" | "False" => Ok(false),
        raw => Err(format!("failed to parse {ICC_OPTION} value: {raw} (strconv.ParseBool: parsing {raw:?}: invalid syntax)")),
    }
}

/// One of a network's `--opt`s; empty when it was not given. Docker takes
/// no option that is not a string.
fn option<'a>(options: &'a serde_json::Value, k: &str) -> Result<&'a str, String> {
    match options.get(k) {
        None => Ok(""),
        Some(v) => v.as_str().ok_or_else(|| format!("invalid network option {k}: {v} is not a string")),
    }
}

/// `parent` is refused: it would put the containers on a network of the
/// machine's, where Asagiri's own interface there is all that can be reached.
fn no_parent(options: &serde_json::Value, driver: &str) -> Result<(), String> {
    match option(options, "parent")? {
        "" => Ok(()),
        p => Err(format!("Asagiri's {driver} networks have no parent interface (-o parent={p}): they connect containers to each other only")),
    }
}

/// A macvlan network's `--opt`s, checked: the mode in Docker's words.
fn check_macvlan(options: &serde_json::Value) -> Result<(), String> {
    match option(options, "macvlan_mode")? {
        "" | "bridge" | "private" | "vepa" | "passthru" => {}
        m => return Err(format!("requested macvlan mode '{m}' is not valid, 'bridge' mode is the macvlan driver default")),
    }
    no_parent(options, "macvlan")
}

/// An ipvlan network's `--opt`s, checked: the mode and the flag in Docker's
/// words.
fn check_ipvlan(options: &serde_json::Value) -> Result<(), String> {
    match option(options, "ipvlan_mode")? {
        "" | "l2" | "l3" | "l3s" => {}
        m => return Err(format!("requested ipvlan mode '{m}' is not valid, 'l2' mode is the ipvlan driver default")),
    }
    match option(options, "ipvlan_flag")? {
        "" | "bridge" | "private" | "vepa" => {}
        f => return Err(format!("requested ipvlan flag '{f}' is not valid, 'bridge' is the ipvlan driver default")),
    }
    no_parent(options, "ipvlan")
}

/// One IPv6 `IPAM.Config` entry, checked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ipam6 {
    pub subnet: [u8; 16],
    pub prefix: u8,
    pub gateway: Option<[u8; 16]>,
    pub ip_range: Option<([u8; 16], u8)>,
    pub aux: BTreeMap<String, [u8; 16]>,
}

/// One IPv4 `IPAM.Config` entry, checked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ipam {
    pub subnet: [u8; 4],
    pub prefix: u8,
    pub gateway: Option<[u8; 4]>,
    pub ip_range: Option<([u8; 4], u8)>,
    pub aux: BTreeMap<String, [u8; 4]>,
}

/// Whether two subnets share any address.
pub fn overlaps(a: ([u8; 4], u8), b: ([u8; 4], u8)) -> bool {
    in_subnet(a.0, b.0, b.1) || in_subnet(b.0, a.0, a.1)
}

pub fn parse_ip(s: &str) -> Option<[u8; 4]> {
    s.parse::<std::net::Ipv4Addr>().ok().map(|a| a.octets())
}

/// `02:42:ac:11:00:02`.
pub fn parse_mac(s: &str) -> Option<[u8; 6]> {
    let mut mac = [0u8; 6];
    let mut parts = s.split(':');
    for b in &mut mac {
        // from_str_radix alone would also take a sign (`+2`).
        let p = parts.next().filter(|p| p.len() == 2 && p.bytes().all(|c| c.is_ascii_hexdigit()))?;
        *b = u8::from_str_radix(p, 16).ok()?;
    }
    parts.next().is_none().then_some(mac)
}

/// `10.5.0.0/16`; `what` names it in errors, as Docker does.
fn parse_cidr(s: &str, what: &str) -> Result<([u8; 4], u8), String> {
    let bad = || format!("invalid {what} {s}: invalid CIDR block notation");
    let (ip, bits) = s.split_once('/').ok_or_else(bad)?;
    let ip = parse_ip(ip).ok_or_else(bad)?;
    // str::parse would also take a sign (`/+24`); Go's ParseCIDR does not.
    if !bits.bytes().all(|b| b.is_ascii_digit()) {
        return Err(bad());
    }
    let bits: u8 = bits.parse().ok().filter(|b| *b <= 32).ok_or_else(bad)?;
    let mask = if bits == 0 { 0 } else { u32::MAX << (32 - bits as u32) };
    let net = (u32::from_be_bytes(ip) & mask).to_be_bytes();
    if net != ip {
        return Err(format!("invalid {what} {s}: it should be {}/{bits}", ip_str(net)));
    }
    Ok((ip, bits))
}

/// `fd00:1::/64`; `what` names it in errors, as Docker does.
fn parse_cidr6(s: &str, what: &str) -> Result<([u8; 16], u8), String> {
    let bad = || format!("invalid {what} {s}: invalid CIDR block notation");
    let (ip, bits) = s.split_once('/').ok_or_else(bad)?;
    let ip = parse_ip6(ip).ok_or_else(bad)?;
    // str::parse would also take a sign (`/+24`); Go's ParseCIDR does not.
    if !bits.bytes().all(|b| b.is_ascii_digit()) {
        return Err(bad());
    }
    let bits: u8 = bits.parse().ok().filter(|b| *b <= 128).ok_or_else(bad)?;
    let net = (u128::from_be_bytes(ip) & mask6(bits)).to_be_bytes();
    if net != ip {
        return Err(format!("invalid {what} {s}: it should be {}/{bits}", ip6_str(net)));
    }
    Ok((ip, bits))
}

/// One IPv6 `IPAM.Config` entry.
fn parse_ipam6(c: &serde_json::Value, subnet: &str) -> Result<Ipam6, String> {
    let field = |k: &str| c[k].as_str().unwrap_or("").to_owned();
    let (net, prefix) = parse_cidr6(subnet, "subnet")?;
    // A network needs room for the gateway and at least one container.
    if !(1..=126).contains(&prefix) {
        return Err(format!("invalid subnet {subnet}: Asagiri supports IPv6 prefixes from /1 to /126"));
    }
    let inside = |ip: [u8; 16]| in_subnet6(ip, net, prefix);
    let ip_range = match field("IPRange") {
        r if r.is_empty() => None,
        r => {
            let (rn, rp) = parse_cidr6(&r, "ip-range")?;
            if rp < prefix || !inside(rn) {
                return Err(format!("invalid ip-range {r}: parent subnet {subnet} does not contain ip-range"));
            }
            Some((rn, rp))
        }
    };
    let address = |s: &str, what: &str| -> Result<[u8; 16], String> {
        let ip = parse_ip6(s).ok_or_else(|| format!("invalid {what} {s}: invalid address"))?;
        if !inside(ip) {
            return Err(format!("invalid {what} {s}: parent subnet {subnet} does not contain ip address {s}"));
        }
        Ok(ip)
    };
    let gateway = match field("Gateway") {
        g if g.is_empty() => None,
        g => Some(address(&g, "gateway")?),
    };
    let mut aux = BTreeMap::new();
    if let Some(map) = c["AuxiliaryAddresses"].as_object() {
        for (name, ip) in map {
            aux.insert(name.clone(), address(ip.as_str().unwrap_or(""), &format!("auxiliary address {name}"))?);
        }
    }
    Ok(Ipam6 { subnet: net, prefix, gateway, ip_range, aux })
}

/// Rejects subnet network (`host == 0`) and broadcast (`host == (u32::MAX >> prefix)`)
/// addresses for IPAM gateway and auxiliary addresses on subnets with `prefix < 31`
/// (guarding `prefix < 31` so `/31` and `/32` never overflow the shift).
fn check_ipam_host_addr(ip: [u8; 4], net: [u8; 4], prefix: u8, what: &str, s: &str, subnet: &str) -> Result<(), String> {
    if network_or_broadcast(ip, net, prefix) {
        return Err(format!("invalid {what} {s}: it is the network or broadcast address of subnet {subnet}"));
    }
    Ok(())
}

/// The `IPAM` object of a network create request: the default driver, at
/// most one IPv4 and one IPv6 pool.
#[cfg(test)]
pub fn parse_ipam(v: &serde_json::Value) -> Result<Option<Ipam>, String> {
    parse_ipam_both(v).map(|(v4, _)| v4)
}

/// `parse_ipam`, with the IPv6 entry too.
pub fn parse_ipam_both(v: &serde_json::Value) -> Result<(Option<Ipam>, Option<Ipam6>), String> {
    match v["Driver"].as_str().unwrap_or("") {
        "" | "default" => {}
        d => return Err(format!("Asagiri supports only the default IPAM driver, not {d}")),
    }
    let configs = v["Config"].as_array().map(Vec::as_slice).unwrap_or(&[]);
    let mut out: Option<Ipam> = None;
    let mut out6: Option<Ipam6> = None;
    for c in configs {
        let field = |k: &str| c[k].as_str().unwrap_or("").to_owned();
        let subnet = field("Subnet");
        if subnet.contains(':') {
            let parsed = parse_ipam6(c, &subnet)?;
            if out6.is_some() {
                return Err("Asagiri supports one IPv6 subnet per network".into());
            }
            out6 = Some(parsed);
            continue;
        }
        if subnet.is_empty() {
            if field("Gateway").is_empty() && field("IPRange").is_empty() {
                continue;
            }
            return Err("invalid network config: an IP range or gateway needs a subnet".into());
        }
        let (net, prefix) = parse_cidr(&subnet, "subnet")?;
        if out.is_some() {
            return Err("Asagiri supports one IPv4 subnet per network".into());
        }
        if !(8..=30).contains(&prefix) {
            return Err(format!("invalid subnet {subnet}: Asagiri supports prefixes from /8 to /30"));
        }
        let inside = |ip: [u8; 4]| in_subnet(ip, net, prefix);
        let ip_range = match field("IPRange") {
            r if r.is_empty() => None,
            r => {
                let (rn, rp) = parse_cidr(&r, "ip-range")?;
                if rp < prefix || !inside(rn) {
                    return Err(format!("invalid ip-range {r}: parent subnet {subnet} does not contain ip-range"));
                }
                Some((rn, rp))
            }
        };
        let address = |s: &str, what: &str| -> Result<[u8; 4], String> {
            let ip = parse_ip(s).ok_or_else(|| format!("invalid {what} {s}: invalid address"))?;
            if !inside(ip) {
                return Err(format!("invalid {what} {s}: parent subnet {subnet} does not contain ip address {s}"));
            }
            check_ipam_host_addr(ip, net, prefix, what, s, &subnet)?;
            Ok(ip)
        };
        let gateway = match field("Gateway") {
            g if g.is_empty() => None,
            g => Some(address(&g, "gateway")?),
        };
        let mut aux = BTreeMap::new();
        if let Some(map) = c["AuxiliaryAddresses"].as_object() {
            for (name, ip) in map {
                aux.insert(name.clone(), address(ip.as_str().unwrap_or(""), &format!("auxiliary address {name}"))?);
            }
        }
        out = Some(Ipam { subnet: net, prefix, gateway, ip_range, aux });
    }
    Ok((out, out6))
}

impl Networks {
    pub fn load(root: &std::path::Path) -> io::Result<Networks> {
        let path = root.join("networks.json");
        let saved: Vec<Network> = match std::fs::read(&path) {
            Ok(b) => serde_json::from_slice::<Vec<Network>>(&b).unwrap_or_default().into_iter().filter(|n| !n.builtin()).collect(),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Vec::new(),
            Err(e) => return Err(e),
        };
        // An older Asagiri stored any value for this option and ignored it: one
        // that is not a boolean still leaves the containers connected.
        for n in &saved {
            if let Err(e) = icc_option(&n.options) {
                crate::diag::warn!("enable_icc is not a boolean: the network's containers stay connected", network = n.name.clone(), error = e);
            }
        }
        // A saved network whose subnet the host has taken since (Docker
        // started while Asagiri was stopped), or Docker will take back when it
        // starts, moves off it; one whose subnet the user gave is refused at
        // its next container if the host holds it (#489).
        let host = host_networks();
        let avoid_user = collision_avoidance_enabled();
        let mut saved = saved;
        let mut moved = false;
        for i in 0..saved.len() {
            let taken: Vec<([u8; 4], u8)> = saved.iter().enumerate().filter(|(j, n)| *j != i && !n.bridge.is_empty()).map(|(_, n)| (n.subnet, n.prefix)).collect();
            let n = &mut saved[i];
            match n.settle(&taken, &host, avoid_user) {
                Ok(Some(was)) => {
                    crate::diag::warn!("network moved off a subnet the host has taken", network = n.name, from = was, to = n.subnet_str());
                    moved = true;
                }
                Ok(None) => {}
                Err(e) => crate::diag::warn!("network's subnet is taken on the host", error = e),
            }
        }
        // 172.17.0.0/16 as Docker uses, unless the host is already on it
        // (Asagiri on a Linux host inside another engine's container), Docker
        // here will take it back when it starts, or a saved network has it.
        // Chosen afresh at each start: never saved, as Docker's own default
        // bridge is not.
        // With a pool of its own (Settings → Network → Container addresses),
        // the pool's first free block: nothing runs on the bridge yet, so a
        // changed pool moves it here. A pool with no room leaves it on
        // Docker's, so the engine still starts.
        let taken: Vec<([u8; 4], u8)> = saved.iter().map(|n| (n.subnet, n.prefix)).collect();
        let mut avoid = host.clone();
        avoid.extend(computer_networks());
        let (subnet, prefix) = match default_bridge_subnet(&taken, &avoid) {
            Ok(s) => s,
            // Off a Linux host the VM has a network of its own: nothing the
            // host routes can clash with Docker's addresses, so the engine
            // still starts on them.
            Err(_) if host.is_empty() => ([172, 17, 0, 0], 16),
            Err(e) => return Err(e),
        };
        let mut bridge = builtin("bridge", "bridge", "asagiri0", subnet, [subnet[0], subnet[1], subnet[2], 1]);
        bridge.prefix = prefix;
        // `ASAGIRI_BRIDGE_IPV6=1`, as Docker's daemon.json `"ipv6": true`: the
        // default bridge gets an IPv6 /64 too. Off by default, as Docker's.
        let ula = ula_prefix(root);
        if std::env::var("ASAGIRI_BRIDGE_IPV6").is_ok_and(|v| v == "1" || v == "true") {
            let taken6: Vec<([u8; 16], u8)> = saved.iter().filter_map(|n| n.v6.as_ref()).map(|v| (v.subnet, v.prefix)).collect();
            if let Some((s6, p6)) = free_subnet6(ula, "bridge", &taken6) {
                let gateway = (u128::from_be_bytes(s6) + 1).to_be_bytes();
                bridge.v6 = Some(V6 { subnet: s6, prefix: p6, gateway, user_subnet: false, ip_range: None, aux: BTreeMap::new(), used: BTreeSet::new() });
            }
        }
        let mut list = vec![bridge, builtin("host", "host", "", [0; 4], [0; 4]), builtin("none", "null", "", [0; 4], [0; 4])];
        list.extend(saved);
        let networks = Networks { list, path, ula };
        if moved {
            networks.save();
        }
        Ok(networks)
    }

    /// Re-picks the default bridge (`asagiri0`) from the configured pool when no
    /// container is using it: called on engine sleep/restart and when Windows'
    /// host network list arrives after startup in WSL2.
    pub fn refresh_default_bridge(&mut self) -> Option<([u8; 4], u8)> {
        self.refresh_default_bridge_with(super::pool::custom(), &routes_of(&avoided()))
    }

    fn refresh_default_bridge_with(&mut self, pool: Option<([u8; 4], u8)>, routes: &[(u32, u32)]) -> Option<([u8; 4], u8)> {
        if self.in_use("bridge") {
            return None;
        }
        let taken: Vec<([u8; 4], u8)> = self.list.iter().filter(|n| !n.bridge.is_empty() && n.name != "bridge").map(|n| (n.subnet, n.prefix)).collect();
        let (subnet, prefix) = pick_default_bridge(pool, &taken, routes)?;
        let b = self.find_mut("bridge")?;
        if (b.subnet, b.prefix) == (subnet, prefix) {
            return None;
        }
        let was = b.subnet_str();
        b.subnet = subnet;
        b.prefix = prefix;
        b.gateway = [subnet[0], subnet[1], subnet[2], 1];
        crate::diag::info!("default bridge moved", from = was, to = b.subnet_str());
        Some((subnet, prefix))
    }

    /// Before a network's first container: its subnet checked against the
    /// host's once more (`Network::settle`), as the host may have taken it
    /// since it was chosen. Bridges are made at a network's first container,
    /// so Docker started after Asagiri, or at boot before Asagiri's containers
    /// came back, may hold it by then. Nothing to do while containers are
    /// on it (their bridge, and its route, came first), off a Linux host
    /// (Asagiri's VM has its own network), or for host and none.
    pub fn settle(&mut self, key: &str) -> Result<(), String> {
        if self.find(key).is_none_or(|n| n.bridge.is_empty() || !n.used.is_empty()) {
            return Ok(());
        }
        self.settle_with_avoidance(key, &host_networks(), collision_avoidance_enabled())
    }

    #[cfg(test)]
    fn settle_with(&mut self, key: &str, host: &[HostNet]) -> Result<(), String> {
        self.settle_with_avoidance(key, host, true)
    }

    fn settle_with_avoidance(&mut self, key: &str, host: &[HostNet], avoid_user_collisions: bool) -> Result<(), String> {
        let Some(n) = self.find(key) else { return Ok(()) };
        if n.bridge.is_empty() || !n.used.is_empty() || host.is_empty() {
            return Ok(());
        }
        let name = n.name.clone();
        let taken: Vec<([u8; 4], u8)> = self.list.iter().filter(|o| !o.bridge.is_empty() && o.name != name).map(|o| (o.subnet, o.prefix)).collect();
        let Some(n) = self.find_mut(&name) else { return Ok(()) };
        let Some(was) = n.settle(&taken, host, avoid_user_collisions)? else { return Ok(()) };
        crate::diag::warn!("network moved off a subnet the host has taken", network = name, from = was, to = n.subnet_str());
        let saved = !n.builtin();
        if saved {
            self.save();
        }
        Ok(())
    }

    fn save(&self) {
        if let Err(error) = self.write_networks(false) {
            crate::diag::error!("saving networks failed", error = error);
        }
    }

    fn write_networks(&self, durable: bool) -> io::Result<()> {
        let user: Vec<_> = self.list.iter().filter(|n| !n.builtin()).collect();
        let tmp = self.path.with_extension("json.tmp");
        let file = std::fs::File::create(&tmp)?;
        let mut writer = std::io::BufWriter::new(&file);
        serde_json::to_writer(&mut writer, &user)?;
        std::io::Write::flush(&mut writer)?;
        if durable { file.sync_all()?; }
        std::fs::rename(tmp, &self.path)
    }

    pub fn all(&self) -> &[Network] {
        &self.list
    }

    /// By name, full id or id prefix. `default` is Docker's alias for `bridge`.
    pub fn find(&self, key: &str) -> Option<&Network> {
        let key = if key == "default" || key.is_empty() { "bridge" } else { key };
        self.list
            .iter()
            .find(|n| n.name == key || n.id == key)
            .or_else(|| self.list.iter().find(|n| key.len() >= 6 && n.id.starts_with(key)))
    }

    pub(super) fn find_mut(&mut self, name: &str) -> Option<&mut Network> {
        self.list.iter_mut().find(|n| n.name == name)
    }

    pub fn create(&mut self, name: &str, s: Settings) -> Result<Network, String> {
        let n = self.new_network(name, s)?;
        self.list.push(n.clone());
        self.save();
        Ok(n)
    }

    fn new_network(&self, name: &str, s: Settings) -> Result<Network, String> {
        if name.is_empty() || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b"_.-".contains(&b)) {
            return Err(format!("invalid network name {name:?}"));
        }
        // `find` takes `default` for `bridge`, so a network by that name could
        // never be reached or removed; Docker refuses it as predefined.
        if name == "default" {
            return Err("operation is not permitted on predefined default network".into());
        }
        if self.find(name).is_some_and(|n| n.name == name) {
            return Err(format!("network with name {name} already exists"));
        }
        if s.no_ipv4 && !s.ipv6 {
            return Err("invalid network config: IPv4 or IPv6 must be enabled".into());
        }
        let options = checked_options(s.options.clone())?;
        checked_gateway_options(&options, s.internal, s.ipv6)?;
        if s.no_ipv4 && s.ipam.is_some() {
            return Err("invalid network config: an IPv4 subnet was given, but IPv4 is disabled (--ipv4=false)".into());
        }
        if s.macvlan {
            check_macvlan(&s.options)?;
        } else {
            mtu_option(&s.options, s.ipv6)?;
            icc_option(&s.options)?;
        }
        if s.ipvlan {
            check_ipvlan(&s.options)?;
        }
        let own_link = s.macvlan || s.ipvlan;
        let taken: Vec<([u8; 4], u8)> = self.list.iter().filter(|n| !n.bridge.is_empty()).map(|n| (n.subnet, n.prefix)).collect();
        let (subnet, gateway) = match &s.ipam {
            Some(ipam) => {
                if taken.iter().any(|t| overlaps(*t, (ipam.subnet, ipam.prefix))) {
                    return Err("invalid pool request: Pool overlaps with other one on this address space".into());
                }
                // Docker's default gateway: the subnet's first address. A
                // macvlan or ipvlan network has one only when it is asked for.
                let first = if own_link { [0; 4] } else { (u32::from_be_bytes(ipam.subnet) + 1).to_be_bytes() };
                ((ipam.subnet, ipam.prefix), ipam.gateway.unwrap_or(first))
            }
            None => {
                // IPv6-only networks (`--ipv4=false --ipv6`) only need an
                // internal IPv4 identifier for guest DNS/MAC bookkeeping, so
                // an exhausted custom IPv4 pool falls back to Docker's range.
                let subnet = free_subnet(&taken, false)
                    .or_else(|| s.no_ipv4.then(|| pick(None, &taken, false, &[])).flatten())
                    .ok_or_else(|| match super::pool::custom() {
                        Some(pool) => format!("no free subnet left in the container address pool {} (Settings → Network → Container addresses)", super::pool::cidr(pool)),
                        None => "no free subnet left".to_owned(),
                    })?;
                let mut gateway = subnet.0;
                gateway[3] = 1;
                (subnet, if own_link { [0; 4] } else { gateway })
            }
        };
        let v6 = if s.ipv6 {
            let taken6: Vec<([u8; 16], u8)> = self.list.iter().filter_map(|n| n.v6.as_ref()).map(|v| (v.subnet, v.prefix)).collect();
            let (subnet, prefix, user) = match &s.ipam6 {
                Some(i) => {
                    if taken6.iter().any(|t| overlaps6(*t, (i.subnet, i.prefix))) {
                        return Err("invalid pool request: Pool overlaps with other one on this address space".into());
                    }
                    (i.subnet, i.prefix, true)
                }
                None => {
                    let (s, p) = free_subnet6(self.ula, name, &taken6).ok_or("no free IPv6 subnet left")?;
                    (s, p, false)
                }
            };
            let first = if own_link { [0; 16] } else { (u128::from_be_bytes(subnet) + 1).to_be_bytes() };
            Some(V6 {
                subnet,
                prefix,
                gateway: s.ipam6.as_ref().and_then(|i| i.gateway).unwrap_or(first),
                user_subnet: user,
                ip_range: s.ipam6.as_ref().and_then(|i| i.ip_range),
                aux: s.ipam6.as_ref().map(|i| i.aux.clone()).unwrap_or_default(),
                used: BTreeSet::new(),
            })
        } else {
            // An IPv6 IPAM entry without --ipv6 is ignored, as Docker does (#433).
            None
        };
        // A macvlan or ipvlan network's link is named apart from the
        // bridges, so a name is never taken up again as another kind.
        let (driver, device) = match (s.macvlan, s.ipvlan) {
            (true, _) => ("macvlan", "asagirim"),
            (false, true) => ("ipvlan", "asagirii"),
            (false, false) => ("bridge", "asagiri"),
        };
        // IFNAMSIZ includes the NUL: even the eight-byte macvlan/ipvlan
        // prefix must leave the interface name at most 15 bytes long.
        let index = (1..=9_999_999).find(|i| !self.list.iter().any(|n| n.bridge == format!("{device}{i}")))
            .ok_or("no interface names available")?;
        let n = Network {
            id: super::engine::random_hex(32),
            name: name.into(),
            driver: driver.into(),
            bridge: format!("{device}{index}"),
            subnet: subnet.0,
            prefix: subnet.1,
            gateway,
            created_ns: now_ns(),
            labels: s.labels,
            internal: s.internal,
            user_subnet: s.ipam.is_some(),
            ip_range: s.ipam.as_ref().and_then(|i| i.ip_range),
            aux: s.ipam.map(|i| i.aux).unwrap_or_default(),
            options,
            ipam_options: s.ipam_options,
            attachable: s.attachable,
            no_ipv4: s.no_ipv4,
            v6,
            used: BTreeSet::new(),
        };
        Ok(n)
    }

    pub fn remove(&mut self, key: &str) -> Result<(), String> {
        let name = self.find(key).map(|n| n.name.clone()).ok_or_else(|| format!("network {key} not found"))?;
        let n = self.find_mut(&name).expect("found");
        if n.builtin() {
            return Err(format!("{name} is a pre-defined network and cannot be removed"));
        }
        if !n.used.is_empty() || n.v6.as_ref().is_some_and(|v| !v.used.is_empty()) {
            return Err(format!("error while removing network: network {name} has active endpoints"));
        }
        self.list.retain(|n| n.name != name);
        self.save();
        Ok(())
    }

    /// A free address that none of `avoid` (fixed addresses other
    /// containers will ask for) is, so those still get theirs.
    pub fn allocate_avoiding(&mut self, name: &str, avoid: &[[u8; 4]]) -> Option<[u8; 4]> {
        self.find_mut(name).and_then(|n| n.allocate_avoiding(avoid))
    }

    /// Takes a fixed address on a network, or says why it cannot.
    pub fn reserve(&mut self, name: &str, ip: [u8; 4]) -> Result<(), String> {
        self.find_mut(name).ok_or_else(|| format!("network {name} not found"))?.reserve(ip)
    }

    pub fn release(&mut self, name: &str, ip: [u8; 4]) {
        if let Some(n) = self.find_mut(name) {
            n.release(ip);
        }
    }

    /// An IPv6 address on an `--ipv6` network: the fixed one asked for, or
    /// the next free one past `avoid`. None for a network without IPv6.
    pub fn allocate6(&mut self, name: &str, want: Option<[u8; 16]>, avoid: &[[u8; 16]]) -> Result<Option<[u8; 16]>, String> {
        let n = self.find_mut(name).ok_or_else(|| format!("network {name} not found"))?;
        if n.v6.is_none() {
            return match want {
                Some(ip) => n.check_static6(ip).map(|()| None),
                None => Ok(None),
            };
        }
        match want {
            Some(ip) => n.reserve6(ip).map(|()| Some(ip)),
            None => n.v6.as_mut().expect("checked").allocate_avoiding(avoid).map(Some).ok_or_else(|| format!("no free IPv6 address left on network {name}")),
        }
    }

    pub fn release6(&mut self, name: &str, ip: [u8; 16]) {
        if let Some(v6) = self.find_mut(name).and_then(|n| n.v6.as_mut()) {
            v6.release(ip);
        }
    }

    pub fn in_use(&self, name: &str) -> bool {
        self.list.iter().any(|n| n.name == name && !n.used.is_empty())
    }

    /// IPv4 subnets of every `--internal` bridge network.
    pub fn internal_subnets(&self) -> Vec<([u8; 4], u8)> {
        self.list
            .iter()
            .filter(|n| n.internal && !n.bridge.is_empty())
            .map(|n| (n.subnet, n.prefix))
            .collect()
    }
}

/// The default bridge's subnet, or an error when the whole pool is taken:
/// falling back to 172.17.0.0/16 anyway would hand out a subnet the host
/// already routes (#489), so the daemon fails to start loudly instead.
/// With a pool of its own (Settings → Network → Container addresses),
/// takes the pool's first free block; if that pool has no room, falls back
/// to Docker's pool (still avoiding host routes and interfaces).
fn pick_default_bridge(pool: Option<([u8; 4], u8)>, taken: &[([u8; 4], u8)], routes: &[(u32, u32)]) -> Option<([u8; 4], u8)> {
    pick(pool, taken, true, routes).or_else(|| {
        let p = pool?;
        crate::diag::warn!("no room for the default bridge in the container address pool: it keeps Docker's addresses", pool = super::pool::cidr(p));
        pick(None, taken, true, routes)
    })
}

fn default_bridge_subnet(taken: &[([u8; 4], u8)], host: &[HostNet]) -> io::Result<([u8; 4], u8)> {
    pick_default_bridge(super::pool::custom(), taken, &routes_of(host)).ok_or_else(|| io::Error::other(NO_FREE_SUBNET))
}

const NO_FREE_SUBNET: &str = "no free subnet for the default bridge: 172.17.0.0/16 … 172.31.0.0/16 and 10.89.0.0/24 … 10.89.255.0/24 are all routed on this host or used by another network";

/// The first free subnet from the pool in Settings, skipping ones Asagiri
/// already uses, the host's own links and interfaces, and this computer's
/// own networks.
fn free_subnet(taken: &[([u8; 4], u8)], default_bridge: bool) -> Option<([u8; 4], u8)> {
    free_subnet_with(taken, default_bridge, &avoided())
}

/// What new subnets keep clear of: the host's own networks (a Linux host's)
/// and this computer's networks and VPNs (pool.rs).
fn avoided() -> Vec<HostNet> {
    let mut host = host_networks();
    host.extend(computer_networks());
    host
}

/// This computer's interfaces and Windows' networks (pool.rs), as host
/// networks to keep clear of.
fn computer_networks() -> Vec<HostNet> {
    super::pool::avoid().into_iter().map(|(net, mask)| HostNet { net, mask, addr: net.to_be_bytes(), dev: "this computer's network".into(), saved: false }).collect()
}

/// (network, mask) of each, as `pick` compares them.
fn routes_of(host: &[HostNet]) -> Vec<(u32, u32)> {
    host.iter().map(|h| (h.net, h.mask)).collect()
}

/// The first free subnet against `host`'s networks, as `free_subnet` does
/// against the live host's. Split out so tests can feed it a host.
fn free_subnet_with(taken: &[([u8; 4], u8)], default_bridge: bool, host: &[HostNet]) -> Option<([u8; 4], u8)> {
    pick(super::pool::custom(), taken, default_bridge, &routes_of(host))
}

/// The first free subnet. With the default pool, as Docker hands them out:
/// 172.17.0.0/16 (only for the default bridge), then 172.18.0.0/16 …
/// 172.31.0.0/16, then 10.89.N.0/24. With a pool of its own, its blocks in
/// order (a /16 each from a /15 or larger, else a /24): the first is the
/// default bridge's, which other networks take only when nothing else is
/// free.
fn pick(pool: Option<([u8; 4], u8)>, taken: &[([u8; 4], u8)], default_bridge: bool, routes: &[(u32, u32)]) -> Option<([u8; 4], u8)> {
    let free = |(s, p): &([u8; 4], u8)| {
        let (net, mask) = (u32::from_be_bytes(*s), mask4(*p));
        !taken.iter().any(|t| overlaps(*t, (*s, *p))) && !routes.iter().any(|(rn, rm)| (net & rm) == *rn || (rn & mask) == net)
    };
    let Some(pool) = pool else {
        let first = if default_bridge { 17 } else { 18 };
        return (first..=31u8).map(|b| ([172, b, 0, 0], 16u8)).chain((0..=255u8).map(|c| ([10, 89, c, 0], 24u8))).find(free);
    };
    let block = super::pool::block(pool);
    let n = super::pool::room(pool);
    let at = |i: u32| ((u32::from_be_bytes(pool.0) + (i << (32 - block as u32))).to_be_bytes(), block);
    let order: Box<dyn Iterator<Item = u32>> = if default_bridge { Box::new(0..n) } else { Box::new((1..n).chain(std::iter::once(0))) };
    order.map(at).find(free)
}

/// A subnet the host itself is on, outside Asagiri's bridges: an on-link route
/// or an interface's address, and the interface it is on. Or one Docker
/// will take back when it starts (`docker_saved`): not on the host now.
#[derive(Debug, Clone, Eq)]
struct HostNet {
    net: u32,
    mask: u32,
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    addr: [u8; 4],
    dev: String,
    saved: bool,
}

impl PartialEq for HostNet {
    fn eq(&self, other: &Self) -> bool {
        (self.net, self.mask, &self.dev, self.saved) == (other.net, other.mask, &other.dev, other.saved)
    }
}

/// The netmask of a prefix length: the proved `ports::ipv4_mask`.
fn mask4(prefix: u8) -> u32 {
    super::ports::ipv4_mask(prefix)
}

impl HostNet {
    fn new(dev: &str, addr: [u8; 4], mask: u32) -> HostNet {
        HostNet { net: u32::from_be_bytes(addr) & mask, mask, addr, dev: dev.to_owned(), saved: false }
    }

    /// Shares any address with `subnet`: a new subnet keeps clear of it.
    /// The pick itself goes through `routes_of` and `pick`; only the tests
    /// ask this.
    #[cfg(test)]
    fn overlaps(&self, subnet: [u8; 4], prefix: u8) -> bool {
        let net = u32::from_be_bytes(subnet);
        (net & self.mask) == self.net || (self.net & mask4(prefix)) == net
    }

    /// Lies inside `subnet` (or is it), so the host routes that part of it,
    /// `gateway` included when it is in it, to `dev` and not to Asagiri's
    /// bridge: the kernel picks the more specific route, and of two equal
    /// ones the older. A host network around Asagiri's leaves it working.
    fn inside(&self, subnet: [u8; 4], prefix: u8) -> bool {
        self.mask >= mask4(prefix) && (self.net & mask4(prefix)) == u32::from_be_bytes(subnet)
    }

    fn contains(&self, ip: [u8; 4]) -> bool {
        u32::from_be_bytes(ip) & self.mask == self.net
    }

    fn cidr(&self) -> String {
        format!("{}/{}", ip_str(self.net.to_be_bytes()), self.mask.count_ones())
    }
}

impl Network {
    /// A subnet a host network has taken since it was chosen (#489): Docker
    /// started while Asagiri was stopped, or before this network's first
    /// container, and its docker0 or br-… holds it now. A subnet from the
    /// pool (the default bridge's, or one made without `--subnet`) moves to
    /// a free one: no container can have asked for an address on it, and
    /// each gets a new one when it starts, as its address is handed out
    /// then. A subnet the user gave stays (as Docker keeps it), unless the
    /// host's network takes its gateway's part: then nothing on it would
    /// work, and its containers are refused with the reason. Returns what
    /// moved, for the log.
    fn settle(&mut self, taken: &[([u8; 4], u8)], host: &[HostNet], avoid_user_collisions: bool) -> Result<Option<String>, String> {
        if self.bridge.is_empty() || self.no_ipv4 {
            return Ok(None);
        }
        let inside: Vec<&HostNet> = host.iter().filter(|h| h.inside(self.subnet, self.prefix)).collect();
        let Some(h) = inside.first() else { return Ok(None) };
        // Only a network on the host now breaks this one now; one Docker
        // saved is reason to move a pool subnet before it does, not to
        // refuse the user's.
        let shadowed = inside.iter().find(|h| !h.saved && h.contains(self.gateway));
        let refuse = |h: &HostNet| {
            format!(
                "network {}'s subnet {} is also on this host's interface {} ({}), another engine's network (Docker's docker0 or br-…, say), so its containers could not reach their gateway {}. Remove that network, or make {} again with another --subnet",
                self.name,
                self.subnet_str(),
                h.dev,
                h.cidr(),
                ip_str(self.gateway),
                self.name
            )
        };
        if self.user_subnet {
            if !avoid_user_collisions {
                return Ok(None);
            }
            return match shadowed {
                Some(h) => Err(refuse(h)),
                None => Ok(None),
            };
        }
        let Some((s, p)) = free_subnet_with(taken, self.name == "bridge", host) else {
            return match shadowed {
                Some(h) => Err(refuse(h)),
                None => Ok(None),
            };
        };
        let was = format!("{} ({} {} as {})", self.subnet_str(), if h.saved { "Docker keeps" } else { "on" }, h.dev, h.cidr());
        self.subnet = s;
        self.prefix = p;
        self.gateway = [s[0], s[1], s[2], 1];
        Ok(Some(was))
    }
}

/// Resolves Linux host-interface collision avoidance for explicit `--subnet`
/// networks (#489, #1203). `ASAGIRI_NETWORK_COLLISION_AVOIDANCE` (`0|false` or
/// `1|true`) wins over `daemon_json_val`; unknown env values fall back to it.
/// Asagiri reads no `network-collision-avoidance` key from daemon.json, so the
/// daemon passes `true` (avoidance on unless the variable turns it off).
/// Automatic pool picks always avoid host interfaces and `docker0`.
fn collision_avoidance_enabled_from(env_val: Option<&str>, daemon_json_val: bool) -> bool {
    if let Some(v) = env_val {
        if v == "0" || v.eq_ignore_ascii_case("false") {
            return false;
        }
        if v == "1" || v.eq_ignore_ascii_case("true") {
            return true;
        }
    }
    daemon_json_val
}

fn collision_avoidance_enabled() -> bool {
    let env = std::env::var("ASAGIRI_NETWORK_COLLISION_AVOIDANCE").ok();
    collision_avoidance_enabled_from(env.as_deref(), true)
}

/// The host's own networks: its on-link routes plus the subnets its
/// interfaces have addresses on, outside Asagiri's bridges. Only a Linux host
/// shares its routing table and interfaces with Asagiri.
#[cfg(target_os = "linux")]
fn host_networks() -> Vec<HostNet> {
    let mut out = kernel_networks();
    out.extend(docker_saved());
    out
}

/// The kernel's part of [`host_networks`], its on-link routes and interface
/// addresses, read again only once rtnetlink has said a link, an IPv4
/// address or a route changed since the last read ([`NetWatch`]). Without the watch
/// (no netlink socket), every call reads them.
#[cfg(target_os = "linux")]
fn kernel_networks() -> Vec<HostNet> {
    static LAST: std::sync::Mutex<Option<(NetWatch, Vec<HostNet>)>> = std::sync::Mutex::new(None);
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((watch, nets)) = last.as_ref()
        && !watch.changed()
    {
        return nets.clone();
    }
    // Watching starts (or the queue was just drained) before the read, so a
    // change made after it is waiting on the socket for the next call.
    let watch = match last.take() {
        Some((watch, _)) => Some(watch),
        None => NetWatch::open(),
    };
    let nets = read_kernel_networks();
    *last = watch.map(|w| (w, nets.clone()));
    nets
}

#[cfg(target_os = "linux")]
fn read_kernel_networks() -> Vec<HostNet> {
    let mut out = on_link_routes(&std::fs::read_to_string("/proc/net/route").unwrap_or_default());
    out.extend(host_addrs());
    out
}

/// A netlink socket in rtnetlink's link, IPv4 address and route groups
/// ([`NetWatch::GROUPS`]): the kernel queues a message on it for every
/// change to any of them.
#[cfg(target_os = "linux")]
struct NetWatch(std::os::fd::OwnedFd);

#[cfg(target_os = "linux")]
impl NetWatch {
    /// The link group too: an interface that goes down loses its on-link
    /// routes without the kernel sending a route deletion for each.
    const GROUPS: u32 = (libc::RTMGRP_LINK | libc::RTMGRP_IPV4_IFADDR | libc::RTMGRP_IPV4_ROUTE) as u32;
    /// Messages one `recvmmsg` in [`NetWatch::changed`] takes.
    const BATCH: usize = 64;

    fn open() -> Option<NetWatch> {
        use std::os::fd::FromRawFd;
        // SAFETY: plain socket and bind calls; the fd is owned at once.
        unsafe {
            let fd = libc::socket(libc::AF_NETLINK, libc::SOCK_RAW | libc::SOCK_CLOEXEC | libc::SOCK_NONBLOCK, libc::NETLINK_ROUTE);
            if fd < 0 {
                return None;
            }
            let fd = std::os::fd::OwnedFd::from_raw_fd(fd);
            let mut sa: libc::sockaddr_nl = std::mem::zeroed();
            sa.nl_family = libc::AF_NETLINK as libc::sa_family_t;
            sa.nl_groups = Self::GROUPS;
            let len = std::mem::size_of::<libc::sockaddr_nl>() as libc::socklen_t;
            if libc::bind(std::os::fd::AsRawFd::as_raw_fd(&fd), (&raw const sa).cast(), len) != 0 {
                return None;
            }
            Some(NetWatch(fd))
        }
    }

    /// Whether anything was queued since the last call, emptying the queue.
    /// An overflowed queue (ENOBUFS) or any other error counts as a change.
    /// Up to [`NetWatch::BATCH`] messages are taken by each `recvmmsg`, each
    /// cut to a byte (MSG_TRUNC drops the rest of it), as only their arrival
    /// counts: a container's start and removal queue a few dozen link
    /// messages here, which one `recv` each took one system call apiece for.
    fn changed(&self) -> bool {
        let mut bytes = [0u8; Self::BATCH];
        let mut changed = false;
        loop {
            // SAFETY: zeroed iovecs and headers, each iovec one byte of
            // `bytes`, and each header pointing at its own iovec; all live
            // through the call.
            let n = unsafe {
                let mut iov: [libc::iovec; Self::BATCH] = std::mem::zeroed();
                let mut msgs: [libc::mmsghdr; Self::BATCH] = std::mem::zeroed();
                for i in 0..Self::BATCH {
                    iov[i].iov_base = bytes.as_mut_ptr().add(i).cast();
                    iov[i].iov_len = 1;
                    msgs[i].msg_hdr.msg_iov = &raw mut iov[i];
                    msgs[i].msg_hdr.msg_iovlen = 1;
                }
                libc::recvmmsg(
                    std::os::fd::AsRawFd::as_raw_fd(&self.0),
                    msgs.as_mut_ptr(),
                    Self::BATCH as _,
                    (libc::MSG_DONTWAIT | libc::MSG_TRUNC) as _,
                    std::ptr::null_mut(),
                )
            };
            if n > 0 {
                changed = true;
                // A short batch stopped at an empty queue (or at an error,
                // which the next call reports): nothing more to read now.
                if n < Self::BATCH as i32 {
                    return true;
                }
                continue;
            }
            if n == 0 {
                return true;
            }
            match std::io::Error::last_os_error().raw_os_error() {
                Some(libc::EINTR) => continue,
                Some(libc::EAGAIN) => return changed,
                _ => return true,
            }
        }
    }
}

/// The bridges Docker Engine on this host will bring back when it starts
/// (docker0 and its networks), as its store keeps them: dockerd restores
/// each with its saved address and never looks at what else is on the host
/// then (moby daemon/libnetwork/drivers/bridge/bridge_store.go,
/// populateNetworks; for docker0, daemon/daemon_unix.go, selectBIP, takes
/// the address docker0 has). A Asagiri network on one of them while Docker is
/// stopped would break Docker's, or Asagiri's, when Docker starts. Only its
/// very first start picks a subnet around what the host has.
#[cfg(target_os = "linux")]
fn docker_saved() -> Vec<HostNet> {
    // daemon.json's data-root, else /var/lib/docker; the snap's own.
    let root = std::fs::read("/etc/docker/daemon.json")
        .ok()
        .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
        .and_then(|v| v["data-root"].as_str().map(str::to_owned))
        .unwrap_or_else(|| "/var/lib/docker".into());
    let mut out = Vec::new();
    for dir in [root.as_str(), "/var/snap/docker/common/var-lib-docker"] {
        let path = std::path::Path::new(dir).join("network/files/local-kv.db");
        match std::fs::File::open(&path) {
            Ok(f) => {
                use std::io::Read;
                let mut b = Vec::new();
                // A few dozen KiB for a few networks.
                if f.take(16 << 20).read_to_end(&mut b).is_ok() {
                    out.extend(docker_bridges(&b));
                }
            }
            // A store Asagiri can't read (not root): Docker's default.
            Err(e) if e.kind() == io::ErrorKind::PermissionDenied => out.push(HostNet { saved: true, ..HostNet::new("docker0", [172, 17, 0, 1], mask4(16)) }),
            Err(_) => {}
        }
    }
    out
}

/// Docker's saved bridges in its store's bytes. The store is a bbolt file;
/// each bridge network's configuration is a JSON object in it, written by
/// moby's networkConfiguration.MarshalJSON with sorted keys, so its
/// `"AddressIPv4":"172.17.0.1/16"` comes just before its `"BridgeName"`.
/// A copy bbolt has not reused yet may still be there after the network
/// went: a subnet more to keep clear of, and nothing worse.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn docker_bridges(b: &[u8]) -> Vec<HostNet> {
    const ADDR: &[u8] = b"\"AddressIPv4\":\"";
    const NAME: &[u8] = b"\"BridgeName\":\"";
    let quoted = |at: usize| b.get(at..).and_then(|r| r.iter().position(|c| *c == b'"').map(|end| String::from_utf8_lossy(&r[..end]).into_owned()));
    let mut out: Vec<HostNet> = Vec::new();
    let mut i = 0;
    while let Some(off) = b.get(i..).and_then(|r| r.windows(ADDR.len()).position(|w| w == ADDR)) {
        i += off + ADDR.len();
        let Some(cidr) = quoted(i) else { break };
        let parsed = cidr.split_once('/').and_then(|(a, p)| Some((parse_ip(a)?, p.parse::<u8>().ok().filter(|p| (8..=32).contains(p))?)));
        let Some((ip, prefix)) = parsed else { continue };
        let window = &b[i..(i + 512).min(b.len())];
        let dev = window.windows(NAME.len()).position(|w| w == NAME).and_then(|o| quoted(i + o + NAME.len())).filter(|n| !n.is_empty()).unwrap_or_else(|| "a Docker bridge".into());
        let h = HostNet { saved: true, ..HostNet::new(&dev, ip, mask4(prefix)) };
        if !out.contains(&h) {
            out.push(h);
        }
    }
    out
}

#[cfg(not(target_os = "linux"))]
fn host_networks() -> Vec<HostNet> {
    Vec::new()
}

#[cfg(target_os = "linux")]
pub(super) fn host_interface_ipv4() -> Vec<(String, std::net::Ipv4Addr)> {
    host_addrs().into_iter().map(|h| (h.dev, std::net::Ipv4Addr::from(h.addr))).collect()
}

#[cfg(not(target_os = "linux"))]
pub(super) fn host_interface_ipv4() -> Vec<(String, std::net::Ipv4Addr)> {
    Vec::new()
}

/// The subnets this machine's interfaces have addresses on, outside Asagiri's
/// bridges and loopback. An address stays on an interface whose route is
/// gone (a `noprefixroute` one) or not yet there, so this catches what the
/// routing table misses.
#[cfg(target_os = "linux")]
fn host_addrs() -> Vec<HostNet> {
    let mut list: *mut libc::ifaddrs = std::ptr::null_mut();
    // SAFETY: getifaddrs fills `list`, freed below; entries are read only while it lives.
    if unsafe { libc::getifaddrs(&mut list) } != 0 {
        return Vec::new();
    }
    let mut entries = Vec::new();
    let mut p = list;
    // SAFETY: each non-null `p` is an entry of the list getifaddrs returned.
    while let Some(ifa) = unsafe { p.as_ref() } {
        p = ifa.ifa_next;
        // SAFETY: a non-null `ifa_addr` points at a sockaddr while `list` lives.
        let Some(sa) = (unsafe { ifa.ifa_addr.as_ref() }) else {
            continue;
        };
        if ifa.ifa_name.is_null() || i32::from(sa.sa_family) != libc::AF_INET {
            continue;
        }
        // SAFETY: an AF_INET address and its netmask are sockaddr_in; a null netmask is skipped.
        let (Some(sin), Some(sinm)) = (
            unsafe { ifa.ifa_addr.cast::<libc::sockaddr_in>().as_ref() },
            unsafe { ifa.ifa_netmask.cast::<libc::sockaddr_in>().as_ref() },
        ) else {
            continue;
        };
        let (a, m) = (sin.sin_addr.s_addr.to_ne_bytes(), sinm.sin_addr.s_addr.to_ne_bytes());
        // SAFETY: `ifa_name` is non-null and NUL-terminated while the list lives.
        let name = unsafe { std::ffi::CStr::from_ptr(ifa.ifa_name) }.to_string_lossy().into_owned();
        entries.push((name, a, m));
    }
    // SAFETY: the list getifaddrs returned, freed once.
    unsafe { libc::freeifaddrs(list) };
    interface_networks(entries)
}

/// The network of each interface address, skipping Asagiri's own bridges and
/// loopback: a bridge Asagiri made earlier is its own business, and
/// 127.0.0.0/8 never overlaps the pool.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn interface_networks(entries: Vec<(String, [u8; 4], [u8; 4])>) -> Vec<HostNet> {
    entries
        .into_iter()
        .filter(|(name, a, _)| !name.starts_with("asagiri") && name != "lo" && a[0] != 127)
        .map(|(name, a, m)| HostNet::new(&name, a, u32::from_be_bytes(m)))
        .collect()
}

/// The host's own IPv6 routes, outside Asagiri's bridges, the default route
/// and link-local and multicast ones. Only a Linux host shares its routing
/// table with Asagiri.
#[cfg(target_os = "linux")]
fn host_routes6() -> Vec<([u8; 16], u8)> {
    let text = std::fs::read_to_string("/proc/net/ipv6_route").unwrap_or_default();
    text.lines()
        .filter_map(|l| {
            // dest prefix src srcprefix next-hop metric ref use flags iface, in hex
            let f: Vec<&str> = l.split_whitespace().collect();
            if f.len() < 10 || f[9].starts_with("asagiri") || f[9] == "lo" {
                return None;
            }
            let dest = u128::from_str_radix(f[0], 16).ok()?.to_be_bytes();
            let prefix = u8::from_str_radix(f[1], 16).ok()?;
            let special = dest[0] == 0xff || (dest[0] == 0xfe && dest[1] & 0xc0 == 0x80);
            (prefix != 0 && !special).then_some((dest, prefix))
        })
        .collect()
}

#[cfg(not(target_os = "linux"))]
fn host_routes6() -> Vec<([u8; 16], u8)> {
    Vec::new()
}

/// The routes in `/proc/net/route`'s text that put the host on a subnet, as
/// Docker reserves them since 23.0 (moby#42598): not one through a gateway
/// (OpenVPN's 0.0.0.0/1 and 128.0.0.0/1), an unreachable or prohibit one, or
/// one to 0.0.0.0 (the default route, a WireGuard 0.0.0.0/1). Full-tunnel
/// VPN routes can cover the whole address pool without putting those
/// addresses on the host's own links. Asagiri's own bridges' routes are left
/// out. A bridge with no carrier (Docker's docker0 with no containers) keeps
/// its route, marked linkdown: it is here too.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn on_link_routes(text: &str) -> Vec<HostNet> {
    const RTF_GATEWAY: u32 = 0x2;
    text.lines()
        .skip(1)
        .filter_map(|l| {
            let f: Vec<&str> = l.split_whitespace().collect();
            // A blackhole or unreachable route has no interface: "*".
            if f.len() < 8 || f[0].starts_with("asagiri") || f[0] == "*" || u32::from_str_radix(f[3], 16).ok()? & RTF_GATEWAY != 0 {
                return None;
            }
            // Little-endian hex, as the kernel prints them.
            let dest = u32::from_str_radix(f[1], 16).ok()?.swap_bytes();
            let mask = u32::from_str_radix(f[7], 16).ok()?.swap_bytes();
            (dest != 0 && mask != 0).then(|| HostNet::new(f[0], dest.to_be_bytes(), mask))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The kernel's networks are read again only after a change was queued
    /// on the watch, and once the queue is read, not again.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_queued_change_reads_the_networks_again() {
        let (watched, kernel) = std::os::unix::net::UnixDatagram::pair().unwrap();
        let watch = NetWatch(watched.into());
        assert!(!watch.changed(), "nothing queued");
        kernel.send(b"route").unwrap();
        kernel.send(b"address").unwrap();
        assert!(watch.changed(), "a queued message is a change");
        assert!(!watch.changed(), "the queue was emptied");
        // More than one batch, of any length: all of it is read out at once.
        for i in 0..NetWatch::BATCH * 2 + 3 {
            kernel.send(&vec![b'm'; 1 + (i % 7) * 37]).unwrap();
        }
        assert!(watch.changed(), "a long queue is a change");
        assert!(!watch.changed(), "the long queue was emptied");
        kernel.send(b"one more").unwrap();
        assert!(watch.changed(), "a message after a long queue");
        assert!(!watch.changed());
        // The real watch opens without privileges, and the cached answer is
        // the one a fresh read gives.
        assert!(NetWatch::open().is_some());
        assert_eq!(kernel_networks(), read_kernel_networks());
        assert_eq!(kernel_networks(), read_kernel_networks());
    }

    /// The watch hears about links as well as addresses and routes, as the
    /// kernel bound it: a link going down drops its on-link routes without
    /// a route deletion message.
    #[cfg(target_os = "linux")]
    #[test]
    fn the_watch_hears_link_changes() {
        use std::os::fd::AsRawFd;
        for group in [libc::RTMGRP_LINK, libc::RTMGRP_IPV4_IFADDR, libc::RTMGRP_IPV4_ROUTE] {
            assert_ne!(NetWatch::GROUPS & group as u32, 0, "group {group:#x}");
        }
        let watch = NetWatch::open().unwrap();
        // SAFETY: getsockname into a zeroed sockaddr_nl of its own length.
        let bound = unsafe {
            let mut sa: libc::sockaddr_nl = std::mem::zeroed();
            let mut len = std::mem::size_of::<libc::sockaddr_nl>() as libc::socklen_t;
            assert_eq!(libc::getsockname(watch.0.as_raw_fd(), (&raw mut sa).cast(), &mut len), 0);
            sa.nl_groups
        };
        assert_eq!(bound, NetWatch::GROUPS);
    }

    #[test]
    fn only_on_link_routes_reserve_subnets() {
        // As /proc/net/route prints them: an OpenVPN full tunnel (`def1`), a
        // WireGuard one with no gateway, unreachable 10.0.0.0/8, blackhole 172.16.0.0/12.
        let text = "Iface\tDestination\tGateway \tFlags\tRefCnt\tUse\tMetric\tMask\t\tMTU\tWindow\tIRTT\n\
            eth0\t00000000\t0101A8C0\t0003\t0\t0\t100\t00000000\t0\t0\t0\n\
            tun0\t00000000\t0100080A\t0003\t0\t0\t0\t00000080\t0\t0\t0\n\
            tun0\t00000080\t0100080A\t0003\t0\t0\t0\t00000080\t0\t0\t0\n\
            tun0\t0000080A\t00000000\t0001\t0\t0\t0\t00FFFFFF\t0\t0\t0\n\
            wg0\t00000000\t00000000\t0001\t0\t0\t0\t00000080\t0\t0\t0\n\
            *\t0000000A\t00000000\t0201\t0\t0\t0\t000000FF\t0\t0\t0\n\
            *\t000010AC\t00000000\t0001\t0\t0\t0\t0000F0FF\t0\t0\t0\n\
            eth0\t0001A8C0\t00000000\t0001\t0\t0\t100\t00FFFFFF\t0\t0\t0\n\
            asagiri1\t000012AC\t00000000\t0001\t0\t0\t0\t0000FFFF\t0\t0\t0\n";
        let host = on_link_routes(text);
        assert_eq!(host, [self::host("tun0", [10, 8, 0, 0], 24), self::host("eth0", [192, 168, 1, 0], 24)]);
        let routes = routes_of(&host);
        assert_eq!(pick(None, &[], false, &routes), Some(([172, 18, 0, 0], 16)));
        assert_eq!(pick(Some(([172, 16, 0, 0], 12)), &[], false, &routes), Some(([172, 17, 0, 0], 16)));
        assert_eq!(pick(Some(([192, 168, 0, 0], 16)), &[], false, &routes), Some(([192, 168, 2, 0], 24)));
    }

    fn net(ipam: Option<Ipam>) -> Network {
        let mut n = builtin("x", "bridge", "asagiri9", [10, 5, 0, 0], [10, 5, 0, 1]);
        n.name = "app".into();
        n.prefix = 24;
        if let Some(i) = ipam {
            n.user_subnet = true;
            n.ip_range = i.ip_range;
            n.aux = i.aux;
            if let Some(g) = i.gateway {
                n.gateway = g;
            }
        }
        n
    }

    #[test]
    fn a_mac_address_is_six_pairs_of_hex_digits() {
        assert_eq!(parse_mac("02:42:AC:11:00:0f"), Some([0x02, 0x42, 0xac, 0x11, 0x00, 0x0f]));
        for bad in ["02:42:ac:11:00:+2", "+f:+f:+f:+f:+f:+f", "02:42:ac:11:00", "02:42:ac:11:00:02:", "02:42:ac:11:00:2", "02:42:ac:11:00:0g"] {
            assert_eq!(parse_mac(bad), None, "{bad:?}");
        }
    }

    /// The prefix length is decimal digits only, as Go's net.ParseCIDR
    /// (Docker) reads it: a sign is invalid notation.
    #[test]
    fn a_signed_prefix_length_is_invalid_notation() {
        assert_eq!(parse_cidr("10.5.0.0/24", "subnet"), Ok(([10, 5, 0, 0], 24)));
        assert_eq!(parse_cidr("10.5.0.0/+24", "subnet"), Err("invalid subnet 10.5.0.0/+24: invalid CIDR block notation".to_owned()));
        assert_eq!(parse_cidr6("fd00:5::/+64", "subnet").unwrap_err(), "invalid subnet fd00:5::/+64: invalid CIDR block notation");
    }

    #[test]
    fn ipam_config_is_read_and_checked() {
        let v = serde_json::json!({"Driver": "default", "Config": [{"Subnet": "10.5.0.0/24", "Gateway": "10.5.0.254", "IPRange": "10.5.0.128/25", "AuxiliaryAddresses": {"router": "10.5.0.200"}}]});
        let i = parse_ipam(&v).unwrap().unwrap();
        assert_eq!((i.subnet, i.prefix, i.gateway, i.ip_range), ([10, 5, 0, 0], 24, Some([10, 5, 0, 254]), Some(([10, 5, 0, 128], 25))));
        assert_eq!(i.aux.get("router"), Some(&[10, 5, 0, 200]));
        // Compose without an ipam block, and the CLI without --subnet.
        assert_eq!(parse_ipam(&serde_json::json!({"Driver": "default", "Config": []})).unwrap(), None);
        assert_eq!(parse_ipam(&serde_json::Value::Null).unwrap(), None);

        let bad = |cfg: serde_json::Value| parse_ipam(&serde_json::json!({"Config": [cfg]})).unwrap_err();
        assert_eq!(bad(serde_json::json!({"Subnet": "10.5.0.1/24"})), "invalid subnet 10.5.0.1/24: it should be 10.5.0.0/24");
        assert!(bad(serde_json::json!({"Subnet": "nope"})).contains("invalid CIDR block notation"));
        assert!(bad(serde_json::json!({"Subnet": "10.5.0.0/24", "Gateway": "10.6.0.1"})).contains("does not contain"));
        assert!(bad(serde_json::json!({"Subnet": "10.5.0.0/24", "IPRange": "10.5.0.0/16"})).contains("ip-range"));
        assert!(bad(serde_json::json!({"Subnet": "10.5.0.0/24", "AuxiliaryAddresses": {"a": "10.9.0.1"}})).contains("auxiliary address a"));
        assert!(parse_ipam(&serde_json::json!({"Driver": "other"})).is_err());
        // A subnet too small for the arithmetic (a /0 could panic the size
        // shift; a /31 or /32 has no room for a gateway and a container) and
        // an ip-range outside the subnet are refused, as Docker does.
        assert_eq!(bad(serde_json::json!({"Subnet": "0.0.0.0/0"})), "invalid subnet 0.0.0.0/0: Asagiri supports prefixes from /8 to /30");
        assert_eq!(bad(serde_json::json!({"Subnet": "10.5.0.0/31"})), "invalid subnet 10.5.0.0/31: Asagiri supports prefixes from /8 to /30");
        assert_eq!(bad(serde_json::json!({"Subnet": "10.5.0.0/32"})), "invalid subnet 10.5.0.0/32: Asagiri supports prefixes from /8 to /30");
        assert!(bad(serde_json::json!({"Subnet": "10.5.0.0/24", "IPRange": "10.6.0.0/24"})).contains("parent subnet 10.5.0.0/24 does not contain ip-range"));
    }

    /// A /30, the smallest user subnet the request path takes, still creates
    /// and hands out its one container address; its `--ip-range` picks it.
    #[test]
    fn the_smallest_allowed_subnet_still_creates_and_allocates() {
        let (mut n, dir) = nets();
        let ipam = parse_ipam(&serde_json::json!({"Config": [{"Subnet": "10.6.0.0/30", "IPRange": "10.6.0.2/32"}]})).unwrap().unwrap();
        let net = n.create("tiny", Settings { ipam: Some(ipam), ..Default::default() }).unwrap();
        assert_eq!((net.subnet, net.prefix), ([10, 6, 0, 0], 30));
        assert!(net.check_static([10, 6, 0, 2]).is_ok());
        assert!(net.check_static([10, 6, 0, 0]).is_err());
        assert!(net.check_static([10, 6, 0, 3]).is_err());
        assert_eq!(n.allocate_avoiding("tiny", &[]), Some([10, 6, 0, 2]));
        assert_eq!(n.allocate_avoiding("tiny", &[]), None);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn refresh_default_bridge_moves_when_idle_and_skips_windows_vpn() {
        let (mut n, dir) = nets();
        // Idle bridge moves into the configured pool on sleep/wake restart.
        assert_eq!(n.refresh_default_bridge_with(Some(([10, 200, 0, 0], 16)), &[]), Some(([10, 200, 0, 0], 24)));
        assert_eq!(n.find("bridge").unwrap().subnet_str(), "10.200.0.0/24");
        assert_eq!(n.find("bridge").unwrap().gateway, [10, 200, 0, 1]);

        // Windows VPN arriving after startup moves an idle bridge off the colliding block.
        let win_vpn = [(u32::from_be_bytes([10, 200, 0, 0]), u32::MAX << 8)];
        assert_eq!(n.refresh_default_bridge_with(Some(([10, 200, 0, 0], 16)), &win_vpn), Some(([10, 200, 1, 0], 24)));
        assert_eq!(n.find("bridge").unwrap().subnet_str(), "10.200.1.0/24");

        // While a container is running on bridge, refresh leaves it untouched.
        let ip = n.allocate_avoiding("bridge", &[]).unwrap();
        assert_eq!(n.refresh_default_bridge_with(Some(([10, 210, 0, 0], 16)), &[]), None);
        assert_eq!(n.find("bridge").unwrap().subnet_str(), "10.200.1.0/24");

        // Once the container stops, refresh moves bridge into the new pool.
        n.release("bridge", ip);
        assert_eq!(n.refresh_default_bridge_with(Some(([10, 210, 0, 0], 16)), &[]), Some(([10, 210, 0, 0], 24)));
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Malformed or hand-edited `networks.json` records (prefixes at 0 or past
    /// /32 and /128, out-of-subnet `ip_range`s, or unaligned subnets near
    /// `u32::MAX` / `u128::MAX`) never panic shifts or wrap into bad addresses.
    #[test]
    fn malformed_saved_network_fields_do_not_panic_or_hand_out_bad_ips() {
        // mask6 for every byte: proofs/asagiri-network-in-subnet6.rs; in_subnet for
        // every prefix byte: proofs/asagiri-network-in-subnet.rs. These go through
        // the in_subnet6 front, which passes mask6 in.
        assert!(!in_subnet6([0xfd, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1], [0xfd, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0], 200));

        assert_eq!(mask4(200), u32::MAX);

        // IPv4: prefixes /31, /32, /33, /255 never underflow `size - 2` or panic shifts.
        for bad_prefix in [31u8, 32, 33, 255] {
            let mut n = net(Some(Ipam { subnet: [10, 5, 0, 0], prefix: 24, gateway: None, ip_range: None, aux: BTreeMap::new() }));
            n.prefix = bad_prefix;
            assert_eq!(n.allocate_avoiding(&[]), None, "prefix /{bad_prefix}");
            assert!(n.check_static([10, 5, 0, 0]).is_err(), "prefix /{bad_prefix}");
            assert!(n.check_static([10, 5, 0, 1]).is_err(), "prefix /{bad_prefix}");
        }

        // IPv4: /0 and unaligned subnet near `u32::MAX` never panic, wrap, or spin.
        let mut slash0 = net(Some(Ipam { subnet: [0, 0, 0, 0], prefix: 24, gateway: Some([0, 0, 0, 1]), ip_range: None, aux: BTreeMap::new() }));
        slash0.subnet = [0, 0, 0, 0];
        slash0.prefix = 0;
        assert_eq!(slash0.allocate_avoiding(&[]), Some([0, 0, 0, 2]));
        assert!(slash0.check_static([0, 0, 0, 0]).is_err());
        assert!(slash0.check_static([255, 255, 255, 255]).is_err());
        assert!(slash0.check_static([0, 0, 0, 2]).is_ok());

        let mut high4 = net(Some(Ipam { subnet: [10, 5, 0, 0], prefix: 24, gateway: None, ip_range: None, aux: BTreeMap::new() }));
        high4.subnet = [255, 255, 255, 253];
        high4.gateway = [255, 255, 255, 254];
        high4.prefix = 0;
        assert_eq!(high4.allocate_avoiding(&[]), Some([255, 255, 255, 255]));
        assert_eq!(high4.allocate_avoiding(&[]), None, "stops at u32::MAX without wrapping or spinning");

        // IPv4: `ip_range` below or above `subnet`, or with prefix > 32.
        for range in [([10, 4, 0, 0], 24), ([10, 6, 0, 0], 24)] {
            let mut n = net(Some(Ipam { subnet: [10, 5, 0, 0], prefix: 24, gateway: None, ip_range: Some(range), aux: BTreeMap::new() }));
            assert_eq!(n.allocate_avoiding(&[]), None, "{range:?}");
        }
        let mut bad_rp = net(Some(Ipam { subnet: [10, 5, 0, 0], prefix: 24, gateway: None, ip_range: Some(([10, 5, 0, 9], 200)), aux: BTreeMap::new() }));
        assert_eq!(bad_rp.allocate_avoiding(&[]), Some([10, 5, 0, 9]));
        assert_eq!(bad_rp.allocate_avoiding(&[]), None);

        // IPv6: `ip_range` outside `subnet` (below and above, including /0 and /200)
        // and unaligned `subnet` near `u128::MAX` (`base.checked_add(h)` guard).
        let mk_v6 = |subnet: [u8; 16], prefix: u8, gateway: [u8; 16], ip_range: Option<([u8; 16], u8)>| V6 {
            subnet,
            prefix,
            gateway,
            user_subnet: true,
            ip_range,
            aux: BTreeMap::new(),
            used: BTreeSet::new(),
        };
        let s5 = parse_ip6("fd00:5::").unwrap();
        let g5 = parse_ip6("fd00:5::1").unwrap();
        let s4 = parse_ip6("fd00:4::").unwrap();
        let s6 = parse_ip6("fd00:6::").unwrap();
        assert_eq!(mk_v6(s5, 128, g5, None).allocate_avoiding(&[]), None);
        assert_eq!(mk_v6(s5, 64, g5, Some((s4, 64))).allocate_avoiding(&[]), None);
        assert_eq!(mk_v6(s5, 0, g5, Some((s4, 64))).allocate_avoiding(&[]), None);
        assert_eq!(mk_v6(s5, 200, g5, Some((s4, 200))).allocate_avoiding(&[]), None);
        assert_eq!(mk_v6(s5, 64, g5, Some((s6, 64))).allocate_avoiding(&[]), None);

        let mut near_max = mk_v6((u128::MAX - 2).to_be_bytes(), 64, (u128::MAX - 1).to_be_bytes(), None);
        assert_eq!(near_max.allocate_avoiding(&[]), Some(u128::MAX.to_be_bytes()));
        assert_eq!(near_max.allocate_avoiding(&[]), None, "checked_add stops past u128::MAX");
        assert_eq!(mk_v6([0xff; 16], 64, [0; 16], None).allocate_avoiding(&[]), None);
    }

    #[test]
    fn ipv6_ipam_config_is_read_and_checked() {
        let v = serde_json::json!({"Config": [
            {"Subnet": "10.5.0.0/24"},
            {"Subnet": "fd00:5::/64", "Gateway": "fd00:5::fe", "IPRange": "fd00:5::100/120", "AuxiliaryAddresses": {"r": "fd00:5::200"}},
        ]});
        let (v4, v6) = parse_ipam_both(&v).unwrap();
        assert_eq!(v4.unwrap().subnet, [10, 5, 0, 0]);
        let v6 = v6.unwrap();
        assert_eq!((ip6_str(v6.subnet), v6.prefix), ("fd00:5::".to_owned(), 64));
        assert_eq!(v6.gateway.map(ip6_str).as_deref(), Some("fd00:5::fe"));
        assert_eq!(v6.ip_range.map(|(a, p)| (ip6_str(a), p)), Some(("fd00:5::100".to_owned(), 120)));
        assert_eq!(v6.aux.get("r").copied().map(ip6_str).as_deref(), Some("fd00:5::200"));
        // An IPv6 entry alone is fine (the IPv4 subnet comes from the pool).
        let (v4, v6) = parse_ipam_both(&serde_json::json!({"Config": [{"Subnet": "fc00:f853:ccd:e793::/64"}]})).unwrap();
        assert!(v4.is_none() && v6.is_some());

        let bad = |cfg: serde_json::Value| parse_ipam_both(&serde_json::json!({"Config": [cfg]})).unwrap_err();
        assert_eq!(bad(serde_json::json!({"Subnet": "fd00:5::1/64"})), "invalid subnet fd00:5::1/64: it should be fd00:5::/64");
        assert!(bad(serde_json::json!({"Subnet": "fd00:5::/64", "Gateway": "fd00:6::1"})).contains("does not contain"));
        assert!(bad(serde_json::json!({"Subnet": "fd00:5::/64", "Gateway": "10.0.0.1"})).contains("invalid address"));
        assert!(bad(serde_json::json!({"Subnet": "fd00:5::/127"})).contains("prefixes"));
        assert!(bad(serde_json::json!({"Subnet": "fd00:5::/64", "IPRange": "fd00:5::/48"})).contains("ip-range"));
        let two = serde_json::json!({"Config": [{"Subnet": "fd00:5::/64"}, {"Subnet": "fd00:6::/64"}]});
        assert!(parse_ipam_both(&two).unwrap_err().contains("one IPv6 subnet"));
    }

    fn nets() -> (Networks, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("asagiri-net-test-{}-{}", std::process::id(), now_ns()));
        std::fs::create_dir_all(&dir).unwrap();
        (Networks::load(&dir).unwrap(), dir)
    }

    #[test]
    fn a_macvlan_network_has_its_own_link_and_a_gateway_only_when_given_one() {
        let (mut n, dir) = nets();
        let macvlan = |options: serde_json::Value, ipam: Option<Ipam>| Settings { macvlan: true, options, ipam, ..Default::default() };
        let a = n.create("a", macvlan(serde_json::json!({}), None)).unwrap();
        assert_eq!((a.driver.as_str(), a.bridge.as_str(), a.gateway, a.macvlan_mode()), ("macvlan", "asagirim1", [0; 4], Some("bridge")));
        // The subnet's first address is a container's, as with Docker.
        assert_eq!(n.allocate_avoiding("a", &[]), Some((u32::from_be_bytes(a.subnet) + 1).to_be_bytes()));
        // A bridge network takes its name from the bridges' own numbers.
        let b = n.create("b", Settings::default()).unwrap();
        assert_eq!((b.driver.as_str(), b.bridge.as_str(), b.macvlan_mode()), ("bridge", "asagiri1", None));
        // A gateway that was asked for is kept, and kept from containers.
        let ipam = Ipam { subnet: [10, 5, 0, 0], prefix: 24, gateway: Some([10, 5, 0, 1]), ip_range: None, aux: BTreeMap::new() };
        let c = n.create("c", macvlan(serde_json::json!({"macvlan_mode": "private"}), Some(ipam))).unwrap();
        assert_eq!((c.bridge.as_str(), c.gateway, c.macvlan_mode()), ("asagirim2", [10, 5, 0, 1], Some("private")));
        assert_eq!(n.allocate_avoiding("c", &[]), Some([10, 5, 0, 2]));
        // IPv6 the same way.
        let six = n.create("six", Settings { macvlan: true, ..v6(None) }).unwrap();
        let v = six.v6.unwrap();
        assert_eq!(v.gateway, [0; 16]);
        assert_eq!(n.allocate6("six", None, &[]), Ok(Some((u128::from_be_bytes(v.subnet) + 1).to_be_bytes())));
        // The mode is checked in Docker's words; a parent is Asagiri's to refuse.
        assert_eq!(
            n.create("d", macvlan(serde_json::json!({"macvlan_mode": "bogus"}), None)).unwrap_err(),
            "requested macvlan mode 'bogus' is not valid, 'bridge' mode is the macvlan driver default"
        );
        assert!(n.create("e", macvlan(serde_json::json!({"parent": "eth0"}), None)).unwrap_err().contains("no parent interface"));
        assert!(n.create("e", macvlan(serde_json::json!({"parent": 5}), None)).unwrap_err().contains("not a string"));
        assert!(n.create("e", macvlan(serde_json::json!({"macvlan_mode": 7}), None)).unwrap_err().contains("not a string"));
        // On a bridge network they are options like any other.
        assert!(n.create("f", Settings { options: serde_json::json!({"macvlan_mode": "bogus", "parent": "eth0"}), ..Default::default() }).is_ok());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn an_ipvlan_network_has_its_own_link_its_mode_and_its_flag() {
        let (mut n, dir) = nets();
        let ipvlan = |options: serde_json::Value| Settings { ipvlan: true, options, ..Default::default() };
        let a = n.create("a", ipvlan(serde_json::json!({}))).unwrap();
        assert_eq!((a.driver.as_str(), a.bridge.as_str(), a.gateway, a.ipvlan(), a.macvlan_mode()), ("ipvlan", "asagirii1", [0; 4], Some(("l2", "bridge")), None));
        assert!(a.own_link());
        // The subnet's first address is a container's, as with Docker.
        assert_eq!(n.allocate_avoiding("a", &[]), Some((u32::from_be_bytes(a.subnet) + 1).to_be_bytes()));
        // Bridge and macvlan networks take their names from their own numbers.
        let b = n.create("b", Settings::default()).unwrap();
        assert_eq!((b.bridge.as_str(), b.ipvlan(), b.own_link()), ("asagiri1", None, false));
        let m = n.create("m", Settings { macvlan: true, ..Default::default() }).unwrap();
        assert_eq!((m.bridge.as_str(), m.ipvlan(), m.own_link()), ("asagirim1", None, true));
        let c = n.create("c", ipvlan(serde_json::json!({"ipvlan_mode": "l3", "ipvlan_flag": "private"}))).unwrap();
        assert_eq!((c.bridge.as_str(), c.ipvlan()), ("asagirii2", Some(("l3", "private"))));
        // A MAC address is refused on ipvlan alone.
        assert_eq!(c.check_mac("02:42:0a:05:00:09").unwrap_err(), "ipvlan interfaces do not support custom mac address assignment");
        assert!(c.check_mac("").is_ok() && b.check_mac("02:42:0a:05:00:09").is_ok() && m.check_mac("02:42:0a:05:00:09").is_ok());
        // IPv6 the same way.
        let six = n.create("six", Settings { ipvlan: true, ..v6(None) }).unwrap();
        assert_eq!(six.v6.unwrap().gateway, [0; 16]);
        // The mode and the flag are checked in Docker's words; a parent is Asagiri's to refuse.
        assert_eq!(
            n.create("d", ipvlan(serde_json::json!({"ipvlan_mode": "bogus"}))).unwrap_err(),
            "requested ipvlan mode 'bogus' is not valid, 'l2' mode is the ipvlan driver default"
        );
        assert_eq!(
            n.create("d", ipvlan(serde_json::json!({"ipvlan_flag": "bogus"}))).unwrap_err(),
            "requested ipvlan flag 'bogus' is not valid, 'bridge' is the ipvlan driver default"
        );
        assert!(n.create("e", ipvlan(serde_json::json!({"parent": "eth0"}))).unwrap_err().contains("Asagiri's ipvlan networks have no parent interface"));
        assert!(n.create("e", ipvlan(serde_json::json!({"ipvlan_mode": 7}))).unwrap_err().contains("not a string"));
        assert!(n.create("e", ipvlan(serde_json::json!({"ipvlan_flag": false}))).unwrap_err().contains("not a string"));
        // A macvlan network's options are not an ipvlan network's to check, nor the other way.
        assert!(n.create("f", ipvlan(serde_json::json!({"macvlan_mode": "bogus"}))).is_ok());
        assert!(n.create("g", Settings { macvlan: true, options: serde_json::json!({"ipvlan_mode": "bogus"}), ..Default::default() }).is_ok());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn ipv6_only_networks_need_ipv6_and_no_ipv4_subnet() {
        let dir = std::env::temp_dir().join(format!("asagiri-net6only-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut n = Networks::load(&dir).unwrap();
        let only = n.create("only6", Settings { no_ipv4: true, ..v6(None) }).unwrap();
        assert!(only.no_ipv4 && only.v6.is_some());
        assert!(n.create("neither", Settings { no_ipv4: true, ..Default::default() }).unwrap_err().contains("IPv4 or IPv6 must be enabled"));
        let ipam = parse_ipam(&serde_json::json!({"Config": [{"Subnet": "10.77.0.0/24"}]})).unwrap();
        assert!(n.create("both", Settings { no_ipv4: true, ipam, ..v6(None) }).unwrap_err().contains("IPv4 is disabled"));
        let _ = std::fs::remove_dir_all(dir);
    }

    /// A bridge name of the user's own is refused: Asagiri's firewall knows
    /// its bridges by their `asagiri` prefix. An empty one is Docker's unset;
    /// one kept by an older Asagiri is not shown in inspect.
    #[test]
    fn a_bridge_name_of_ones_own_is_refused_not_reported() {
        let (mut n, dir) = nets();
        let opts = |v: &str| Settings { options: serde_json::json!({BRIDGE_NAME_OPT: v, "com.docker.network.bridge.enable_ip_masquerade": "false"}), ..Default::default() };
        let e = n.create("isolated", opts("cp-isolated")).unwrap_err();
        assert!(e.starts_with("Asagiri does not support the network option com.docker.network.bridge.name (cp-isolated)"), "{e}");
        // Asagiri's clients and probes match on the older wording; it stays part of the message.
        assert!(e.contains("does not support com.docker.network.bridge.name"), "{e}");
        assert!(n.find("isolated").is_none(), "nothing made");
        let made = n.create("isolated", opts("")).unwrap();
        assert_eq!(made.options, serde_json::json!({"com.docker.network.bridge.enable_ip_masquerade": "false"}));
        let mut old = made.clone();
        old.options[BRIDGE_NAME_OPT] = "cp-isolated".into();
        assert_eq!(shown_options(&old), made.options);
        old.options[BRIDGE_NAME_OPT] = old.bridge.clone().into();
        assert_eq!(shown_options(&old)[BRIDGE_NAME_OPT], old.bridge.as_str(), "its own name is true");
        let _ = std::fs::remove_dir_all(dir);
    }

    fn v6(ipam6: Option<Ipam6>) -> Settings {
        Settings { labels: serde_json::json!({}), ipv6: true, ipam6, ..Default::default() }
    }

    #[test]
    fn ipv6_networks_get_a_ula_subnet_and_addresses() {
        let (mut n, dir) = nets();
        // The default bridge is IPv4-only, as Docker's.
        assert!(n.find("bridge").unwrap().v6.is_none());
        let a = n.create("a", v6(None)).unwrap();
        let b = n.create("b", v6(None)).unwrap();
        let (va, vb) = (a.v6.clone().unwrap(), b.v6.clone().unwrap());
        assert_eq!((va.subnet[0], va.prefix), (0xfd, 64));
        assert_eq!(va.subnet[..6], vb.subnet[..6], "one /48 per engine");
        assert!(!overlaps6((va.subnet, 64), (vb.subnet, 64)));
        assert_eq!(va.gateway, (u128::from_be_bytes(va.subnet) + 1).to_be_bytes());
        assert!(!va.user_subnet);
        // The same name gets the same subnet again.
        n.remove("a").unwrap();
        assert_eq!(n.create("a", v6(None)).unwrap().v6.unwrap().subnet, va.subnet);
        // Addresses: ::2 up, past the gateway; released ones come back.
        let first = n.allocate6("a", None, &[]).unwrap().unwrap();
        assert_eq!(ip6_str(first), ip6_str((u128::from_be_bytes(va.subnet) + 2).to_be_bytes()));
        assert!(n.remove("a").unwrap_err().contains("active endpoints"));
        n.release6("a", first);
        n.remove("a").unwrap();
        // IPv4-only networks hand out none, and refuse a fixed one.
        n.create("plain", Settings::default()).unwrap();
        assert_eq!(n.allocate6("plain", None, &[]), Ok(None));
        assert!(n.allocate6("plain", parse_ip6("fd00::5"), &[]).unwrap_err().contains("does not have IPv6 enabled"));
        // Persisted.
        let again = Networks::load(&dir).unwrap();
        assert_eq!(again.find("b").unwrap().v6.as_ref().unwrap().subnet, vb.subnet);
        assert!(again.find("plain").unwrap().v6.is_none());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn ipv6_subnets_and_fixed_addresses_follow_dockers_rules() {
        let (mut n, dir) = nets();
        let ipam = |s: &str| parse_ipam_both(&serde_json::json!({"Config": [{"Subnet": s}]})).unwrap().1;
        let k = n.create("kind", v6(ipam("fc00:f853:ccd:e793::/64"))).unwrap();
        let kv = k.v6.unwrap();
        assert_eq!(kv.subnet_str(), "fc00:f853:ccd:e793::/64");
        assert_eq!(ip6_str(kv.gateway), "fc00:f853:ccd:e793::1");
        assert!(n.create("again", v6(ipam("fc00:f853:ccd:e793::/80"))).unwrap_err().contains("Pool overlaps"));
        // A subnet without --ipv6 is ignored, not refused (#433).
        let no = n.create("no", Settings { ipam6: ipam("fd00:9::/64"), ..Default::default() }).unwrap();
        assert!(no.v6.is_none());
        // Fixed addresses: in the subnet, free, not the gateway.
        let want = parse_ip6("fc00:f853:ccd:e793::10");
        assert_eq!(n.allocate6("kind", want, &[]), Ok(want));
        assert!(n.allocate6("kind", want, &[]).unwrap_err().starts_with("Address already in use"));
        assert!(n.allocate6("kind", parse_ip6("fc00:f853:ccd:e793::1"), &[]).unwrap_err().starts_with("Address already in use"));
        assert!(n.allocate6("kind", parse_ip6("fd00:1::5"), &[]).unwrap_err().contains("no configured subnet"));
        // Automatic ones pass over addresses other containers asked for.
        let skip = parse_ip6("fc00:f853:ccd:e793::2").unwrap();
        assert_eq!(n.allocate6("kind", None, &[skip]).unwrap().map(ip6_str).as_deref(), Some("fc00:f853:ccd:e793::3"));
        // A pool subnet takes fixed addresses too, as Docker 29 does (moby#51569).
        n.create("pool", v6(None)).unwrap();
        let pv = n.find("pool").unwrap().v6.clone().unwrap();
        let inside = (u128::from_be_bytes(pv.subnet) + 9).to_be_bytes();
        assert_eq!(n.allocate6("pool", Some(inside), &[]), Ok(Some(inside)));
        assert!(n.allocate6("pool", parse_ip6("fd00:dead::9"), &[]).unwrap_err().contains("no configured subnet"));
        // A range: only from there.
        let r = parse_ipam_both(&serde_json::json!({"Config": [{"Subnet": "fd00:7::/64", "IPRange": "fd00:7::40/126"}]})).unwrap().1;
        n.create("ranged", v6(r)).unwrap();
        let got: Vec<String> = (0..4).filter_map(|_| n.allocate6("ranged", None, &[]).unwrap()).map(ip6_str).collect();
        assert_eq!(got, ["fd00:7::40", "fd00:7::41", "fd00:7::42", "fd00:7::43"]);
        assert!(n.allocate6("ranged", None, &[]).unwrap_err().contains("no free IPv6 address"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn ipv6_ipam_subnet_is_ignored_when_ipv6_disabled() {
        let (mut n, dir) = nets();
        // 1. mailcow-dockerized shape: EnableIPv6=false with IPv4 + IPv6 subnets.
        let (ipam, ipam6) = parse_ipam_both(&serde_json::json!({
            "Driver": "default",
            "Config": [
                {"Subnet": "172.22.1.0/24"},
                {"Subnet": "fd4d:6169:6c63:6f77::/64"},
            ]
        }))
        .unwrap();
        let mailcow = n.create("mailcow", Settings { ipam, ipam6, ipv6: false, ..Default::default() }).unwrap();
        assert_eq!(mailcow.subnet_str(), "172.22.1.0/24");
        assert_eq!(ip_str(mailcow.gateway), "172.22.1.1");
        assert!(mailcow.user_subnet);
        assert!(mailcow.v6.is_none());

        // 2. EnableIPv6=false with ONLY an IPv6 subnet: auto-allocates IPv4 from pool.
        let (ipam, ipam6) = parse_ipam_both(&serde_json::json!({
            "Config": [{"Subnet": "fd4d:6169:6c63:6f77::/64"}]
        }))
        .unwrap();
        assert!(ipam.is_none() && ipam6.is_some());
        let auto = n.create("v6only-config-off", Settings { ipam, ipam6, ipv6: false, ..Default::default() }).unwrap();
        assert!(auto.v6.is_none());
        assert!(!auto.user_subnet);
        assert_ne!(auto.subnet, [0; 4]);
        assert!(auto.contains(auto.gateway));
        assert!(!overlaps((auto.subnet, auto.prefix), (mailcow.subnet, mailcow.prefix)));

        // 3. Malformed IPv6/non-IP subnet strings are still rejected as invalid CIDRs.
        for cfg in [
            serde_json::json!({"Config": [{"Subnet": "fd4d::not-a-cidr"}]}),
            serde_json::json!({"Config": [{"Subnet": "172.22.1.0/24"}, {"Subnet": "fd4d::not-a-cidr"}]}),
            serde_json::json!({"Config": [{"Subnet": "not-an-ip/64"}]}),
            serde_json::json!({"Config": [{"Subnet": "172.22.1.0/24"}, {"Subnet": "not-an-ip/64"}]}),
        ] {
            let err = parse_ipam_both(&cfg).unwrap_err();
            assert!(err.contains("invalid CIDR block notation"), "{cfg} -> {err}");
        }

        // 4. EnableIPv6=true with the same IPv6 subnet still works (was not claimed above).
        let (ipam, ipam6) = parse_ipam_both(&serde_json::json!({
            "Config": [
                {"Subnet": "172.22.2.0/24"},
                {"Subnet": "fd4d:6169:6c63:6f77::/64"},
            ]
        }))
        .unwrap();
        let enabled = n.create("mailcow-v6", Settings { ipam, ipam6, ipv6: true, ..Default::default() }).unwrap();
        assert_eq!(enabled.subnet_str(), "172.22.2.0/24");
        let kv = enabled.v6.unwrap();
        assert_eq!(kv.subnet_str(), "fd4d:6169:6c63:6f77::/64");
        assert_eq!(ip6_str(kv.gateway), "fd4d:6169:6c63:6f77::1");
        let _ = std::fs::remove_dir_all(dir);
    }

    fn host(dev: &str, addr: [u8; 4], prefix: u8) -> HostNet {
        HostNet::new(dev, addr, mask4(prefix))
    }

    #[test]
    fn default_bridge_skips_a_subnet_an_interface_address_uses() {
        // docker0 with 172.17.0.1/16 and no carrier, as in #489: its route
        // is linkdown, but the address is still configured.
        let host = interface_networks(vec![
            ("docker0".into(), [172, 17, 0, 1], [255, 255, 0, 0]),
            ("lo".into(), [127, 0, 0, 1], [255, 0, 0, 0]),
            ("lo".into(), [10, 255, 255, 254], [255, 255, 255, 255]),
            ("asagiri0".into(), [172, 18, 0, 1], [255, 255, 0, 0]),
        ]);
        assert_eq!(host, [self::host("docker0", [172, 17, 0, 0], 16)]);
        assert_eq!(default_bridge_subnet(&[], &host).unwrap(), ([172, 18, 0, 0], 16));
        // Nothing on the host: 172.17.0.0/16, as Docker uses.
        assert_eq!(default_bridge_subnet(&[], &[]).unwrap(), ([172, 17, 0, 0], 16));
    }

    /// This machine's own interface list, read through getifaddrs: every
    /// entry is an IPv4 network named for its interface, never loopback or
    /// an Asagiri bridge.
    #[cfg(target_os = "linux")]
    #[test]
    fn host_addrs_reads_this_machines_ipv4_interfaces() {
        for h in host_addrs() {
            assert!(!h.dev.is_empty() && h.dev != "lo" && !h.dev.starts_with("asagiri"), "{}", h.dev);
            assert_ne!(h.addr[0], 127, "{}", h.dev);
            assert_eq!(h.net, u32::from_be_bytes(h.addr) & h.mask, "{}", h.dev);
            assert!(!h.saved, "{}", h.dev);
        }
    }

    /// Docker's store as bbolt keeps it: each bridge network's settings a
    /// JSON object among binary pages, stale copies included.
    #[test]
    fn dockers_saved_bridges_are_read_from_its_store() {
        let cfg = |addr: &str, name: &str| format!(r#"{{"AddressIPv4":"{addr}","BridgeIfaceCreator":1,"BridgeName":"{name}","DefaultBridge":false}}"#);
        let mut store = vec![0u8, 1, 2, 0xff];
        for (a, n) in [("172.17.0.1/16", "docker0"), ("172.18.0.1/16", "br-0123456789ab"), ("172.17.0.1/16", "docker0"), ("nonsense", "x")] {
            store.extend(cfg(a, n).bytes());
            store.extend([0u8; 7]);
        }
        store.extend(br#"{"AddressIPv4":"10.5.0.1/24"}"#);
        let saved = docker_bridges(&store);
        let want = |dev: &str, a: [u8; 4], p: u8| HostNet { saved: true, ..host(dev, a, p) };
        assert_eq!(saved, [want("docker0", [172, 17, 0, 0], 16), want("br-0123456789ab", [172, 18, 0, 0], 16), want("a Docker bridge", [10, 5, 0, 0], 24)]);
        assert!(docker_bridges(b"").is_empty() && docker_bridges(br#""AddressIPv4":"172.17"#).is_empty());
        // The default bridge keeps clear of them, as of a live docker0.
        assert_eq!(default_bridge_subnet(&[], &saved).unwrap(), ([172, 19, 0, 0], 16));
    }

    /// Docker stopped with docker0 and a network saved: a pool network on
    /// one moves before Docker takes it back, but a subnet the user gave
    /// is not refused for what is not on the host yet.
    #[test]
    fn a_subnet_docker_will_take_back_moves_but_is_not_refused() {
        let (mut n, dir) = nets();
        let pool = n.create("pool", Settings::default()).unwrap();
        let ipam = parse_ipam(&serde_json::json!({"Config": [{"Subnet": "172.30.0.0/16"}]})).unwrap();
        n.create("mine", Settings { ipam, ..Default::default() }).unwrap();
        let saved = |a: [u8; 4]| HostNet { saved: true, ..host("br-0123456789ab", a, 16) };
        n.settle_with("mine", &[saved([172, 30, 0, 1])]).unwrap();
        assert_eq!(n.find("mine").unwrap().subnet_str(), "172.30.0.0/16");
        n.settle_with("pool", &[saved(pool.gateway)]).unwrap();
        assert_ne!(n.find("pool").unwrap().subnet, pool.subnet);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn default_bridge_errors_when_the_pool_is_full() {
        // Every candidate blocked: 172.17-31 by one /12 route, the 10.89
        // /24s by one /16. No silent fallback to 172.17.0.0/16 (#489).
        let host = [host("eth1", [172, 16, 0, 0], 12), host("eth2", [10, 89, 0, 0], 16)];
        assert!(default_bridge_subnet(&[], &host).is_err());
    }

    /// Docker started after the default bridge was chosen (while Asagiri was
    /// stopped, or before its first container) and its docker0 holds
    /// 172.17.0.0/16 now: the default bridge moves before its first
    /// container, and stays while containers are on it (#489).
    #[test]
    fn the_default_bridge_moves_off_a_subnet_the_host_took() {
        // Subnets as this machine's routes left them at load: compared,
        // not assumed (a Linux test host may have Docker's networks).
        let (mut n, dir) = nets();
        let was = n.find("bridge").unwrap().clone();
        let docker0 = [host("docker0", was.gateway, was.prefix)];
        n.settle_with("bridge", &docker0).unwrap();
        let b = n.find("bridge").unwrap().clone();
        assert!(!overlaps((b.subnet, b.prefix), (was.subnet, was.prefix)), "{} moved off {}", b.subnet_str(), was.subnet_str());
        assert_eq!(b.gateway, [b.subnet[0], b.subnet[1], b.subnet[2], 1]);
        let ip = n.allocate_avoiding("bridge", &[]).unwrap();
        assert!(b.contains(ip) && ip != b.gateway, "containers get addresses in the new subnet");
        // With a container on it, its bridge (and route) came first: kept.
        n.settle_with("default", &[host("docker0", b.gateway, b.prefix)]).unwrap();
        assert_eq!(n.find("bridge").unwrap().subnet, b.subnet);
        // Not saved: chosen afresh at each start, as Docker's.
        assert!(!std::fs::read_to_string(dir.join("networks.json")).unwrap_or_default().contains("asagiri0"));
        let _ = std::fs::remove_dir_all(dir);
    }

    /// A network made without --subnet moves off a subnet the host took
    /// since, and the move is saved; one with a --subnet the user gave is
    /// kept, as Docker keeps it, unless the host's network takes its
    /// gateway's part: then its containers are refused, saying why.
    #[test]
    fn saved_networks_move_or_refuse_when_the_host_took_their_subnet() {
        let (mut n, dir) = nets();
        let pool = n.create("pool", Settings::default()).unwrap();
        let ipam = parse_ipam(&serde_json::json!({"Config": [{"Subnet": "172.30.0.0/16"}]})).unwrap();
        n.create("mine", Settings { ipam, ..Default::default() }).unwrap();
        let br = host("br-0123456789ab", pool.gateway, pool.prefix);
        n.settle_with("pool", std::slice::from_ref(&br)).unwrap();
        let moved = n.find("pool").unwrap().clone();
        assert!(!br.overlaps(moved.subnet, moved.prefix) && moved.subnet != [172, 17, 0, 0], "{}", moved.subnet_str());
        assert!(!overlaps((moved.subnet, moved.prefix), (n.find("bridge").unwrap().subnet, 16)) && !overlaps((moved.subnet, moved.prefix), ([172, 30, 0, 0], 16)));
        // Saved as it is (a load would check it against this machine again).
        let on_disk: Vec<Network> = serde_json::from_slice(&std::fs::read(dir.join("networks.json")).unwrap()).unwrap();
        assert_eq!(on_disk.iter().find(|n| n.name == "pool").map(|n| n.subnet), Some(moved.subnet), "saved");
        // The user's subnet: an equal one on the host takes the gateway.
        let e = n.settle_with("mine", &[host("br-feedfacecafe", [172, 30, 0, 1], 16)]).unwrap_err();
        assert!(e.starts_with("network mine's subnet 172.30.0.0/16 is also on this host's interface br-feedfacecafe (172.30.0.0/16)"), "{e}");
        assert!(e.contains("another --subnet"), "{e}");
        assert_eq!(n.find("mine").unwrap().subnet_str(), "172.30.0.0/16", "never moved");
        // A part of it away from the gateway, or a host network around it,
        // leaves it working: kept, as is a pool network inside a wider one.
        n.settle_with("mine", &[host("eth1", [172, 30, 9, 1], 24)]).unwrap();
        let wide = [host("eth1", [moved.subnet[0], 0, 0, 0], 8)];
        n.settle_with("mine", &wide).unwrap();
        n.settle_with("pool", &wide).unwrap();
        assert_eq!((n.find("mine").unwrap().subnet_str(), n.find("pool").unwrap().subnet), ("172.30.0.0/16".to_owned(), moved.subnet));
        // Nowhere to move to and the gateway taken: refused, not clashing.
        let full = [host("eth1", moved.gateway, moved.prefix), host("eth2", [172, 16, 0, 0], 12), host("eth3", [10, 89, 0, 0], 16)];
        let e = n.settle_with("pool", &full).unwrap_err();
        assert!(e.contains(&format!("could not reach their gateway {}", ip_str(moved.gateway))), "{e}");
        // host and none have no subnet.
        n.settle_with("host", &full).unwrap();
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn overlapping_subnets_are_found() {
        assert!(overlaps(([172, 18, 0, 0], 16), ([172, 18, 5, 0], 24)));
        assert!(overlaps(([172, 18, 5, 0], 24), ([172, 18, 0, 0], 16)));
        assert!(!overlaps(([172, 18, 0, 0], 16), ([172, 19, 0, 0], 16)));
        // A user's 172.18.0.0/24 keeps the automatic choice off 172.18.0.0/16.
        let free = free_subnet(&[([172, 17, 0, 0], 16), ([172, 18, 0, 0], 24)], false).unwrap();
        assert!(!overlaps(free, ([172, 18, 0, 0], 24)) && !overlaps(free, ([172, 17, 0, 0], 16)));
    }

    #[test]
    fn the_default_pool_hands_out_dockers_subnets() {
        assert_eq!(pick(None, &[], true, &[]), Some(([172, 17, 0, 0], 16)));
        assert_eq!(pick(None, &[], false, &[]), Some(([172, 18, 0, 0], 16)));
        let bridge = [([172, 17, 0, 0], 16u8), ([172, 18, 0, 0], 16)];
        assert_eq!(pick(None, &bridge, false, &[]), Some(([172, 19, 0, 0], 16)));
        // A routed 172.19.0.0/16 is skipped; once 172.18–31 are gone, 10.89.N.0/24.
        assert_eq!(pick(None, &bridge, false, &[(u32::from_be_bytes([172, 19, 0, 0]), u32::MAX << 16)]), Some(([172, 20, 0, 0], 16)));
        let all: Vec<([u8; 4], u8)> = (17..=31u8).map(|b| ([172, b, 0, 0], 16)).collect();
        assert_eq!(pick(None, &all, false, &[]), Some(([10, 89, 0, 0], 24)));
        // The bridge falls back the same way when 172.17 is taken.
        assert_eq!(pick(None, &all[..1], true, &[]), Some(([172, 18, 0, 0], 16)));
    }

    #[test]
    fn a_pool_of_its_own_hands_out_its_blocks() {
        // A /12 gives /16s: the bridge the first, networks the next.
        let p12 = Some(([10, 96, 0, 0], 12u8));
        assert_eq!(pick(p12, &[], true, &[]), Some(([10, 96, 0, 0], 16)));
        assert_eq!(pick(p12, &[([10, 96, 0, 0], 16)], false, &[]), Some(([10, 97, 0, 0], 16)));
        // Before the bridge has moved (172.17, until the next start), the
        // pool's first block stays free for it.
        assert_eq!(pick(p12, &[([172, 17, 0, 0], 16)], false, &[]), Some(([10, 97, 0, 0], 16)));
        // A /16 gives /24s.
        let p16 = Some(([10, 200, 0, 0], 16u8));
        assert_eq!(pick(p16, &[], true, &[]), Some(([10, 200, 0, 0], 24)));
        assert_eq!(pick(p16, &[([10, 200, 0, 0], 24)], false, &[]), Some(([10, 200, 1, 0], 24)));
        // A /20 gives sixteen /24s.
        let p20 = Some(([192, 168, 16, 0], 20u8));
        assert_eq!(pick(p20, &[([192, 168, 16, 0], 24)], false, &[]), Some(([192, 168, 17, 0], 24)));
        let most: Vec<([u8; 4], u8)> = (16..31u8).map(|c| ([192, 168, c, 0], 24)).collect();
        assert_eq!(pick(p20, &most, false, &[]), Some(([192, 168, 31, 0], 24)));
    }

    #[test]
    fn a_pool_skips_taken_routed_and_user_subnets() {
        let p16 = Some(([10, 200, 0, 0], 16u8));
        // A user's --subnet inside the pool, and a VPN's route.
        let taken = [([10, 200, 0, 0], 24u8), ([10, 200, 1, 128], 25)];
        let vpn = [(u32::from_be_bytes([10, 200, 2, 0]), u32::MAX << 8)];
        assert_eq!(pick(p16, &taken, false, &vpn), Some(([10, 200, 3, 0], 24)));
        // A route over the whole pool leaves nothing.
        assert_eq!(pick(p16, &[], false, &[(u32::from_be_bytes([10, 0, 0, 0]), u32::MAX << 24)]), None);
        // A pool inside a host route that covers it.
        assert_eq!(pick(Some(([10, 200, 0, 0], 20)), &[], false, &[(u32::from_be_bytes([10, 0, 0, 0]), u32::MAX << 24)]), None);
    }

    #[test]
    fn a_full_pool_has_no_subnet_left() {
        let p15 = Some(([10, 200, 0, 0], 15u8));
        let both = [([10, 200, 0, 0], 16u8), ([10, 201, 0, 0], 16)];
        assert_eq!(pick(p15, &both[..1], false, &[]), Some(([10, 201, 0, 0], 16)));
        assert_eq!(pick(p15, &both, false, &[]), None);
        assert_eq!(pick(p15, &both, true, &[]), None);
        // A /24 pool is one network: the bridge's, or another's if the
        // bridge is elsewhere.
        let p24 = Some(([192, 168, 5, 0], 24u8));
        assert_eq!(pick(p24, &[], false, &[]), Some(([192, 168, 5, 0], 24)));
        assert_eq!(pick(p24, &[([192, 168, 5, 0], 24)], false, &[]), None);
    }

    #[test]
    fn addresses_come_from_the_range_and_skip_reserved_ones() {
        let mut aux = BTreeMap::new();
        aux.insert("r".to_owned(), [10, 5, 0, 129]);
        let mut n = net(Some(Ipam { subnet: [10, 5, 0, 0], prefix: 24, gateway: Some([10, 5, 0, 128]), ip_range: Some(([10, 5, 0, 128], 30)), aux }));
        // .128 is the gateway, .129 auxiliary: .130 and .131 are left.
        assert_eq!(n.allocate_avoiding(&[]), Some([10, 5, 0, 130]));
        assert_eq!(n.allocate_avoiding(&[]), Some([10, 5, 0, 131]));
        assert_eq!(n.allocate_avoiding(&[]), None);
        n.release([10, 5, 0, 130]);
        assert_eq!(n.allocate_avoiding(&[[10, 5, 0, 130]]), None);
        // Without a range: from .1 up, past the gateway.
        let mut d = net(None);
        assert_eq!(d.allocate_avoiding(&[]), Some([10, 5, 0, 2]));
        d.release([10, 5, 0, 2]);
        let mut g = net(Some(Ipam { subnet: [10, 5, 0, 0], prefix: 24, gateway: Some([10, 5, 0, 254]), ip_range: None, aux: BTreeMap::new() }));
        assert_eq!(g.allocate_avoiding(&[]), Some([10, 5, 0, 1]));
    }

    #[test]
    fn ordered_host_merge_preserves_both_streams_and_duplicates() {
        for (occupied, excluded, expected) in [
            (&[][..], &[][..], &[][..]),
            (&[][..], &[2, 4][..], &[2, 4][..]),
            (&[1, 6][..], &[][..], &[1, 6][..]),
            (&[1, 2, 2, 5][..], &[0, 2, 4, 6][..], &[0, 1, 2, 2, 2, 4, 5, 6][..]),
        ] {
            assert!(merged_hosts(occupied.iter().copied(), excluded.iter().copied()).eq(expected.iter().copied()));
        }
        // The search must stop reading the iterator once it finds the gap.
        let mut visits = 0;
        let occupied = merged_hosts([1, 9].into_iter(), [2, u128::MAX].into_iter()).inspect(|_| visits += 1);
        assert_eq!(super::super::address_gap::first_gap(occupied, 1, u128::MAX), Some(3));
        assert_eq!(visits, 3, "the search read beyond the first gap");
    }

    #[test]
    fn dense_ipv4_and_ipv6_allocations_match_membership_search() {
        // Deterministic combinations exercise both the short search and
        // the ordered merge, including reserved, foreign and reused IPs.
        for seed in 0..128u32 {
            let mut n = net(Some(Ipam { subnet: [10, 5, 0, 0], prefix: 24, gateway: Some([10, 5, 0, 1]), ip_range: None, aux: BTreeMap::new() }));
            let base = u32::from_be_bytes(n.subnet);
            n.used.extend(2..80 + seed);
            n.used.extend((82 + seed..250).step_by(3));
            n.aux.insert("reserved".into(), (base + 80 + seed).to_be_bytes());
            let avoid = [(base + 81 + seed).to_be_bytes(), [10, 6, 0, 1], [0; 4]];
            let expected = (1..=254u32).map(|h| (base + h).to_be_bytes())
                .find(|ip| !n.used.contains(&(u32::from_be_bytes(*ip) - base)) && !n.reserved(*ip) && !avoid.contains(ip));
            let allocated = n.allocate_avoiding(&avoid);
            assert_eq!(allocated, expected);
            if let Some(ip) = allocated { n.release(ip); assert_eq!(n.allocate_avoiding(&avoid), Some(ip)); }
            n.release((base + 37).to_be_bytes());
            assert_eq!(n.allocate_avoiding(&avoid), Some((base + 37).to_be_bytes()));

            let base6 = u128::MAX - 255;
            let mut six = V6 {
                subnet: base6.to_be_bytes(), prefix: 120, gateway: (base6 + 1).to_be_bytes(),
                user_subnet: true, ip_range: None, aux: BTreeMap::new(),
                used: (2..80 + seed as u128).collect(),
            };
            six.aux.insert("reserved".into(), (base6 + 80 + seed as u128).to_be_bytes());
            let avoid6 = [(base6 + 81 + seed as u128).to_be_bytes(), [0; 16]];
            let expected6 = (1..=255u128).map(|h| (base6 + h).to_be_bytes())
                .find(|ip| !six.used.contains(&(u128::from_be_bytes(*ip) - base6)) && !six.reserved(*ip) && !avoid6.contains(ip));
            let allocated6 = six.allocate_avoiding(&avoid6);
            assert_eq!(allocated6, expected6);
            if let Some(ip) = allocated6 { six.release(ip); assert_eq!(six.allocate_avoiding(&avoid6), Some(ip)); }
            six.release((base6 + 37).to_be_bytes());
            assert_eq!(six.allocate_avoiding(&avoid6), Some((base6 + 37).to_be_bytes()));
        }
    }

    #[test]
    fn dense_ranges_exhaust_and_reuse_their_last_address() {
        let mut n = net(Some(Ipam { subnet: [10, 5, 0, 0], prefix: 24, gateway: Some([10, 5, 0, 1]), ip_range: Some(([10, 5, 0, 128], 25)), aux: BTreeMap::new() }));
        let base = u32::from_be_bytes(n.subnet);
        n.used.extend(1..254);
        assert_eq!(n.allocate_avoiding(&[]), Some([10, 5, 0, 254]));
        assert_eq!(n.allocate_avoiding(&[]), None);
        n.release((base + 3).to_be_bytes());
        assert_eq!(n.allocate_avoiding(&[]), None, "a released host outside --ip-range stays outside");
        n.release([10, 5, 0, 200]);
        assert_eq!(n.allocate_avoiding(&[]), Some([10, 5, 0, 200]));
        let base6 = u128::MAX - 255;
        let mut six = V6 {
            subnet: base6.to_be_bytes(), prefix: 120, gateway: (base6 + 1).to_be_bytes(),
            user_subnet: true, ip_range: Some(((base6 + 128).to_be_bytes(), 121)),
            aux: BTreeMap::new(), used: (1..255).collect(),
        };
        assert_eq!(six.allocate_avoiding(&[]), Some(u128::MAX.to_be_bytes()), "IPv6 has no broadcast address");
        assert_eq!(six.allocate_avoiding(&[]), None);
        six.release((base6 + 3).to_be_bytes());
        assert_eq!(six.allocate_avoiding(&[]), None);
        six.release(u128::MAX.to_be_bytes());
        assert_eq!(six.allocate_avoiding(&[u128::MAX.to_be_bytes()]), None);
        assert_eq!(six.allocate_avoiding(&[]), Some(u128::MAX.to_be_bytes()));
    }

    #[test]
    fn static_addresses_follow_dockers_rules() {
        let mut n = net(Some(Ipam { subnet: [10, 5, 0, 0], prefix: 24, gateway: None, ip_range: Some(([10, 5, 0, 128], 25)), aux: BTreeMap::new() }));
        // Outside the range but inside the subnet is fine, as with Docker.
        assert_eq!(n.reserve([10, 5, 0, 10]), Ok(()));
        assert!(n.reserve([10, 5, 0, 10]).unwrap_err().starts_with("Address already in use"));
        assert!(n.reserve([10, 5, 0, 1]).unwrap_err().starts_with("Address already in use"));
        assert!(n.check_static([10, 6, 0, 10]).unwrap_err().contains("no configured subnet"));
        assert!(n.check_static([10, 5, 0, 255]).is_err());
        n.release([10, 5, 0, 10]);
        assert_eq!(n.reserve([10, 5, 0, 10]), Ok(()));
        assert!(net(None).check_static([10, 5, 0, 10]).unwrap_err().contains("user configured subnets"));
        let mut b = net(None);
        b.name = "bridge".into();
        assert!(b.check_static([10, 5, 0, 10]).unwrap_err().contains("user defined networks only"));
    }

    #[test]
    fn the_mtu_option_is_checked_as_docker_does() {
        let mtu = |v: &str, ipv6| mtu_option(&serde_json::json!({ MTU_OPTION: v }), ipv6);
        assert_eq!(mtu_option(&serde_json::json!({}), false), Ok(None));
        assert_eq!(mtu_option(&serde_json::Value::Null, false), Ok(None));
        assert_eq!(mtu("1400", false), Ok(Some(1400)));
        assert_eq!(mtu("+1400", false), Ok(Some(1400)));
        // 0 leaves the default, and the limits are the bridge's own.
        assert_eq!(mtu("0", true), Ok(None));
        assert_eq!(mtu("68", false), Ok(Some(68)));
        assert_eq!(mtu("65535", false), Ok(Some(65535)));
        assert!(mtu("67", false).is_err());
        assert!(mtu("65536", false).is_err());
        assert_eq!(mtu("-5", false).unwrap_err(), "invalid MTU number: -5");
        assert_eq!(mtu("abc", false).unwrap_err(), "failed to parse com.docker.network.driver.mtu value: abc (strconv.Atoi: parsing \"abc\": invalid syntax)");
        assert_eq!(mtu("99999999999999999999", false).unwrap_err(), "failed to parse com.docker.network.driver.mtu value: 99999999999999999999 (strconv.Atoi: parsing \"99999999999999999999\": value out of range)");
        assert!(mtu("-99999999999999999999", false).unwrap_err().ends_with("value out of range)"));
        assert!(mtu("9223372036854775807", false).unwrap_err().starts_with("invalid MTU number"));
        assert!(mtu(" 1400", false).is_err());
        assert!(mtu("", false).is_err());
        // IPv6 needs 1280.
        assert_eq!(mtu("1280", true), Ok(Some(1280)));
        assert!(mtu("1279", true).is_err());
        assert_eq!(mtu("1279", false), Ok(Some(1279)));
        // A network refuses a bad one and keeps a good one for the agent.
        let (mut nets, dir) = nets();
        let options = |v: &str| Settings { options: serde_json::json!({ MTU_OPTION: v }), ..Settings::default() };
        assert!(nets.create("bad", options("abc")).unwrap_err().contains(MTU_OPTION));
        assert!(nets.find("bad").is_none());
        assert_eq!(nets.create("small", options("1400")).unwrap().mtu(), Some(1400));
        assert_eq!(nets.create("plain", Settings::default()).unwrap().mtu(), None);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn the_icc_option_is_read_as_docker_does() {
        let icc = |v: &str| icc_option(&serde_json::json!({ ICC_OPTION: v }));
        assert_eq!(icc_option(&serde_json::json!({})), Ok(true));
        assert_eq!(icc_option(&serde_json::Value::Null), Ok(true));
        for on in ["1", "t", "T", "true", "TRUE", "True"] {
            assert_eq!(icc(on), Ok(true), "{on}");
        }
        for off in ["0", "f", "F", "false", "FALSE", "False"] {
            assert_eq!(icc(off), Ok(false), "{off}");
        }
        assert_eq!(icc("maybe").unwrap_err(), "failed to parse com.docker.network.bridge.enable_icc value: maybe (strconv.ParseBool: parsing \"maybe\": invalid syntax)");
        for bad in ["", "no", "tRUE", " true"] {
            assert!(icc(bad).is_err(), "{bad:?}");
        }
        // A network refuses a bad one and remembers a good one for the agent.
        let (mut nets, dir) = nets();
        let options = |v: &str| Settings { options: serde_json::json!({ ICC_OPTION: v }), ..Settings::default() };
        assert!(nets.create("bad", options("maybe")).unwrap_err().contains(ICC_OPTION));
        assert!(nets.find("bad").is_none());
        assert!(!nets.create("apart", options("false")).unwrap().icc());
        assert!(nets.create("together", options("true")).unwrap().icc());
        assert!(nets.create("plain", Settings::default()).unwrap().icc());
        // What an older Asagiri stored is read the same way; a value it took
        // that is not a boolean leaves the network as it was then: on.
        assert!(!Networks::load(&dir).unwrap().find("apart").unwrap().icc());
        let file = dir.join("networks.json");
        let stored = std::fs::read_to_string(&file).unwrap();
        let old = stored.replace(&format!("{ICC_OPTION:?}:\"false\""), &format!("{ICC_OPTION:?}:\"off\""));
        assert_ne!(old, stored);
        std::fs::write(&file, old).unwrap();
        assert!(Networks::load(&dir).unwrap().find("apart").unwrap().icc());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn gateway_and_aux_are_never_the_network_or_broadcast_address_and_slash31_slash32_never_panic() {
        let bad = |cfg: serde_json::Value| parse_ipam(&serde_json::json!({"Config": [cfg]})).unwrap_err();
        assert!(bad(serde_json::json!({"Subnet": "10.5.0.0/24", "Gateway": "10.5.0.255"})).contains("broadcast"));
        assert!(bad(serde_json::json!({"Subnet": "10.5.0.0/24", "Gateway": "10.5.0.0"})).contains("broadcast"));
        assert!(bad(serde_json::json!({"Subnet": "10.5.0.0/24", "AuxiliaryAddresses": {"r": "10.5.0.0"}})).contains("auxiliary address r"));
        assert!(bad(serde_json::json!({"Subnet": "10.5.0.0/24", "AuxiliaryAddresses": {"r": "10.5.0.255"}})).contains("auxiliary address r"));
        assert!(bad(serde_json::json!({"Subnet": "10.4.0.0/30", "Gateway": "10.4.0.3"})).contains("broadcast"));

        let ok = |g: &str, s: &str| parse_ipam(&serde_json::json!({"Config": [{"Subnet": s, "Gateway": g}]})).unwrap().unwrap().gateway;
        assert_eq!(ok("10.5.0.1", "10.5.0.0/24"), Some([10, 5, 0, 1]));
        assert_eq!(ok("10.5.0.254", "10.5.0.0/24"), Some([10, 5, 0, 254]));
        assert_eq!(ok("10.4.0.2", "10.4.0.0/30"), Some([10, 4, 0, 2]));

        assert!(bad(serde_json::json!({"Subnet": "10.5.0.0/31", "Gateway": "10.5.0.0"})).contains("prefixes from /8 to /30"));
        assert!(bad(serde_json::json!({"Subnet": "10.5.0.1/32", "Gateway": "10.5.0.1"})).contains("prefixes from /8 to /30"));
        for prefix in [31u8, 32, 33, 255] {
            assert_eq!(check_ipam_host_addr([10, 5, 0, 0], [10, 5, 0, 0], prefix, "gateway", "10.5.0.0", "10.5.0.0/32"), Ok(()));
            assert_eq!(check_ipam_host_addr([10, 5, 0, 1], [10, 5, 0, 0], prefix, "gateway", "10.5.0.1", "10.5.0.0/31"), Ok(()));
        }
        assert!(check_ipam_host_addr([0, 0, 0, 0], [0, 0, 0, 0], 0, "gateway", "0.0.0.0", "0.0.0.0/0").is_err());
        assert!(check_ipam_host_addr([255, 255, 255, 255], [0, 0, 0, 0], 0, "gateway", "255.255.255.255", "0.0.0.0/0").is_err());
    }

    #[test]
    fn a_network_cannot_be_named_default() {
        let (mut n, dir) = nets();
        let e = n.create("default", Settings::default()).unwrap_err();
        assert!(e.contains("predefined default network"), "{e}");
        assert!(!n.all().iter().any(|x| x.name == "default"));
        n.create("default2", Settings::default()).unwrap();
        assert_eq!(n.find("default2").map(|x| x.name.as_str()), Some("default2"));
        n.remove("default2").unwrap();
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn host_binding_option_treats_empty_as_unset_and_validates_ipv4() {
        let (mut n, dir) = nets();
        let opts = |v: serde_json::Value| Settings { options: serde_json::json!({HOST_BINDING_OPT: v}), ..Default::default() };
        let made = n.create("lo", opts("127.0.0.1".into())).unwrap();
        assert_eq!(made.options, serde_json::json!({HOST_BINDING_OPT: "127.0.0.1"}));
        assert_eq!(made.host_binding_ip(), Ok(Some("127.0.0.1".parse().unwrap())));

        let empty = n.create("unset", opts("".into())).unwrap();
        assert_eq!(empty.host_binding_ip(), Ok(None), "empty host_binding_ipv4 is unset (default 0.0.0.0)");

        let any = n.create("any4", opts("0.0.0.0".into())).unwrap();
        assert_eq!(any.host_binding_ip(), Ok(Some("0.0.0.0".parse().unwrap())));

        for bad in [serde_json::json!("nope"), serde_json::json!("::1"), serde_json::json!("[::1]"), serde_json::json!("::ffff:10.0.0.1"), serde_json::json!(" 127.0.0.1"), serde_json::json!(1), serde_json::Value::Null] {
            let e = n.create("bad", opts(bad.clone())).unwrap_err();
            assert!(e.contains(HOST_BINDING_OPT), "{bad}: {e}");
            assert!(n.find("bad").is_none());
        }
        assert_eq!(n.create("plain", Settings::default()).unwrap().host_binding_ip(), Ok(None));
        let mut old = made.clone();
        old.options[HOST_BINDING_OPT] = "garbage".into();
        assert!(old.host_binding_ip().is_err(), "a stored bad value fails closed");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn enable_icc_false_is_read_and_a_bad_value_refused() {
        let (mut n, dir) = nets();
        let opts = |v: &str| Settings { options: serde_json::json!({ICC_OPTION: v}), ..Default::default() };
        assert!(!n.create("iccoff", opts("false")).unwrap().icc());
        assert!(!n.create("iccoff0", opts("0")).unwrap().icc());
        assert!(!n.create("iccofft", opts("False")).unwrap().icc());
        assert!(n.create("iccon", opts("true")).unwrap().icc());
        assert!(n.create("plain", Settings::default()).unwrap().icc());
        let e = n.create("iccbad", opts("no")).unwrap_err();
        assert!(e.contains("failed to parse com.docker.network.bridge.enable_icc value: no"), "{e}");
        assert!(n.find("iccbad").is_none(), "nothing made");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn an_isolated_gateway_is_for_internal_networks_only() {
        let (mut n, dir) = nets();
        let with = |internal: bool, opts: serde_json::Value| Settings { internal, options: opts, ..Default::default() };
        let iso = n.create("iso", with(true, serde_json::json!({GATEWAY_MODE4_OPT: "isolated"}))).unwrap();
        assert!(iso.no_gateway4());
        assert!(n.create("inhibit", with(true, serde_json::json!({INHIBIT_IPV4_OPT: "true"}))).unwrap().no_gateway4());
        assert!(!n.create("inhibit-off", with(true, serde_json::json!({INHIBIT_IPV4_OPT: "false"}))).unwrap().no_gateway4());
        assert!(!n.create("plain-internal", with(true, serde_json::json!({}))).unwrap().no_gateway4());
        assert!(!n.create("inhibit-outside", with(false, serde_json::json!({INHIBIT_IPV4_OPT: "true"}))).unwrap().no_gateway4());
        for mode in ["nat", "nat-unprotected", "routed"] {
            let made = n.create(&format!("m-{mode}"), with(false, serde_json::json!({GATEWAY_MODE4_OPT: mode}))).unwrap();
            assert!(!made.no_gateway4() && made.options[GATEWAY_MODE4_OPT] == mode, "{mode}");
        }
        let refused = [
            (with(false, serde_json::json!({GATEWAY_MODE4_OPT: "isolated"})), "gateway mode 'isolated' can only be used for an internal network".to_owned()),
            (with(false, serde_json::json!({GATEWAY_MODE6_OPT: "isolated"})), "gateway mode 'isolated' can only be used for an internal network".to_owned()),
            (with(true, serde_json::json!({GATEWAY_MODE4_OPT: "closed"})), format!("failed to parse {GATEWAY_MODE4_OPT} value: closed (unknown gateway mode closed)")),
            (with(true, serde_json::json!({INHIBIT_IPV4_OPT: "yes"})), format!("failed to parse {INHIBIT_IPV4_OPT} value: yes (strconv.ParseBool: parsing \"yes\": invalid syntax)")),
        ];
        for (i, (settings, want)) in refused.into_iter().enumerate() {
            assert_eq!(n.create(&format!("bad{i}"), settings).unwrap_err(), want);
            assert!(n.find(&format!("bad{i}")).is_none(), "nothing made");
        }
        let e = n.create("iso6", Settings { internal: true, options: serde_json::json!({GATEWAY_MODE6_OPT: "isolated"}), ..v6(None) }).unwrap_err();
        assert!(e.starts_with("Asagiri does not support com.docker.network.bridge.gateway_mode_ipv6=isolated yet"), "{e}");
        assert!(n.create("iso6-v4only", with(true, serde_json::json!({GATEWAY_MODE4_OPT: "isolated", GATEWAY_MODE6_OPT: "isolated"}))).unwrap().no_gateway4());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn internal_subnets_tracks_only_internal_bridge_networks() {
        let (mut n, dir) = nets();
        assert!(n.internal_subnets().is_empty());
        let open_ipam = parse_ipam(&serde_json::json!({"Config": [{"Subnet": "10.90.0.0/24"}]})).unwrap();
        let int_ipam = parse_ipam(&serde_json::json!({"Config": [{"Subnet": "10.91.0.0/24"}]})).unwrap();
        n.create("open-net", Settings { ipam: open_ipam, internal: false, ..Default::default() }).unwrap();
        n.create("int-net", Settings { ipam: int_ipam, internal: true, ..Default::default() }).unwrap();
        assert_eq!(n.internal_subnets(), vec![([10, 91, 0, 0], 24)]);
        n.remove("int-net").unwrap();
        assert!(n.internal_subnets().is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn collision_avoidance_opt_out_allows_host_overlapping_user_subnet() {
        // Env-var precedence and fallback to daemon.json.
        assert!(collision_avoidance_enabled_from(None, true));
        assert!(!collision_avoidance_enabled_from(None, false));
        assert!(!collision_avoidance_enabled_from(Some("0"), true));
        assert!(!collision_avoidance_enabled_from(Some("false"), true));
        assert!(!collision_avoidance_enabled_from(Some("FALSE"), true));
        assert!(collision_avoidance_enabled_from(Some("1"), false));
        assert!(collision_avoidance_enabled_from(Some("true"), false));
        assert!(collision_avoidance_enabled_from(Some("TRUE"), false));
        assert!(collision_avoidance_enabled_from(Some("off"), true), "unrecognized env value falls back to daemon.json");
        assert!(!collision_avoidance_enabled_from(Some("off"), false), "unrecognized env value falls back to daemon.json");

        let (mut n, dir) = nets();
        let ipam = parse_ipam(&serde_json::json!({"Config": [{"Subnet": "10.200.0.0/24"}]})).unwrap();
        n.create("iot", Settings { ipam, ..Default::default() }).unwrap();
        let host = vec![
            HostNet::new("eth0", [10, 200, 0, 5], mask4(24)),
            HostNet::new("docker0", [172, 17, 0, 1], mask4(16)),
        ];

        // With collision avoidance active, settle refuses the overlapping explicit --subnet.
        assert!(n.settle_with_avoidance("iot", &host, true).is_err());
        // With collision avoidance opted out, explicit --subnet is allowed...
        assert!(n.settle_with_avoidance("iot", &host, false).is_ok());
        // ...while automatic pool networks (like default bridge) STILL avoid docker0!
        let before = n.find("bridge").unwrap().subnet;
        assert!(n.settle_with_avoidance("bridge", &host, false).is_ok());
        if before == [172, 17, 0, 0] {
            assert_ne!(n.find("bridge").unwrap().subnet, [172, 17, 0, 0], "automatic default bridge must still avoid docker0");
        }

        let _ = std::fs::remove_dir_all(dir);
    }
}
