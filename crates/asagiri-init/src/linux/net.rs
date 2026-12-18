//! Guest networking: the uplink (eth0, configured by DHCP from Apple's NAT),
//! container bridges with masquerade, and each container's veth.

use std::collections::HashMap;
use std::io;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::time::{Duration, Instant};

use super::firewall;
use super::netlink::{self, Netlink};
use super::sys;

pub const UPLINK: &str = "eth0";
/// What `host.docker.internal` resolves to inside containers. Connections to
/// it are redirected to the agent and relayed to the Mac's localhost.
pub const HOST_ADDR: [u8; 4] = [198, 19, 248, 254];
/// Where the redirect lands: the agent's listener for host-bound connections.
pub const HOST_RELAY_PORT: u16 = 1026;
/// Container interfaces stay below this, so any uplink MTU fits.
const CONTAINER_MTU: u32 = 1500;

#[derive(Debug, Clone, Default)]
pub struct Lease {
    pub ip: [u8; 4],
    pub prefix: u8,
    pub gateway: [u8; 4],
    pub dns: Vec<[u8; 4]>,
}

pub fn ip_str(a: [u8; 4]) -> String {
    format!("{}.{}.{}.{}", a[0], a[1], a[2], a[3])
}

pub fn parse_ip(s: &str) -> Option<[u8; 4]> {
    s.parse::<std::net::Ipv4Addr>().ok().map(|a| a.octets())
}

/// A container's IPv6 side on an IPv6 network: its address and prefix, and
/// the gateway (the bridge's own address).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ip6 {
    pub ip: [u8; 16],
    pub prefix: u8,
    pub gateway: [u8; 16],
}

impl Ip6 {
    /// From a network's `ip6=` and `gw6=` settings; None on IPv4-only ones.
    pub fn from_opts(opts: asagiri_proto::StrList<'_>) -> Option<Ip6> {
        use asagiri_proto::net_opts as k;
        let (ip, prefix) = k::values(opts, k::IP6).next()?.split_once('/')?;
        let gateway = k::values(opts, k::GW6).next()?;
        Some(Ip6 {
            ip: ip.parse::<std::net::Ipv6Addr>().ok()?.octets(),
            prefix: prefix.parse().ok().filter(|p| *p <= 128)?,
            gateway: gateway.parse::<std::net::Ipv6Addr>().ok()?.octets(),
        })
    }

    /// The network's subnet, as the masquerade rule matches it.
    fn subnet(&self) -> [u8; 16] {
        let bits = u128::from_be_bytes(self.gateway);
        let mask = if self.prefix == 0 { 0 } else { u128::MAX << (128 - self.prefix as u32) };
        (bits & mask).to_be_bytes()
    }
}

/// How a container is plugged into one network, from its settings.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Plug {
    pub gw_priority: i64,
    /// `--internal`: no default route.
    pub internal: bool,
    /// IPv6-only: no IPv4 address on the container or the bridge.
    pub no_ipv4: bool,
    /// Keep IPv6 available for addresses the container manages itself.
    pub keep_ipv6: bool,
    /// The network's MTU option, when it has one.
    pub mtu: Option<u32>,
    /// `enable_icc=false`: the network's containers do not reach each other.
    pub no_icc: bool,
    /// A macvlan network, with the kernel's number for its mode: the
    /// interface is a macvlan link, not a veth on a bridge.
    pub macvlan: Option<u32>,
    /// An ipvlan network, with the kernel's numbers for its mode and its
    /// flag: the interface is an ipvlan link.
    pub ipvlan: Option<(u16, u16)>,
}

impl Plug {
    pub fn from_opts(opts: asagiri_proto::StrList<'_>) -> Plug {
        use asagiri_proto::net_opts as k;
        Plug {
            gw_priority: k::values(opts, k::GW_PRIORITY).next().and_then(|p| p.parse().ok()).unwrap_or_default(),
            internal: k::values(opts, k::INTERNAL).next().is_some(),
            no_ipv4: k::values(opts, k::NO_IPV4).next().is_some(),
            keep_ipv6: k::values(opts, k::KEEP_IPV6).next().is_some(),
            mtu: k::values(opts, k::MTU).next().and_then(|m| m.parse().ok()),
            no_icc: k::values(opts, k::NO_ICC).next().is_some(),
            macvlan: k::values(opts, k::MACVLAN).next().map(macvlan_mode),
            ipvlan: k::values(opts, k::IPVLAN).next().map(|mode| (ipvlan_mode(mode), ipvlan_flag(k::values(opts, k::IPVLAN_FLAG).next().unwrap_or_default()))),
        }
    }

    /// A macvlan or ipvlan network: the interface is a link of the
    /// container's own on the network's link, with no bridge, no gateway
    /// and no default route.
    pub fn own_link(&self) -> bool {
        self.macvlan.is_some() || self.ipvlan.is_some()
    }
}

/// The kernel's `MACVLAN_MODE_*` for Docker's `macvlan_mode`; `bridge`, the
/// default, for anything else.
fn macvlan_mode(name: &str) -> u32 {
    match name {
        "private" => 1,
        "vepa" => 2,
        "passthru" => 8,
        _ => 4,
    }
}

/// The kernel's `IPVLAN_MODE_*` for Docker's `ipvlan_mode`; `l2`, the
/// default, for anything else.
fn ipvlan_mode(name: &str) -> u16 {
    match name {
        "l3" => 1,
        "l3s" => 2,
        _ => 0,
    }
}

/// The kernel's `IPVLAN_F_*` for Docker's `ipvlan_flag`; none, which is
/// `bridge`, the default, for anything else.
fn ipvlan_flag(name: &str) -> u16 {
    match name {
        "private" => 1,
        "vepa" => 2,
        _ => 0,
    }
}

/// A container's macvlan or ipvlan link. It has no side outside the
/// container to delete it by, as a veth has: it is kept by the namespace it
/// is in and its name there.
#[derive(Debug, Clone)]
pub struct Macvlan {
    netns: std::sync::Arc<std::fs::File>,
    pub ifname: String,
}

pub fn ip6_str(a: [u8; 16]) -> String {
    std::net::Ipv6Addr::from(a).to_string()
}

/// The MAC a container gets on an address unless one is asked for, made
/// from that address as Docker does (`02:42` then the four bytes). A
/// container that takes over a freed address then takes over its MAC too,
/// so the host and the other containers, which may still hold the old
/// container's entry in their neighbour tables, reach the new one at once.
/// With a random MAC they would send to the old one until the entry expired,
/// several seconds, and connections through a published port failed.
pub fn mac_for(ip: [u8; 4]) -> [u8; 6] {
    [0x02, 0x42, ip[0], ip[1], ip[2], ip[3]]
}

/// `02:42:ac:11:00:02`.
pub fn parse_mac(s: &str) -> Option<[u8; 6]> {
    let mut mac = [0u8; 6];
    let mut parts = s.split(':');
    for b in &mut mac {
        *b = u8::from_str_radix(parts.next()?, 16).ok()?;
    }
    parts.next().is_none().then_some(mac)
}

/// Hold this descriptor through host network teardown. Linux scopes abstract
/// socket addresses to the network namespace, including across WSL distros.
fn bind_network_claim(name: &[u8]) -> io::Result<std::os::unix::net::UnixDatagram> {
    use std::os::linux::net::SocketAddrExt;
    use std::os::unix::net::{SocketAddr, UnixDatagram};
    UnixDatagram::bind_addr(&SocketAddr::from_abstract_name(name)?)
}

pub fn claim_host_network(name: &[u8]) -> io::Result<std::os::unix::net::UnixDatagram> {
    bind_network_claim(name).map_err(|e| match e.kind() {
        io::ErrorKind::AddrInUse => io::Error::new(e.kind(), "Asagiri's network namespace is already claimed; stop the other engine before starting this one"),
        _ => e,
    })
}

/// On a Linux host: the interface of the default route, already configured
/// by the host, gets the masquerade and the host.docker.internal redirect.
pub fn host_uplink() -> io::Result<()> {
    let routes = std::fs::read_to_string("/proc/net/route")?;
    // Iface Destination Gateway …: the default route has destination 0.
    let iface = routes
        .lines()
        .skip(1)
        .filter_map(|l| {
            let f: Vec<&str> = l.split_whitespace().collect();
            (f.len() > 2 && f[1] == "00000000").then(|| f[0].to_owned())
        })
        .next()
        .ok_or_else(|| io::Error::other("no default route"))?;
    let index = netlink::index_of(&iface)?;
    sys::write_file("/proc/sys/net/ipv4/ip_forward", "1")?;
    // No host.docker.internal loopback redirect on a Linux host: it would
    // let containers reach the real machine's 127.0.0.1 services. host.docker
    // .internal maps to the bridge gateway instead (write_etc_files).
    let _ = HOST_UPLINK_INDEX.set(index);
    let uplink6 = std::fs::read_to_string("/proc/net/ipv6_route").ok().and_then(|r| default_route6_iface(&r));
    firewall::set_uplinks(iface.clone(), uplink6.unwrap_or(iface));
    through_firewall(firewall::Why::Start);
    install_nat(Nat { uplink: index, redirect: false, dnat: Vec::new(), gateway: [0; 4] })
}

/// The interface of the IPv6 default route in /proc/net/ipv6_route (dest
/// `::/0`), but not `lo`, which holds the unreachable default.
fn default_route6_iface(routes: &str) -> Option<String> {
    routes.lines().find_map(|l| {
        let f: Vec<&str> = l.split_whitespace().collect();
        (f.len() == 10 && f[0].bytes().all(|b| b == b'0') && f[1] == "00" && f[9] != "lo").then(|| f[9].to_owned())
    })
}

/// Linux host: a socket that hears of every nf_tables change, so a firewall
/// started, reloaded or flushed after the engine (Docker's, ufw, firewalld,
/// nftables.service) is brought in line at once. None if the kernel refuses it.
pub fn firewall_events() -> Option<OwnedFd> {
    netlink::nftables_events().inspect_err(|e| eprintln!("asagiri-init: not watching the host's firewall: {e}")).ok()
}

/// `firewall_events` heard of a change: reads it and brings the host's
/// firewall, and Asagiri's own tables, in line.
pub fn firewall_changed(events: &OwnedFd) {
    netlink::drain(events);
    through_firewall(firewall::Why::Event);
}

/// `firewall::sync`, with Asagiri's own tables built again as last built when
/// it asks: a flush of the whole ruleset (`nft flush ruleset`, as
/// nftables.service runs it) took them, and containers had no masquerade,
/// no published ports and no forward filter keeping the LAN off their
/// unpublished ports; or the forward chain's firewalld guard changed.
fn through_firewall(why: firewall::Why) {
    firewall::sync(why, |[v4, v6]| {
        // Built before (`refresh_nat` takes the lock itself).
        let built = NAT.lock().unwrap_or_else(|e| e.into_inner()).is_some();
        if v4
            && built
            && let Err(e) = refresh_nat()
        {
            eprintln!("asagiri-init: NAT: {e}");
        }
        let nat6 = NAT6.lock().unwrap_or_else(|e| e.into_inner()).clone();
        if v6
            && !nat6.0.is_empty()
            && let Err(e) = netlink::install_nat6(&nat6.0, &nat6.1, &nat6.2)
        {
            eprintln!("asagiri-init: IPv6 NAT: {e}");
        }
    });
}

/// What Asagiri's IPv6 table was last built from (`install_nat6`), to build it
/// again after a flush.
#[allow(clippy::type_complexity)]
static NAT6: std::sync::Mutex<(Vec<([u8; 16], u8)>, Vec<String>, Vec<String>)> = std::sync::Mutex::new((Vec::new(), Vec::new(), Vec::new()));

/// What Asagiri's IPv4 table was last built from, so it can be rebuilt when a
/// bridge comes or goes (the forward filter has a rule per bridge).
struct Nat {
    uplink: i32,
    redirect: bool,
    dnat: Vec<netlink::Dnat>,
    gateway: [u8; 4],
}

static NAT: std::sync::Mutex<Option<Nat>> = std::sync::Mutex::new(None);
/// The kernel has no nft_fib_ipv4 (`fib daddr type local`): ports
/// published on every address are matched per address of this machine.
static NO_FIB4: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Builds Asagiri's IPv4 table from `nat` and the bridges made so far, and
/// keeps `nat` for `refresh_nat`.
fn install_nat(nat: Nat) -> io::Result<()> {
    use std::sync::atomic::Ordering;
    let made = MADE_BRIDGES.lock().unwrap_or_else(|e| e.into_inner());
    let bridges: Vec<_> = made.iter().map(|b| b.name.clone()).collect();
    let subnets: Vec<_> = made.iter().filter_map(|b| b.subnet).collect();
    drop(made);
    let apart = APART_BRIDGES.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let any_addr = nat.dnat.iter().any(|d| d.host_ip == [0; 4]);
    let install = |local: Option<&[[u8; 4]]>| netlink::install_nat_from(nat.uplink, HOST_ADDR, HOST_RELAY_PORT, nat.redirect, &nat.dnat, nat.gateway, &bridges, &apart, &subnets, local);
    let r = if any_addr && NO_FIB4.load(Ordering::Relaxed) {
        install(Some(&local_addrs()))
    } else {
        match install(None) {
            Err(e) if any_addr && e.raw_os_error() == Some(libc::ENOENT) => {
                eprintln!("asagiri-init: no nft_fib_ipv4 in this kernel; ports published on every address match this machine's addresses one by one");
                NO_FIB4.store(true, Ordering::Relaxed);
                install(Some(&local_addrs()))
            }
            r => r,
        }
    };
    if r.is_ok() {
        *NAT.lock().unwrap_or_else(|e| e.into_inner()) = Some(nat);
    }
    r
}

/// Rebuilds Asagiri's IPv4 table as last built, for the bridges there are now.
fn refresh_nat() -> io::Result<()> {
    let nat = NAT.lock().unwrap_or_else(|e| e.into_inner()).take();
    match nat {
        Some(n) => {
            let keep = Nat { uplink: n.uplink, redirect: n.redirect, dnat: n.dnat.clone(), gateway: n.gateway };
            let r = install_nat(n);
            if r.is_err() {
                *NAT.lock().unwrap_or_else(|e| e.into_inner()) = Some(keep);
            }
            r
        }
        None => Ok(()),
    }
}

/// Whether one of `servers` is an address of this machine itself, as WSL's
/// DNS forwarder is (10.255.255.254, on `lo`). Containers on a bridge can't
/// count on such a resolver: under WSL a third of the queries from a
/// container's namespace go unanswered, while the host's own are fine. Their
/// queries then go through the agent's resolver, at the bridge's gateway
/// (container.rs embedded_address), which asks it from the host's side.
/// Loopback stubs also require this, including addresses not individually
/// listed by getifaddrs (systemd-resolved and Docker's DNS).
pub fn local_resolver(servers: &[[u8; 4]]) -> bool {
    !servers.is_empty() && local_resolver_among(servers, &local_addrs())
}

/// `local_resolver`, given this machine's addresses.
pub fn local_resolver_among(servers: &[[u8; 4]], local: &[[u8; 4]]) -> bool {
    servers.iter().any(|s| s[0] == 127 || local.contains(s))
}

/// The IPv4 address of interface `name`, if it has one: a bridge's gateway.
pub fn bridge_ipv4(name: &str) -> Option<[u8; 4]> {
    if name.is_empty() || name.len() >= libc::IFNAMSIZ || name.contains('\0') {
        return None;
    }
    let fd = unsafe { libc::socket(libc::AF_INET, libc::SOCK_DGRAM | libc::SOCK_CLOEXEC, 0) };
    if fd < 0 {
        return None;
    }
    // SAFETY: all-zero is a valid `ifreq`; `ifr_name` gets an ASCII name shorter than IFNAMSIZ.
    let mut ifr: libc::ifreq = unsafe { std::mem::zeroed() };
    for (dst, &src) in ifr.ifr_name.iter_mut().zip(name.as_bytes()) {
        *dst = src as libc::c_char;
    }
    // SAFETY: `SIOCGIFADDR` fills `ifr_ifru.ifru_addr` with an `AF_INET` `sockaddr` for `ifr_name`.
    let rc = unsafe { libc::ioctl(fd, libc::SIOCGIFADDR as _, &mut ifr) };
    unsafe { libc::close(fd) };
    if rc != 0 {
        return None;
    }
    // SAFETY: `SIOCGIFADDR` initialized `ifru_addr`; in `sockaddr_in`, `sa_data[2..6]` is `sin_addr`.
    let addr = unsafe { ifr.ifr_ifru.ifru_addr };
    (i32::from(addr.sa_family) == libc::AF_INET).then(|| {
        let d = addr.sa_data;
        [d[2] as u8, d[3] as u8, d[4] as u8, d[5] as u8]
    })
}

/// This machine's IPv4 addresses but loopback, what `fib daddr type local`
/// matches.
fn local_addrs() -> Vec<[u8; 4]> {
    let mut out = Vec::new();
    let mut list: *mut libc::ifaddrs = std::ptr::null_mut();
    // SAFETY: getifaddrs fills `list`, freed below; entries are read only while it lives.
    if unsafe { libc::getifaddrs(&mut list) } != 0 {
        return out;
    }
    let mut p = list;
    while !p.is_null() {
        // SAFETY: `p` is an entry of the list getifaddrs returned.
        let ifa = unsafe { &*p };
        if !ifa.ifa_addr.is_null() && i32::from(unsafe { (*ifa.ifa_addr).sa_family }) == libc::AF_INET {
            // SAFETY: an AF_INET address is a sockaddr_in.
            let a = unsafe { (*(ifa.ifa_addr as *const libc::sockaddr_in)).sin_addr.s_addr }.to_ne_bytes();
            if a[0] != 127 && !out.contains(&a) {
                out.push(a);
            }
        }
        p = ifa.ifa_next;
    }
    // SAFETY: the list getifaddrs returned, freed once.
    unsafe { libc::freeifaddrs(list) };
    out
}

/// The Linux host's uplink interface, once `host_uplink` found it.
static HOST_UPLINK_INDEX: std::sync::OnceLock<i32> = std::sync::OnceLock::new();

/// Linux host: makes these, and only these, the published ports the kernel
/// forwards (see `netlink::Dnat`).
pub fn publish(dnat: &[netlink::Dnat]) -> io::Result<()> {
    let index = *HOST_UPLINK_INDEX.get().ok_or_else(|| io::Error::other("no uplink"))?;
    install_nat(Nat { uplink: index, redirect: false, dnat: dnat.to_vec(), gateway: [0; 4] })
}

/// Brings the uplink up and returns a DHCP client for it, or None if the VM
/// has no network card.
pub fn uplink() -> io::Result<Option<Dhcp>> {
    let Ok(index) = netlink::index_of(UPLINK) else { return Ok(None) };
    let mut nl = Netlink::open(libc::NETLINK_ROUTE)?;
    netlink::set_up(&mut nl, index)?;
    // A host-network container routes before the output NAT hook runs.
    // The Mac relay uses vsock, so it must remain reachable without DHCP
    // or a default route. This /32 stays inside the VM's loopback.
    netlink::add_loopback_route(&mut nl, HOST_ADDR)?;
    sys::write_file("/proc/sys/net/ipv4/ip_forward", "1")?;
    // The tunnel drivers are built in, and each would add its idle fallback
    // device (tunl0, gre0, sit0, ip6tnl0...) to every container's network:
    // they stay in the VM's own, as on a machine that loads them as modules.
    let _ = sys::write_file("/proc/sys/net/core/fb_tunnels_only_for_init_net", "1");
    install_nat(Nat { uplink: index, redirect: true, dnat: Vec::new(), gateway: [0; 4] })?;
    let _ = VM_UPLINK_INDEX.set(index);
    Ok(Some(Dhcp::start(index)?))
}

/// The VM's uplink (eth0), once `uplink` brought it up.
static VM_UPLINK_INDEX: std::sync::OnceLock<i32> = std::sync::OnceLock::new();

/// In the VM: makes these the published ports the kernel forwards from the
/// uplink, for connections the Mac makes from `gateway` (its address on the
/// NAT network). The table is rebuilt whole, so the host.docker.internal
/// redirect stays.
pub fn publish_vm(dnat: &[netlink::Dnat], gateway: [u8; 4]) -> io::Result<()> {
    let index = *VM_UPLINK_INDEX.get().ok_or_else(|| io::Error::other("no uplink"))?;
    install_nat(Nat { uplink: index, redirect: true, dnat: dnat.to_vec(), gateway })
}

enum DhcpState {
    Discovering,
    Requesting { offered: [u8; 4], server: [u8; 4] },
    Bound,
}

/// A small DHCP client run from the agent's poll loop: the agent must stay
/// single-threaded, and boot should never wait for a lease.
pub struct Dhcp {
    sock: OwnedFd,
    index: i32,
    mac: [u8; 6],
    xid: u32,
    state: DhcpState,
    next_send: Instant,
    attempt: u32,
    pub lease: Option<Lease>,
}

impl Dhcp {
    fn start(index: i32) -> io::Result<Dhcp> {
        // SAFETY: plain socket setup; the fd is owned immediately.
        let sock = unsafe {
            let fd = sys::check(libc::socket(libc::AF_INET, libc::SOCK_DGRAM | libc::SOCK_CLOEXEC | libc::SOCK_NONBLOCK, 0) as _, "dhcp socket")?;
            OwnedFd::from_raw_fd(fd as i32)
        };
        let one: libc::c_int = 1;
        let set = |opt, val: &[u8]| {
            // SAFETY: setsockopt with a buffer of the stated length.
            unsafe { libc::setsockopt(sock.as_raw_fd(), libc::SOL_SOCKET, opt, val.as_ptr().cast(), val.len() as u32) }
        };
        set(libc::SO_BROADCAST, &one.to_ne_bytes());
        set(libc::SO_REUSEADDR, &one.to_ne_bytes());
        set(libc::SO_BINDTODEVICE, b"eth0\0");
        let addr = sockaddr([0, 0, 0, 0], 68);
        // SAFETY: binding to a valid sockaddr_in.
        sys::check(unsafe { libc::bind(sock.as_raw_fd(), (&addr as *const libc::sockaddr_in).cast(), std::mem::size_of::<libc::sockaddr_in>() as u32) } as _, "dhcp bind")?;
        let mut d = Dhcp {
            mac: mac_of(UPLINK)?,
            sock,
            index,
            xid: random_u32(),
            state: DhcpState::Discovering,
            next_send: Instant::now(),
            attempt: 0,
            lease: None,
        };
        d.send()?;
        Ok(d)
    }

    pub fn fd(&self) -> i32 {
        self.sock.as_raw_fd()
    }

    /// Milliseconds until the next retransmission, for poll's timeout.
    pub fn timeout_ms(&self) -> i32 {
        if matches!(self.state, DhcpState::Bound) {
            return -1;
        }
        self.next_send.saturating_duration_since(Instant::now()).as_millis().min(i32::MAX as u128) as i32
    }

    pub fn on_timer(&mut self) -> io::Result<()> {
        if !matches!(self.state, DhcpState::Bound) && Instant::now() >= self.next_send {
            self.send()?;
        }
        Ok(())
    }

    fn send(&mut self) -> io::Result<()> {
        let mut p = vec![0u8; 240];
        p[0] = 1; // BOOTREQUEST
        p[1] = 1; // Ethernet
        p[2] = 6;
        p[4..8].copy_from_slice(&self.xid.to_be_bytes());
        p[10] = 0x80; // ask for broadcast replies: we have no address yet
        p[28..34].copy_from_slice(&self.mac);
        p[236..240].copy_from_slice(&[99, 130, 83, 99]);
        match self.state {
            DhcpState::Discovering => p.extend_from_slice(&[53, 1, 1]),
            DhcpState::Requesting { offered, server } => {
                p.extend_from_slice(&[53, 1, 3, 50, 4]);
                p.extend_from_slice(&offered);
                p.extend_from_slice(&[54, 4]);
                p.extend_from_slice(&server);
            }
            DhcpState::Bound => return Ok(()),
        }
        p.extend_from_slice(&[55, 3, 1, 3, 6, 255]);
        p.resize(300, 0);
        let to = sockaddr([255, 255, 255, 255], 67);
        // SAFETY: sending a buffer we own to a valid sockaddr_in.
        unsafe { libc::sendto(self.sock.as_raw_fd(), p.as_ptr().cast(), p.len(), 0, (&to as *const libc::sockaddr_in).cast(), std::mem::size_of::<libc::sockaddr_in>() as u32) };
        self.attempt += 1;
        self.next_send = Instant::now() + Duration::from_millis((250u64 << self.attempt.min(5)).min(4000));
        Ok(())
    }

    /// Configures `eth0` from host-supplied settings when DHCP did not answer.
    /// No-op (`Ok(false)`) if a lease is already active.
    pub fn apply_static(&mut self, ip: [u8; 4], prefix: u8, gateway: [u8; 4], dns: [u8; 4]) -> io::Result<bool> {
        let index = self.index;
        self.apply_static_with(ip, prefix, gateway, dns, |lease| {
            let mut nl = Netlink::open(libc::NETLINK_ROUTE)?;
            let added = netlink::ensure_address(&mut nl, index, lease.ip, lease.prefix)?;
            if let Err(route) = netlink::add_default_route(&mut nl, index, lease.gateway) {
                if added {
                    netlink::remove_address(&mut nl, index, lease.ip, lease.prefix)
                        .map_err(|cleanup| io::Error::new(route.kind(), format!("uplink route: {route}; removing address: {cleanup}")))?;
                }
                return Err(route);
            }
            Ok(())
        })
    }

    fn apply_static_with(&mut self, ip: [u8; 4], prefix: u8, gateway: [u8; 4], dns: [u8; 4], configure: impl FnOnce(&Lease) -> io::Result<()>) -> io::Result<bool> {
        if self.lease.is_some() {
            return Ok(false);
        }
        if !valid_uplink(ip, prefix, gateway) {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "invalid uplink settings"));
        }
        let lease = Lease { ip, prefix, gateway, dns: if dns == [0; 4] { Vec::new() } else { vec![dns] } };
        configure(&lease)?;
        self.state = DhcpState::Bound;
        self.lease = Some(lease);
        Ok(true)
    }

    /// Handles a reply. Returns true once a lease has been configured.
    pub fn on_readable(&mut self) -> io::Result<bool> {
        let mut buf = [0u8; 1500];
        loop {
            // SAFETY: receiving into a buffer we own.
            let n = unsafe { libc::recv(self.sock.as_raw_fd(), buf.as_mut_ptr().cast(), buf.len(), 0) };
            if n <= 0 {
                return Ok(false);
            }
            let p = &buf[..n as usize];
            if p.len() < 240 || p[0] != 2 || p[4..8] != self.xid.to_be_bytes() || p[236..240] != [99, 130, 83, 99] {
                continue;
            }
            let yiaddr: [u8; 4] = p[16..20].try_into().expect("4");
            let (mut kind, mut mask, mut router, mut server, mut dns) = (0u8, [255, 255, 255, 0], [0u8; 4], [0u8; 4], Vec::new());
            let mut i = 240;
            while i + 1 < p.len() && p[i] != 255 {
                if p[i] == 0 {
                    i += 1;
                    continue;
                }
                let (code, len) = (p[i], p[i + 1] as usize);
                let Some(v) = p.get(i + 2..i + 2 + len) else { break };
                match code {
                    53 if len == 1 => kind = v[0],
                    1 if len == 4 => mask = v.try_into().expect("4"),
                    3 if len >= 4 => router = v[..4].try_into().expect("4"),
                    54 if len == 4 => server = v.try_into().expect("4"),
                    6 => dns = v.chunks_exact(4).map(|c| c.try_into().expect("4")).collect(),
                    _ => {}
                }
                i += 2 + len;
            }
            match (&self.state, kind) {
                (DhcpState::Discovering, 2) => {
                    self.state = DhcpState::Requesting { offered: yiaddr, server };
                    self.attempt = 0;
                    self.send()?;
                }
                (DhcpState::Requesting { .. }, 5) => {
                    let lease = Lease { ip: yiaddr, prefix: u32::from_be_bytes(mask).count_ones() as u8, gateway: router, dns };
                    let mut nl = Netlink::open(libc::NETLINK_ROUTE)?;
                    netlink::add_address(&mut nl, self.index, lease.ip, lease.prefix)?;
                    netlink::add_default_route(&mut nl, self.index, lease.gateway)?;
                    self.state = DhcpState::Bound;
                    self.lease = Some(lease);
                    return Ok(true);
                }
                (DhcpState::Requesting { .. }, 6) => {
                    // NAK: start over.
                    self.state = DhcpState::Discovering;
                    self.attempt = 0;
                    self.send()?;
                }
                _ => {}
            }
        }
    }
}

fn valid_uplink(ip: [u8; 4], prefix: u8, gateway: [u8; 4]) -> bool {
    if !(1..=30).contains(&prefix) || ip == [0; 4] || gateway == [0; 4] || ip == gateway {
        return false;
    }
    if ip[0] == 127 || gateway[0] == 127 || ip[0] >= 224 || gateway[0] >= 224 {
        return false;
    }
    let mask = u32::MAX << (32 - u32::from(prefix));
    let (ip_u, gw_u) = (u32::from_be_bytes(ip), u32::from_be_bytes(gateway));
    (ip_u & mask) == (gw_u & mask) && (ip_u & !mask) != 0 && (ip_u & !mask) != !mask && (gw_u & !mask) != 0 && (gw_u & !mask) != !mask
}

fn random_u32() -> u32 {
    let mut b = [0u8; 4];
    let _ = std::fs::File::open("/dev/urandom").and_then(|mut f| std::io::Read::read_exact(&mut f, &mut b));
    u32::from_ne_bytes(b) | 1
}

fn sockaddr(ip: [u8; 4], port: u16) -> libc::sockaddr_in {
    // SAFETY: sockaddr_in is plain data; all-zero is valid.
    let mut a: libc::sockaddr_in = unsafe { std::mem::zeroed() };
    a.sin_family = libc::AF_INET as libc::sa_family_t;
    a.sin_port = port.to_be();
    a.sin_addr.s_addr = u32::from_ne_bytes(ip);
    a
}

fn mac_of(name: &str) -> io::Result<[u8; 6]> {
    // SAFETY: plain socket + SIOCGIFHWADDR on a zeroed ifreq.
    unsafe {
        let fd = sys::check(libc::socket(libc::AF_INET, libc::SOCK_DGRAM | libc::SOCK_CLOEXEC, 0) as _, "socket")?;
        let sock = OwnedFd::from_raw_fd(fd as i32);
        let mut req: libc::ifreq = std::mem::zeroed();
        for (d, s) in req.ifr_name.iter_mut().zip(name.bytes()) {
            *d = s as libc::c_char;
        }
        sys::check(libc::ioctl(sock.as_raw_fd(), libc::SIOCGIFHWADDR as libc::Ioctl, &mut req) as _, "hwaddr")?;
        let mut mac = [0u8; 6];
        for (d, s) in mac.iter_mut().zip(req.ifr_ifru.ifru_hwaddr.sa_data.iter()) {
            *d = *s as u8;
        }
        Ok(mac)
    }
}

/// The IPv6 gateway and prefix a bridge has, if its network has IPv6.
type Bridge6 = Option<([u8; 16], u8)>;

/// Bridges that exist so far: name → (index, gateway (none when
/// IPv6-only), prefix, IPv6).
#[derive(Default)]
pub struct Bridges {
    made: HashMap<String, (i32, Option<[u8; 4]>, u8, Bridge6)>,
}

/// What `Bridges::ensure` needs to do for a bridge given its cached state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BridgePlan {
    /// Already up with everything asked for.
    Reuse(i32),
    /// Already up with the same IPv4 gateway/prefix; add IPv6 in place so
    /// existing sockets and containers on the bridge are not disrupted.
    AddV6(i32),
    /// A different subnet took the bridge name: tear down and recreate.
    Recreate,
    /// Not created yet.
    Create,
}

impl Bridges {
    fn plan(&self, name: &str, gateway: Option<[u8; 4]>, prefix: u8, want6: Bridge6) -> BridgePlan {
        match self.made.get(name) {
            Some(&(i, g, p, b6)) if (g, p) == (gateway, prefix) => match (b6, want6) {
                (None, None) => BridgePlan::Reuse(i),
                (None, Some(_)) => BridgePlan::AddV6(i),
                // Already has IPv6 (e.g. a later container with IPv6 disabled,
                // or a host-network caller that only needs IPv4): keep it.
                (Some(_), None) => BridgePlan::Reuse(i),
                (Some(a), Some(b)) if a == b => BridgePlan::Reuse(i),
                (Some(_), Some(_)) => BridgePlan::Recreate,
            },
            Some(_) => BridgePlan::Recreate,
            None => BridgePlan::Create,
        }
    }

    /// Creates the bridge (once) with its gateway address (and IPv6 one)
    /// and brings it up, with its rules in Asagiri's tables. All or nothing: on
    /// an error the bridge is gone again and not recorded, so the next
    /// container tries afresh rather than starting with half the rules.
    pub fn ensure(&mut self, name: &str, gateway: Option<[u8; 4]>, prefix: u8, v6: Option<Ip6>) -> io::Result<i32> {
        let want6 = v6.map(|v| (v.gateway, v.prefix));
        match self.plan(name, gateway, prefix, want6) {
            BridgePlan::Reuse(i) => return Ok(i),
            BridgePlan::AddV6(i) => return self.add_v6(name, i, gateway, prefix, v6.expect("AddV6 requires v6")),
            // The network was removed and its bridge name reused for one
            // with another subnet: start the bridge afresh.
            BridgePlan::Recreate => self.remove(name),
            BridgePlan::Create => {}
        }
        let mut created = false;
        let r = self.bring_up(name, gateway, prefix, v6, &mut created);
        if r.is_err() {
            if created && let Ok(mut nl) = Netlink::open(libc::NETLINK_ROUTE) {
                let _ = netlink::delete_link(&mut nl, name);
            }
            MADE_BRIDGES.lock().unwrap_or_else(|e| e.into_inner()).retain(|m| m.name != name);
            APART_BRIDGES.lock().unwrap_or_else(|e| e.into_inner()).retain(|m| m != name);
            let had6 = matches!(self.made.remove(name), Some((.., Some(_))));
            let _ = refresh_nat();
            if had6 {
                let _ = self.update_v6(None);
            }
        }
        r
    }

    fn add_v6(&mut self, name: &str, index: i32, gateway: Option<[u8; 4]>, prefix: u8, v: Ip6) -> io::Result<i32> {
        let mut nl = Netlink::open(libc::NETLINK_ROUTE)?;
        netlink::add_address6(&mut nl, index, v.gateway, v.prefix)?;
        self.made.insert(name.to_owned(), (index, gateway, prefix, Some((v.gateway, v.prefix))));
        if let Err(e) = self.update_v6(Some(v)) {
            self.made.insert(name.to_owned(), (index, gateway, prefix, None));
            return Err(e);
        }
        Ok(index)
    }

    fn bring_up(&mut self, name: &str, gateway: Option<[u8; 4]>, prefix: u8, v6: Option<Ip6>, created: &mut bool) -> io::Result<i32> {
        let mut nl = Netlink::open(libc::NETLINK_ROUTE)?;
        *created = netlink::create_bridge(&mut nl, name)?;
        let mut made = MADE_BRIDGES.lock().unwrap_or_else(|e| e.into_inner());
        if !made.iter().any(|m| m.name == name) {
            let subnet = gateway.map(|addr| {
                let mask = u32::MAX.checked_shl(32 - u32::from(prefix.min(32))).unwrap_or(0);
                ((u32::from_be_bytes(addr) & mask).to_be_bytes(), prefix)
            });
            made.push(MadeBridge { name: name.to_owned(), subnet });
        }
        drop(made);
        let index = netlink::index_of(name)?;
        if let Some(g) = gateway {
            netlink::add_address(&mut nl, index, g, prefix)?;
        }
        if let Some(v) = v6 {
            netlink::add_address6(&mut nl, index, v.gateway, v.prefix)?;
        }
        netlink::set_up(&mut nl, index)?;
        if super::transport::is_host_process() {
            // Published ports on a Linux host are relayed on loopback, never
            // DNATed from 127.0.0.1, so the bridge needs no `route_localnet`;
            // an older engine set it on bridges that may still exist.
            let _ = sys::write_file(&format!("/proc/sys/net/ipv4/conf/{name}/route_localnet"), "0");
            // A firewall started after the engine, in iptables-legacy
            // (which makes no nf_tables event) too.
            through_firewall(firewall::Why::Bridge);
        }
        // The forward filter's rule for this bridge.
        refresh_nat()?;
        self.made.insert(name.to_owned(), (index, gateway, prefix, v6.map(|v| (v.gateway, v.prefix))));
        if let Some(v) = v6 {
            self.update_v6(Some(v))?;
        }
        Ok(index)
    }

    /// A removed network's bridge: deleting it takes its addresses and
    /// routes along; the IPv6 NAT rule for it goes too.
    pub fn remove(&mut self, name: &str) {
        if let Ok(mut nl) = Netlink::open(libc::NETLINK_ROUTE) {
            let _ = netlink::delete_link(&mut nl, name);
        }
        MADE_BRIDGES.lock().unwrap_or_else(|e| e.into_inner()).retain(|m| m.name != name);
        APART_BRIDGES.lock().unwrap_or_else(|e| e.into_inner()).retain(|m| m != name);
        MADE_PARENTS.lock().unwrap_or_else(|e| e.into_inner()).retain(|m| m != name);
        if let Err(e) = refresh_nat() {
            eprintln!("asagiri-init: NAT: {e}");
        }
        if let Some((.., Some(_))) = self.made.remove(name) {
            if let Err(e) = self.update_v6(None) {
                eprintln!("asagiri-init: IPv6 NAT: {e}");
            }
        }
    }

    /// Notes whether `name`'s containers are kept apart (`enable_icc` off)
    /// and rebuilds the tables when that is new: the forward filter drops
    /// what is routed from such a bridge back into it. On an error nothing
    /// is noted, so the next container tries again.
    pub fn keep_apart(&mut self, name: &str, apart: bool) -> io::Result<()> {
        let mut list = APART_BRIDGES.lock().unwrap_or_else(|e| e.into_inner());
        if list.iter().any(|m| m == name) == apart {
            return Ok(());
        }
        let before = list.clone();
        if apart {
            list.push(name.to_owned());
        } else {
            list.retain(|m| m != name);
        }
        drop(list);
        let has6 = matches!(self.made.get(name), Some((.., Some(_))));
        let r = refresh_nat().and_then(|()| if has6 { self.update_v6(None) } else { Ok(()) });
        if r.is_err() {
            *APART_BRIDGES.lock().unwrap_or_else(|e| e.into_inner()) = before;
            let _ = refresh_nat();
        }
        r
    }

    /// Brings the IPv6 table in line with the IPv6 bridges: forwarding on
    /// with the first, the table rebuilt for each, and both undone with
    /// the last, so an engine without IPv6 networks has none of it.
    fn update_v6(&mut self, added: Option<Ip6>) -> io::Result<()> {
        let mut subnets: Vec<([u8; 16], u8)> = Vec::new();
        let mut names: Vec<String> = Vec::new();
        for (name, (.., b6)) in &self.made {
            if let Some((g, p)) = *b6 {
                subnets.push((Ip6 { ip: g, prefix: p, gateway: g }.subnet(), p));
                names.push(name.clone());
            }
        }
        if added.is_some() {
            ipv6_forwarding(true)?;
        }
        let apart = APART_BRIDGES.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let r = netlink::install_nat6(&subnets, &names, &apart);
        if r.is_ok() {
            *NAT6.lock().unwrap_or_else(|e| e.into_inner()) = (subnets.clone(), names.clone(), apart);
        }
        if subnets.is_empty() {
            let _ = ipv6_forwarding(false);
        }
        r
    }
}

/// What `ipv6_forwarding` changed, to put back: the old `all.forwarding`
/// and the interfaces whose `accept_ra` went from 1 to 2.
static V6_SAVED: std::sync::Mutex<Option<(String, Vec<String>)>> = std::sync::Mutex::new(None);

/// Turns IPv6 forwarding on (once) or back to how it was. A router ignores
/// router advertisements unless `accept_ra` is 2, so interfaces that took
/// them (the VM's uplink, a Linux host's own) are set to 2 first and keep
/// their IPv6 addresses and default route.
fn ipv6_forwarding(on: bool) -> io::Result<()> {
    let mut saved = V6_SAVED.lock().unwrap_or_else(|e| e.into_inner());
    let conf = "/proc/sys/net/ipv6/conf";
    if on {
        if saved.is_some() {
            return Ok(());
        }
        let old = std::fs::read_to_string(format!("{conf}/all/forwarding")).unwrap_or_default().trim().to_owned();
        if old == "1" {
            *saved = Some((old, Vec::new()));
            return Ok(());
        }
        let mut raised = Vec::new();
        for entry in std::fs::read_dir(conf)?.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if matches!(name.as_str(), "all" | "default" | "lo") || name.starts_with("asagiri") || name.starts_with("kv") {
                continue;
            }
            let path = format!("{conf}/{name}/accept_ra");
            if std::fs::read_to_string(&path).is_ok_and(|v| v.trim() == "1") && sys::write_file(&path, "2").is_ok() {
                raised.push(name);
            }
        }
        sys::write_file(&format!("{conf}/all/forwarding"), "1")?;
        *saved = Some((old, raised));
    } else if let Some((old, raised)) = saved.take() {
        if old != "1" {
            let _ = sys::write_file(&format!("{conf}/all/forwarding"), if old.is_empty() { "0" } else { &old });
        }
        for name in raised {
            let _ = sys::write_file(&format!("{conf}/{name}/accept_ra"), "1");
        }
    }
    Ok(())
}

/// Every bridge this agent brought up, for `remove_bridges`.
struct MadeBridge {
    name: String,
    subnet: Option<([u8; 4], u8)>,
}

static MADE_BRIDGES: std::sync::Mutex<Vec<MadeBridge>> = std::sync::Mutex::new(Vec::new());
/// Those of them whose network has `enable_icc` off, for the forward
/// filter (see `Bridges::keep_apart`).
static APART_BRIDGES: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

/// Every link this agent made for a macvlan or ipvlan network, for
/// `remove_host_network`. Not among the bridges: nothing is forwarded
/// through one, so the forward filter has no rule for it.
static MADE_PARENTS: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

/// The link a macvlan or ipvlan network's interfaces are made on, up: a
/// dummy link of the network's own, as Docker makes for one without a
/// parent. Made when it is not there, and brought up each time: one that
/// did not come up the first time is not left down.
fn macvlan_parent(nl: &mut Netlink, name: &str) -> io::Result<i32> {
    let index = match netlink::index_of(name) {
        Ok(index) => index,
        Err(_) => {
            netlink::create_dummy(nl, name)?;
            netlink::index_of(name)?
        }
    };
    // One that an agent before this one left is this engine's too, as a
    // bridge that is found already made is.
    let mut made = MADE_PARENTS.lock().unwrap_or_else(|e| e.into_inner());
    if !made.iter().any(|m| m == name) {
        made.push(name.to_owned());
    }
    drop(made);
    netlink::set_up(nl, index)?;
    Ok(index)
}

/// Linux host, stopping: removes the bridges this agent brought up (only
/// those: another engine's may share the network namespace) and Asagiri's
/// nftables table, so nothing of the engine is left in the host's network.
pub fn remove_host_network() {
    let mut names: Vec<_> = std::mem::take(&mut *MADE_BRIDGES.lock().unwrap_or_else(|e| e.into_inner())).into_iter().map(|b| b.name).collect();
    names.append(&mut MADE_PARENTS.lock().unwrap_or_else(|e| e.into_inner()));
    APART_BRIDGES.lock().unwrap_or_else(|e| e.into_inner()).clear();
    if let Ok(mut nl) = Netlink::open(libc::NETLINK_ROUTE) {
        for name in names {
            let _ = netlink::delete_link(&mut nl, &name);
        }
    }
    if let Err(e) = netlink::remove_nat() {
        eprintln!("asagiri-init: removing the nftables table: {e}");
    }
    let _ = netlink::install_nat6(&[], &[], &[]);
    let _ = ipv6_forwarding(false);
    through_firewall(firewall::Why::Stop);
}

/// Gives a freshly cloned container its network: a veth pair whose peer
/// appears inside the container's namespace as eth0 with `ip`, a default
/// route through the bridge, and loopback up.
#[allow(clippy::too_many_arguments)]
pub fn attach_container(
    bridges: &mut Bridges,
    bridge: &str,
    host_ifname: &str,
    pid: libc::pid_t,
    ip: [u8; 4],
    prefix: u8,
    gateway: [u8; 4],
    mac: Option<[u8; 6]>,
    v6: Option<Ip6>,
    plug: Plug,
) -> io::Result<Option<Macvlan>> {
    attach(bridges, bridge, host_ifname, pid, 0, ip, prefix, gateway, mac, v6, plug)
}

/// Plugs the container into `bridge` as `eth{n}`. The first network with a
/// way out gives the default route, for IPv4 and for IPv6 each; more
/// networks add their subnets. (Docker picks among several by name, and
/// moves the route when a network that sorts earlier joins.) An `internal`
/// network gives no default route at all: a container on nothing else has
/// traffic beyond it fail at once (unreachable), and one that joins a
/// routed network later goes out through that, as with Docker. On a network without IPv6 the
/// interface has IPv6 off (no link-local address), as Docker does. On an
/// IPv6-only network `ip` is only the name the container is kept by (its
/// MAC is made from it): neither the interface nor the bridge gets it.
///
/// On a macvlan or ipvlan network `bridge` names the link the interface is
/// made on, as a link of that kind: there is no bridge, no gateway and so
/// no default route, as with such a Docker network that has no parent. An
/// ipvlan link has its parent's MAC, whatever was asked for. The link is
/// returned, for the caller to keep with the container.
#[allow(clippy::too_many_arguments)]
pub fn attach(bridges: &mut Bridges, bridge: &str, host_ifname: &str, pid: libc::pid_t, n: u32, ip: [u8; 4], prefix: u8, gateway: [u8; 4], mac: Option<[u8; 6]>, v6: Option<Ip6>, plug: Plug) -> io::Result<Option<Macvlan>> {
    let Plug { internal, no_ipv4, mtu, no_icc, macvlan, ipvlan, .. } = plug;
    let internal = internal || plug.own_link();
    let mac = Some(mac.unwrap_or_else(|| mac_for(ip)));
    let mut host = Netlink::open(libc::NETLINK_ROUTE)?;
    let parent = if plug.own_link() {
        macvlan_parent(&mut host, bridge)?
    } else {
        let index = bridges.ensure(bridge, (!no_ipv4).then_some(gateway), prefix, v6)?;
        bridges.keep_apart(bridge, no_icc)?;
        index
    };
    let netns = std::sync::Arc::new(std::fs::File::open(format!("/proc/{pid}/ns/net"))?);
    // A stopped container's link may still hold this address and MAC.
    delete_retired(&mut host);
    let ifname = format!("eth{n}");
    match (macvlan, ipvlan) {
        (Some(mode), _) => netlink::create_macvlan(&mut host, parent, &netns, CONTAINER_MTU, host_ifname, mac, mode)?,
        (None, Some((mode, flags))) => netlink::create_ipvlan(&mut host, parent, &netns, CONTAINER_MTU, host_ifname, mode, flags)?,
        (None, None) => netlink::create_veth(&mut host, host_ifname, parent, &netns, mtu.unwrap_or(CONTAINER_MTU), &ifname, mac)?,
    }
    if plug.own_link() {
        // The kernel checks the new link's name in the parent's namespace
        // before moving it. That host may already have eth0: use the unique
        // per-start name there, then assign the container name after the move.
        let rename = (|| {
            let index = netlink::index_in(&netns, host_ifname)?;
            let mut inner = Netlink::open_in(&netns)?;
            netlink::rename_link(&mut inner, index, &ifname)
        })();
        if let Err(e) = rename {
            let _ = unplug(&Macvlan { netns: netns.clone(), ifname: host_ifname.to_owned() });
            return Err(e);
        }
    }
    if no_icc && !plug.own_link() {
        // Traffic between two ports of a bridge is switched and never
        // reaches the forward filter, so the bridge itself keeps them apart:
        // isolated ports exchange nothing with each other, and still reach
        // the bridge's own address (the gateway, DNS, the way out). Before
        // the interface inside is up, so nothing passes first. What a
        // container has routed through the gateway instead is the forward
        // filter's to drop (`keep_apart` above).
        if let Err(e) = sys::write_file(&format!("/sys/class/net/{host_ifname}/brport/isolated"), "1") {
            // Not left behind on the bridge as an ordinary port.
            let _ = netlink::delete_link(&mut host, host_ifname);
            return Err(e);
        }
    }
    if let Some(mtu) = mtu.filter(|_| !plug.own_link()) {
        // The bridge sends too (the gateway, forwarded replies), and left
        // alone it only ever shrinks to its smallest port. After the veth:
        // an older kernel refuses a bridge an MTU above its ports'.
        if let Err(e) = netlink::set_mtu(&mut host, parent, mtu) {
            // The link is not left plugged into a bridge with another MTU.
            let _ = netlink::delete_link(&mut host, host_ifname);
            return Err(e);
        }
    }
    let link = plug.own_link().then(|| Macvlan { netns: netns.clone(), ifname: ifname.clone() });
    let set = (|| -> io::Result<()> {
        // By name: a new namespace may have tunl0, gre0 … before it.
        let index = netlink::index_in(&netns, &ifname)?;
        if v6.is_none() && !plug.keep_ipv6 {
            // Before it is up, so it never gets a link-local address. A kernel
            // without IPv6 has no such file, and nothing to turn off.
            let _ = netlink::in_netns(&netns, || sys::write_file(&format!("/proc/sys/net/ipv6/conf/{ifname}/disable_ipv6"), "1"));
        }
        let mut inner = Netlink::open_in(&netns)?;
        netlink::set_up(&mut inner, 1)?; // lo
        if !no_ipv4 {
            netlink::add_address(&mut inner, index, ip, prefix)?;
        }
        if let Some(v) = v6 {
            netlink::add_address6(&mut inner, index, v.ip, v.prefix)?;
        }
        netlink::set_up(&mut inner, index)?;
        if !internal && !no_ipv4 {
            if n == 0 {
                netlink::add_default_route(&mut inner, index, gateway)?;
            } else if gateway != [0; 4] {
                netlink::add_default_route_if_none(&mut inner, index, gateway)?;
            }
        }
        if let Some(v) = v6.filter(|_| !internal) {
            netlink::add_default_route6(&mut inner, index, v.gateway)?;
        }
        Ok(())
    })();
    // A veth that is left has a name in the host namespace, which the
    // next try or the container's end clears away. A macvlan or ipvlan
    // link has none, and would keep its name in the container.
    if let (Err(_), Some(m)) = (&set, &link) {
        let _ = unplug(m);
    }
    if set.is_err() && !plug.own_link() {
        // The veth exists, but the caller never received a successful attach
        // to record it in Process. It still needs retirement before IP reuse.
        retire(&[host_ifname.to_owned()]);
    }
    set.map(|()| link)
}

/// Host-side veths of stopped containers, deleted by the next `attach`.
static RETIRED: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

/// Notes a stopped container's host-side veths for the next `attach` to
/// delete. Deleting one waits out RCU, 15-40 ms that every request after
/// the exit would queue behind on the agent's loop; and the agent stays
/// single-threaded, as clone3 without CLONE_VM needs. Left to the kernel
/// they went only as the namespace did, a second or more later: by then the
/// next container had the same address and MAC, the bridge sent its replies
/// to the old namespace, and that answered with resets (a download that
/// broke mid-TLS or stalled).
pub fn retire(veths: &[String]) {
    RETIRED.lock().unwrap_or_else(|e| e.into_inner()).extend_from_slice(veths);
}

/// Deletes the veths `retire` noted. Gone already (the kernel took them
/// with their namespace) is fine.
fn delete_retired(nl: &mut Netlink) {
    for v in std::mem::take(&mut *RETIRED.lock().unwrap_or_else(|e| e.into_inner())) {
        let _ = netlink::delete_link(nl, &v);
    }
}

/// Deletes a container's macvlan or ipvlan link, in the namespace it is in.
pub fn unplug(link: &Macvlan) -> io::Result<()> {
    let mut inner = Netlink::open_in(&link.netns)?;
    netlink::delete_link(&mut inner, &link.ifname)
}

/// Unplugs a container's extra network by its host-side veth.
pub fn detach(host_ifname: &str) -> io::Result<()> {
    let mut host = Netlink::open(libc::NETLINK_ROUTE)?;
    netlink::delete_link(&mut host, host_ifname)
}

pub fn extra_veth(id: &str, n: u32) -> String {
    format!("kx{}{n}", &id[..id.len().min(9)])
}

/// An extra network of a container that has a way out: its interface in
/// the container and its gateways.
#[derive(Debug, Clone, PartialEq)]
pub struct WayOut {
    pub priority: i64,
    pub ifname: String,
    pub gateway: Option<[u8; 4]>,
    pub gateway6: Option<[u8; 16]>,
}

impl WayOut {
    /// None for a network that gives no default route (see `attach`).
    pub fn of(ifname: &str, gateway: [u8; 4], v6: Option<Ip6>, plug: Plug) -> Option<WayOut> {
        let gateway = (!plug.no_ipv4 && gateway != [0; 4]).then_some(gateway);
        let gateway6 = v6.map(|v| v.gateway);
        (!plug.internal && !plug.own_link() && (gateway.is_some() || gateway6.is_some())).then(|| WayOut { priority: plug.gw_priority, ifname: ifname.to_owned(), gateway, gateway6 })
    }
}

/// During setup the first available gateway is already installed for each family.
/// Replace it only when a later endpoint has strictly higher priority.
pub fn prioritize_startup_routes(pid: libc::pid_t, ways: &[WayOut]) -> io::Result<()> {
    fn preferred<'a>(mut eligible: impl Iterator<Item = &'a WayOut>) -> Option<&'a WayOut> {
        let first = eligible.next()?;
        let best = eligible.fold(first, |best, next| if next.priority > best.priority { next } else { best });
        (best.priority > first.priority).then_some(best)
    }
    let ipv4 = preferred(ways.iter().filter(|way| way.gateway.is_some()));
    let ipv6 = preferred(ways.iter().filter(|way| way.gateway6.is_some()));
    replace_preferred_routes(pid, ipv4, ipv6)
}

pub fn prioritize_attached_route(pid: libc::pid_t, existing: &[WayOut], added: &WayOut) -> io::Result<()> {
    let outranks = |eligible: fn(&WayOut) -> bool| {
        existing.iter().filter(|way| way.ifname != added.ifname && eligible(way)).map(|way| way.priority).max().is_some_and(|priority| added.priority > priority)
    };
    let ipv4 = (added.gateway.is_some() && outranks(|way| way.gateway.is_some())).then_some(added);
    let ipv6 = (added.gateway6.is_some() && outranks(|way| way.gateway6.is_some())).then_some(added);
    replace_preferred_routes(pid, ipv4, ipv6)
}

fn replace_preferred_routes(pid: libc::pid_t, ipv4: Option<&WayOut>, ipv6: Option<&WayOut>) -> io::Result<()> {
    if ipv4.is_none() && ipv6.is_none() {
        return Ok(());
    }
    let netns = std::fs::File::open(format!("/proc/{pid}/ns/net"))?;
    let mut inner = Netlink::open_in(&netns)?;
    if let Some((way, gateway)) = ipv4.and_then(|way| Some((way, way.gateway?))) {
        netlink::replace_default_route(&mut inner, netlink::index_in(&netns, &way.ifname)?, gateway)?;
    }
    if let Some((way, gateway)) = ipv6.and_then(|way| Some((way, way.gateway6?))) {
        netlink::replace_default_route6(&mut inner, netlink::index_in(&netns, &way.ifname)?, gateway)?;
    }
    Ok(())
}

/// After a network was unplugged: a default route that went with it comes
/// back through the highest-priority remaining network that can supply it.
/// Equal priorities retain join order. A default route that is still there stays. IPv4 and IPv6 each
/// on their own: a network that cannot give one family's route is passed
/// over for that family only.
pub fn restore_default_routes(pid: libc::pid_t, ways: &[WayOut]) -> io::Result<()> {
    let netns = std::fs::File::open(format!("/proc/{pid}/ns/net"))?;
    let mut inner = Netlink::open_in(&netns)?;
    let mut ranked: Vec<_> = ways.iter().collect();
    ranked.sort_by_key(|way| std::cmp::Reverse(way.priority));
    for way in &ranked {
        let Some(gateway) = way.gateway else { continue };
        if netlink::index_in(&netns, &way.ifname).and_then(|index| netlink::add_default_route_if_none(&mut inner, index, gateway)).is_ok() {
            break;
        }
    }
    for way in &ranked {
        let Some(gateway) = way.gateway6 else { continue };
        if netlink::index_in(&netns, &way.ifname).and_then(|index| netlink::add_default_route6(&mut inner, index, gateway)).is_ok() {
            break;
        }
    }
    Ok(())
}

/// The LISTEN lines of a process's network namespace, IPv4 and IPv6, as the
/// kernel writes them; the host reads the ports out. Read from /proc, so the
/// container needs no tools of its own. Only listeners are kept: a busy
/// server's connections would not fit in a frame.
pub fn listening(pid: libc::pid_t) -> Vec<String> {
    let mut out = Vec::new();
    for file in ["tcp", "tcp6"] {
        let Ok(text) = std::fs::read_to_string(format!("/proc/{pid}/net/{file}")) else { continue };
        // The fourth field is the state; 0A is TCP_LISTEN.
        out.extend(text.lines().filter(|l| l.split_whitespace().nth(3) == Some("0A")).take(512).map(str::to_owned));
    }
    out
}

/// Routes `dst/prefix` through `via` in the VM, or removes that route: how
/// the host's relay reaches a Kubernetes node's pods and services.
pub fn route(dst: [u8; 4], prefix: u8, via: [u8; 4], add: bool) -> io::Result<()> {
    let mut host = Netlink::open(libc::NETLINK_ROUTE)?;
    netlink::set_route(&mut host, dst, prefix, via, add)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn network_claim_excludes_other_holders_until_teardown() {
        let name = format!("asagiri-netns-test-{}", std::process::id());
        let claim = claim_host_network(name.as_bytes()).unwrap();
        assert_eq!(claim_host_network(name.as_bytes()).unwrap_err().kind(), io::ErrorKind::AddrInUse);
        drop(claim);
        claim_host_network(name.as_bytes()).unwrap();
    }

    #[test]
    fn host_relay_is_reachable_before_dhcp() {
        use std::io::{Read, Write};
        use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
        const CHILD: &str = "ASAGIRI_HOST_ROUTE_TEST_CHILD";
        if std::env::var_os(CHILD).is_none() {
            // The Linux CI builder runs these tests with namespace support.
            // A developer's unprivileged unit run cannot create the sandbox.
            if unsafe { libc::geteuid() } != 0 {
                eprintln!("requires root and CAP_SYS_ADMIN for a disposable network namespace");
                return;
            }
            let output = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "linux::net::tests::host_relay_is_reachable_before_dhcp", "--nocapture", "--test-threads=1"])
                .env(CHILD, "1").output().unwrap();
            assert!(output.status.success(), "{}\n{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr));
            assert!(String::from_utf8_lossy(&output.stdout).contains("host relay before DHCP: passed"), "child test was not selected");
            return;
        }
        // SAFETY: this child process exits after the test. Its network
        // namespace owns every link, route and nftables rule created below.
        assert_eq!(unsafe { libc::unshare(libc::CLONE_NEWNET) }, 0, "{}", io::Error::last_os_error());
        let mut nl = Netlink::open(libc::NETLINK_ROUTE).unwrap();
        // A prefix outside IPv4's range forces address setup to fail after
        // bridge creation. Roll back only the link created by this attempt.
        let mut bridges = Bridges::default();
        assert!(netlink::create_bridge(&mut nl, "preexisting").unwrap());
        let original = netlink::index_of("preexisting").unwrap();
        for name in ["preexisting", "newbridge"] {
            let err = bridges.ensure(name, Some([192, 0, 2, 1]), 33, None).unwrap_err();
            assert_eq!(err.raw_os_error(), Some(libc::EINVAL));
        }
        assert_eq!(netlink::index_of("preexisting").unwrap(), original);
        assert!(netlink::index_of("newbridge").is_err());
        let lo = netlink::index_of("lo").unwrap();
        netlink::set_up(&mut nl, lo).unwrap();
        let target = SocketAddr::from((HOST_ADDR, 12345));
        let timeout = Duration::from_secs(2);
        assert_eq!(TcpStream::connect_timeout(&target, timeout).unwrap_err().kind(), io::ErrorKind::NetworkUnreachable);

        // A private, empty bridge stands in for the VM's NIC: no DHCP
        // server or outside connectivity exists in this namespace.
        netlink::create_bridge(&mut nl, UPLINK).unwrap();
        let _dhcp = uplink().unwrap().expect("the test NIC exists");
        let routes = std::fs::read_to_string("/proc/thread-self/net/route").unwrap();
        assert!(!routes.lines().skip(1).any(|line| line.split_whitespace().nth(1) == Some("00000000")), "no default route may be needed");
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, HOST_RELAY_PORT)).unwrap();
        listener.set_nonblocking(true).unwrap();
        let mut client = TcpStream::connect_timeout(&target, timeout).unwrap();
        client.set_read_timeout(Some(timeout)).unwrap();
        let (mut server, _) = listener.accept().unwrap();
        assert_eq!(client.local_addr().unwrap().ip(), Ipv4Addr::LOCALHOST, "an unconfigured VM must not use 0.0.0.0 as the source");
        server.write_all(b"Mac relay").unwrap();
        let mut bytes = [0; 9];
        client.read_exact(&mut bytes).unwrap();
        assert_eq!(&bytes, b"Mac relay");
        // The existing relay still verifies the original, reserved address
        // and preserves the port the container requested.
        let mut original: libc::sockaddr_in = unsafe { std::mem::zeroed() };
        let mut len = std::mem::size_of_val(&original) as libc::socklen_t;
        // SAFETY: getsockopt fills the live sockaddr buffer and its length.
        assert_eq!(unsafe {
            libc::getsockopt(server.as_raw_fd(), libc::SOL_IP, 80,
                             (&mut original as *mut libc::sockaddr_in).cast(), &mut len)
        }, 0, "{}", io::Error::last_os_error());
        assert_eq!(original.sin_addr.s_addr.to_ne_bytes(), HOST_ADDR);
        assert_eq!(u16::from_be(original.sin_port), 12345);
        netlink::add_loopback_route(&mut nl, HOST_ADDR).unwrap(); // idempotent after the real request
        println!("host relay before DHCP: passed");
    }

    #[test]
    fn ipv6_settings_come_from_the_options() {
        let mut buf = Vec::new();
        asagiri_proto::encode_net_attach(&mut buf, "c1", "eth1", "asagiri2", [10, 5, 0, 2], 24, [10, 5, 0, 1], &["web"], &["ip6=fd00:1::2/64", "gw6=fd00:1::1"]);
        let Ok(asagiri_proto::Msg::NetAttach { net, .. }) = asagiri_proto::decode(&buf) else { panic!() };
        let v = Ip6::from_opts(net.opts).unwrap();
        assert_eq!(ip6_str(v.ip), "fd00:1::2");
        assert_eq!(ip6_str(v.gateway), "fd00:1::1");
        assert_eq!(v.prefix, 64);
        assert_eq!(ip6_str(v.subnet()), "fd00:1::");
        let mut buf = Vec::new();
        asagiri_proto::encode_net_attach::<&str>(&mut buf, "c1", "eth1", "asagiri2", [10, 5, 0, 2], 24, [10, 5, 0, 1], &[], &[]);
        let Ok(asagiri_proto::Msg::NetAttach { net, .. }) = asagiri_proto::decode(&buf) else { panic!() };
        assert_eq!(Ip6::from_opts(net.opts), None);
    }

    #[test]
    fn manual_ipv6_does_not_allocate_an_address() {
        let mut buf = Vec::new();
        asagiri_proto::encode_net_attach(&mut buf, "c1", "eth1", "asagiri2", [10, 5, 0, 2], 24, [10, 5, 0, 1], &[], &["keepipv6=1"]);
        let Ok(asagiri_proto::Msg::NetAttach { net, .. }) = asagiri_proto::decode(&buf) else { panic!() };
        assert!(Plug::from_opts(net.opts).keep_ipv6);
        assert_eq!(Ip6::from_opts(net.opts), None);
    }

    #[test]
    fn the_mtu_comes_from_the_options() {
        let mut buf = Vec::new();
        asagiri_proto::encode_net_attach(&mut buf, "c1", "eth1", "asagiri2", [10, 5, 0, 2], 24, [10, 5, 0, 1], &["web"], &["internal=1", "mtu=1400"]);
        let Ok(asagiri_proto::Msg::NetAttach { net, .. }) = asagiri_proto::decode(&buf) else { panic!() };
        assert_eq!(Plug::from_opts(net.opts), Plug { gw_priority: 0, internal: true, no_ipv4: false, keep_ipv6: false, mtu: Some(1400), no_icc: false, macvlan: None, ipvlan: None });
        let mut buf = Vec::new();
        asagiri_proto::encode_net_attach::<&str>(&mut buf, "c1", "eth1", "asagiri2", [10, 5, 0, 2], 24, [10, 5, 0, 1], &[], &[]);
        let Ok(asagiri_proto::Msg::NetAttach { net, .. }) = asagiri_proto::decode(&buf) else { panic!() };
        assert_eq!(Plug::from_opts(net.opts).mtu, None);
    }

    #[test]
    fn isolation_comes_from_the_options() {
        let mut buf = Vec::new();
        asagiri_proto::encode_net_attach(&mut buf, "c1", "eth1", "asagiri2", [10, 5, 0, 2], 24, [10, 5, 0, 1], &["web"], &["internal=1", "noicc=1"]);
        let Ok(asagiri_proto::Msg::NetAttach { net, .. }) = asagiri_proto::decode(&buf) else { panic!() };
        assert_eq!(Plug::from_opts(net.opts), Plug { gw_priority: 0, internal: true, no_ipv4: false, keep_ipv6: false, mtu: None, no_icc: true, macvlan: None, ipvlan: None });
        let mut buf = Vec::new();
        asagiri_proto::encode_net_attach::<&str>(&mut buf, "c1", "eth1", "asagiri2", [10, 5, 0, 2], 24, [10, 5, 0, 1], &[], &[]);
        let Ok(asagiri_proto::Msg::NetAttach { net, .. }) = asagiri_proto::decode(&buf) else { panic!() };
        assert!(!Plug::from_opts(net.opts).no_icc);
    }

    #[test]
    fn only_a_routed_network_is_a_way_out() {
        let routed = Plug::default();
        let v6 = Ip6 { ip: [0xfd, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 2], prefix: 64, gateway: [0xfd, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1] };
        let gateway = [10, 5, 0, 1];
        assert_eq!(WayOut::of("eth1", gateway, None, routed), Some(WayOut { priority: 0, ifname: "eth1".into(), gateway: Some(gateway), gateway6: None }));
        assert_eq!(WayOut::of("eth2", gateway, Some(v6), routed), Some(WayOut { priority: 0, ifname: "eth2".into(), gateway: Some(gateway), gateway6: Some(v6.gateway) }));
        // An IPv6-only network has no IPv4 gateway to route through.
        let v6_only = Plug { no_ipv4: true, ..routed };
        assert_eq!(WayOut::of("eth1", gateway, Some(v6), v6_only), Some(WayOut { priority: 0, ifname: "eth1".into(), gateway: None, gateway6: Some(v6.gateway) }));
        assert_eq!(WayOut::of("eth1", [0; 4], Some(v6), routed).unwrap().gateway, None);
        // An internal network gives no default route, whatever it has.
        let internal = Plug { internal: true, ..routed };
        assert_eq!(WayOut::of("eth1", gateway, Some(v6), internal), None);
        assert_eq!(WayOut::of("eth1", [0; 4], None, routed), None);
        assert_eq!(WayOut::of("eth1", gateway, None, v6_only), None);
        // Nor does a macvlan or ipvlan network, even one that was given a gateway.
        let macvlan = Plug { macvlan: Some(4), ..routed };
        assert_eq!(WayOut::of("eth1", gateway, Some(v6), macvlan), None);
        let ipvlan = Plug { ipvlan: Some((0, 0)), ..routed };
        assert_eq!(WayOut::of("eth1", gateway, Some(v6), ipvlan), None);
    }

    #[test]
    fn an_ipvlan_network_is_told_by_its_options() {
        let plug = |opts: &[&str]| {
            let mut buf = Vec::new();
            asagiri_proto::encode_net_attach::<&str>(&mut buf, "c1", "eth1", "asagirii2", [10, 5, 0, 2], 24, [0; 4], &[], opts);
            let Ok(asagiri_proto::Msg::NetAttach { net, .. }) = asagiri_proto::decode(&buf) else { panic!() };
            Plug::from_opts(net.opts)
        };
        assert_eq!(plug(&[]).ipvlan, None, "a bridge network");
        assert!(!plug(&["internal=1"]).own_link());
        assert_eq!(plug(&["macvlan=bridge"]).ipvlan, None);
        assert!(plug(&["macvlan=bridge"]).own_link());
        for (mode, number) in [("l2", 0), ("l3", 1), ("l3s", 2)] {
            assert_eq!(plug(&[format!("ipvlan={mode}").as_str()]).ipvlan, Some((number, 0)), "{mode}");
        }
        for (flag, number) in [("bridge", 0), ("private", 1), ("vepa", 2)] {
            assert_eq!(plug(&["ipvlan=l2", format!("ipvlan_flag={flag}").as_str()]).ipvlan, Some((0, number)), "{flag}");
        }
        assert!(plug(&["ipvlan=l3", "ipvlan_flag=private"]).own_link());
        // The flag alone makes no ipvlan network.
        assert_eq!(plug(&["ipvlan_flag=private"]).ipvlan, None);
    }

    #[test]
    fn a_macvlan_network_is_told_by_its_option() {
        let plug = |opts: &[&str]| {
            let mut buf = Vec::new();
            asagiri_proto::encode_net_attach::<&str>(&mut buf, "c1", "eth1", "asagirim2", [10, 5, 0, 2], 24, [0; 4], &[], opts);
            let Ok(asagiri_proto::Msg::NetAttach { net, .. }) = asagiri_proto::decode(&buf) else { panic!() };
            Plug::from_opts(net.opts)
        };
        assert_eq!(plug(&[]).macvlan, None, "a bridge network");
        assert_eq!(plug(&["internal=1"]).macvlan, None);
        for (mode, number) in [("bridge", 4), ("private", 1), ("vepa", 2), ("passthru", 8)] {
            assert_eq!(plug(&[format!("macvlan={mode}").as_str()]).macvlan, Some(number), "{mode}");
        }
    }
    #[test]
    fn static_uplink_route_failure_preserves_address_ownership() {
        if unsafe { libc::geteuid() } != 0 {
            return;
        }
        // Only this test thread enters the private namespace.
        assert_eq!(unsafe { libc::unshare(libc::CLONE_NEWNET) }, 0);
        let mut nl = Netlink::open(libc::NETLINK_ROUTE).unwrap();
        netlink::create_bridge(&mut nl, UPLINK).unwrap();
        let index = netlink::index_of(UPLINK).unwrap();
        let mut dhcp = test_dhcp();
        dhcp.index = index;
        let ip = [192, 168, 64, 2];
        let gateway = [192, 168, 64, 1];
        let address_present = || local_addrs().contains(&ip);
        assert!(!address_present());
        // A down link accepts an address but rejects the gateway route.
        assert!(dhcp.apply_static(ip, 24, gateway, gateway).is_err());
        assert!(dhcp.lease.is_none());
        assert!(!address_present(), "failed fallback left its address installed");
        netlink::add_address(&mut nl, index, ip, 24).unwrap();
        assert!(dhcp.apply_static(ip, 24, gateway, gateway).is_err());
        assert!(address_present(), "failed fallback removed a preexisting address");
        netlink::set_up(&mut nl, index).unwrap();
        assert!(dhcp.apply_static(ip, 24, gateway, gateway).unwrap());
        assert_eq!(dhcp.lease.unwrap().gateway, gateway);
    }

    #[test]
    fn the_ipv6_uplink_is_the_default_routes_interface() {
        let routes = "\
fd00000000000000000000000000000000 40 00000000000000000000000000000000 00 00000000000000000000000000000000 00000100 00000001 00000000 00000001     eth0
00000000000000000000000000000000 00 00000000000000000000000000000000 00 fe800000000000000000000000000001 00000400 00000002 00000000 00000003    wlan0
00000000000000000000000000000000 00 00000000000000000000000000000000 00 00000000000000000000000000000000 ffffffff 00000001 00000000 00200200       lo
";
        assert_eq!(default_route6_iface(routes).as_deref(), Some("wlan0"));
        // Only the unreachable default on lo: no IPv6 uplink.
        assert_eq!(default_route6_iface(&routes.lines().skip(2).collect::<Vec<_>>().join("\n")), None);
    }

    #[test]
    fn bridge_ipv4_reads_an_interfaces_address() {
        assert_eq!(bridge_ipv4("lo"), Some([127, 0, 0, 1]));
        assert_eq!(bridge_ipv4("asagiri-no-such-if"), None);
    }

    #[test]
    fn bridges_ensure_is_idempotent_and_adds_ipv6_in_place() {
        let gw4 = [172, 17, 0, 1];
        let gw6 = [0xfd, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 1];
        let other6 = [0xfd, 0, 0, 0, 0, 0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 1];
        let v6 = Ip6 { ip: gw6, prefix: 64, gateway: gw6 };

        let mut bridges = Bridges::default();
        assert_eq!(bridges.plan("asagiri0", Some(gw4), 16, None), BridgePlan::Create);

        // Once asagiri0 is brought up IPv4-only (e.g. by host-network DNS on a fresh VM),
        // a repeat ensure reuses it without touching netlink, and a later IPv6 attach
        // upgrades it in place rather than tearing it down.
        bridges.made.insert("asagiri0".into(), (42, Some(gw4), 16, None));
        assert_eq!(bridges.ensure("asagiri0", Some(gw4), 16, None).unwrap(), 42);
        assert_eq!(bridges.plan("asagiri0", Some(gw4), 16, Some((gw6, 64))), BridgePlan::AddV6(42));
        assert_eq!(bridges.plan("asagiri0", Some([172, 18, 0, 1]), 16, None), BridgePlan::Recreate);
        assert_eq!(bridges.plan("asagiri0", Some(gw4), 24, None), BridgePlan::Recreate);
        assert_eq!(bridges.plan("asagiri0", None, 16, Some((gw6, 64))), BridgePlan::Recreate);

        // Once IPv6 is configured on asagiri0, both matching IPv6 callers and IPv4-only
        // callers reuse the existing bridge; a different IPv6 subnet recreates it.
        bridges.made.insert("asagiri0".into(), (42, Some(gw4), 16, Some((gw6, 64))));
        assert_eq!(bridges.ensure("asagiri0", Some(gw4), 16, Some(v6)).unwrap(), 42);
        assert_eq!(bridges.ensure("asagiri0", Some(gw4), 16, None).unwrap(), 42);
        assert_eq!(bridges.plan("asagiri0", Some(gw4), 16, Some((other6, 64))), BridgePlan::Recreate);
    }

    fn test_dhcp() -> Dhcp {
        let (r, _w) = sys::pipe().unwrap();
        Dhcp { sock: r, index: 2, mac: [2, 0, 0, 0, 0, 1], xid: 1, state: DhcpState::Discovering, next_send: Instant::now() + Duration::from_secs(1), attempt: 1, lease: None }
    }

    #[test]
    fn set_uplink_applies_skips_when_leased_and_validates() {
        let mut dhcp = test_dhcp();
        for (ip, prefix, gw) in [
            ([0; 4], 24, [192, 168, 64, 1]),
            ([192, 168, 64, 2], 0, [192, 168, 64, 1]),
            ([192, 168, 64, 2], 31, [192, 168, 64, 1]),
            ([192, 168, 64, 2], 32, [192, 168, 64, 1]),
            ([192, 168, 64, 2], 33, [192, 168, 64, 1]),
            ([127, 0, 0, 2], 8, [127, 0, 0, 1]),
            ([224, 0, 0, 2], 24, [224, 0, 0, 1]),
            ([240, 0, 0, 2], 24, [240, 0, 0, 1]),
            ([192, 168, 64, 1], 24, [192, 168, 64, 1]),
            ([192, 168, 64, 255], 24, [192, 168, 64, 1]),
            ([192, 168, 64, 0], 24, [192, 168, 64, 1]),
            ([192, 168, 65, 2], 24, [192, 168, 64, 1]),
        ] {
            assert!(dhcp.apply_static_with(ip, prefix, gw, [0; 4], |_| panic!("must not configure")).is_err());
        }
        assert!(dhcp.apply_static_with([192, 168, 64, 2], 24, [192, 168, 64, 1], [192, 168, 64, 1], |_| Ok(())).unwrap());
        assert_eq!(dhcp.timeout_ms(), -1);
        let l = dhcp.lease.as_ref().unwrap();
        assert_eq!((l.ip, l.prefix, l.gateway, l.dns.as_slice()), ([192, 168, 64, 2], 24, [192, 168, 64, 1], &[[192, 168, 64, 1]][..]));
        // No-op when a lease (from DHCP or SetUplink) is already active.
        assert!(!dhcp.apply_static_with([192, 168, 64, 9], 24, [192, 168, 64, 1], [0; 4], |_| panic!("must not reconfigure")).unwrap());
        assert_eq!(dhcp.lease.as_ref().unwrap().ip, [192, 168, 64, 2]);
    }
}
