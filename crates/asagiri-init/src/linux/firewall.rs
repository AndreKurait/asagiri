//! A Linux host's own firewall: what Asagiri reads of it, and the one place
//! there it writes.
//!
//! Asagiri owns its `ip asagiri` (and `ip6 asagiri`) nftables table: NAT,
//! published ports and the forward chain that keeps its containers apart.
//! It never edits the host's filter table (iptables' FORWARD, DOCKER-USER or
//! INPUT, through iptables-nft, iptables-legacy or nf_tables directly) or
//! firewalld. Every base chain on the forward hook sees each forwarded
//! packet, and any of them that drops it wins: a host FORWARD policy of DROP
//! (Docker's, ufw's, an operator's) blocks bridge egress until the operator
//! adds the scoped rules docs/linux-firewall.md describes, which
//! `asagiri diag firewall` prints for the bridges it finds. Upstream Kiri's
//! automatic rules in those chains and its firewalld zone and policy
//! (Kiri-696, Kiri-705 and their follow-ups) are deliberately not taken.
//!
//! What this module does, when the engine starts, when it brings up a bridge
//! and after every nf_tables change (`changed`):
//!
//! - A flush of the whole ruleset (nftables.service starting or reloading)
//!   that took Asagiri's own table: it is built again (`sync`'s `rebuild`).
//! - Another program's nftables chain on the forward hook with policy drop
//!   (an /etc/nftables.conf of the administrator's own): Asagiri does not
//!   change it either. It says once in its log, and in `docker info`, which
//!   rules would let its containers through, and while that chain blocks
//!   forwarding, published ports fall back to user-space relays.
//! - A kernel without `nft_masq`: the masquerade for Asagiri's bridge
//!   subnets goes into iptables' `nat` table, tagged `asagiri`
//!   (`sync_nat_masquerade`), and comes out when the engine stops.
//!
//! A `sync` is one netlink dump of the chains, and one of the rules of each
//! foreign chain; it runs no program.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use super::netlink::{self, Chain};

/// Why the firewall is looked at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Why {
    Start,
    Bridge,
    /// An nf_tables change: the only time a flush that took Asagiri's own
    /// tables is looked for.
    Event,
    Stop,
}

const FORWARD: &str = "FORWARD";
const POSTROUTING: &str = "POSTROUTING";

const NFPROTO_INET: u8 = 1;
const NFPROTO_IPV4: u8 = libc::NFPROTO_IPV4 as u8;
const NFPROTO_IPV6: u8 = libc::NFPROTO_IPV6 as u8;
const NF_INET_FORWARD: u32 = 2;
const NF_DROP: u32 = 0;

/// What the host's nf_tables chains say about its forward hook.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Hook {
    /// Asagiri's own forward chain, IPv4 and IPv6: gone after an `nft flush
    /// ruleset` (nftables.service starting or reloading).
    pub asagiri: [bool; 2],
    /// Other base chains on the forward hook with policy drop, as (family,
    /// table, chain): an nftables.conf of the administrator's. iptables' own
    /// FORWARD, firewalld's chains and Asagiri's are never among them; the
    /// operator configures the first two (docs/linux-firewall.md).
    pub foreign: Vec<(u8, String, String)>,
}

pub fn read_hook(chains: &[Chain]) -> Hook {
    let mut h = Hook::default();
    for (i, family) in [NFPROTO_IPV4, NFPROTO_IPV6].into_iter().enumerate() {
        h.asagiri[i] = chains.iter().any(|c| c.family == family && c.table == "asagiri" && c.name == "forward");
    }
    for c in chains {
        let iptables = matches!(c.family, NFPROTO_IPV4 | NFPROTO_IPV6) && c.table == "filter" && c.name == FORWARD;
        let ours = c.table == "asagiri" && c.family != NFPROTO_INET;
        let firewalld = c.family == NFPROTO_INET && c.table == "firewalld";
        if c.hook == Some(NF_INET_FORWARD) && c.policy == Some(NF_DROP) && matches!(c.family, NFPROTO_INET | NFPROTO_IPV4 | NFPROTO_IPV6) && !iptables && !ours && !firewalld {
            h.foreign.push((c.family, c.table.clone(), c.name.clone()));
        }
    }
    h
}

/// Asagiri's rules in an `iptables -S` listing, as (chain, arguments after
/// it): the lines with the comment `asagiri`, quotes taken off.
fn asagiri_lines(listing: &str) -> Vec<(String, Vec<String>)> {
    listing
        .lines()
        .filter_map(|l| {
            let words: Vec<String> = l.split_whitespace().map(|w| w.trim_matches('"').to_owned()).collect();
            let ours = words.windows(2).any(|w| w[0] == "--comment" && w[1] == "asagiri");
            (ours && words.len() > 2 && words[0] == "-A").then(|| (words[1].clone(), words[2..].to_vec()))
        })
        .collect()
}

/// What the administrator's own forward chain needs to let Asagiri's
/// containers out, as `nft` commands, in the scoped form
/// docs/linux-firewall.md gives for iptables: new connections from Asagiri's
/// bridges out through each `uplink` (the default routes' interfaces), and
/// established replies back in. Nothing new into a bridge is allowed; a
/// published port may need its own allowance. Without a known uplink the
/// commands name `<uplink>` for the operator to fill in.
pub fn foreign_advice(family: u8, table: &str, chain: &str, uplinks: &[String]) -> String {
    let fam = match family {
        NFPROTO_INET => "inet",
        NFPROTO_IPV6 => "ip6",
        _ => "ip",
    };
    let placeholder = ["<uplink>".to_owned()];
    let uplinks = if uplinks.is_empty() { &placeholder[..] } else { uplinks };
    let cmds: Vec<String> = uplinks
        .iter()
        .flat_map(|up| {
            [
                format!("nft insert rule {fam} {table} {chain} iifname \"asagiri*\" oifname \"{up}\" accept"),
                format!("nft insert rule {fam} {table} {chain} iifname \"{up}\" oifname \"asagiri*\" ct state established,related accept"),
            ]
        })
        .collect();
    format!(
        "the firewall's nftables chain '{fam} {table} {chain}' (policy drop) drops the traffic of Asagiri's containers, so they have no internet; Asagiri does not change another program's chain. To let them out, run: {} (and add the same rules to that chain in /etc/nftables.conf to keep them; see docs/linux-firewall.md)",
        cmds.join("; ")
    )
}

/// The interfaces of the default routes (primary NIC, VPN), not Asagiri's own.
fn uplinks() -> Vec<String> {
    let mut out: Vec<String> = netlink::default_route_ifindices()
        .unwrap_or_default()
        .into_iter()
        .filter_map(netlink::name_of)
        .filter(|n| !n.starts_with("asagiri"))
        .collect();
    out.sort();
    out.dedup();
    out
}

#[derive(Default)]
struct State {
    /// Whether an administrator's own nftables forward chain that drops,
    /// with no rule naming Asagiri's bridges, blocks host kernel forwarding
    /// into them, so published ports are relayed in user space.
    forwarding_blocked: bool,
    /// Foreign chains already told about in the log.
    told: Vec<String>,
    /// What `docker info` shows, as last written.
    warnings: String,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

/// Whether the host firewall blocks kernel `FORWARD` into Asagiri's bridges,
/// in which case published ports must be relayed in user space (`INPUT`)
/// rather than DNATed in `prerouting`.
pub fn forwarding_blocked() -> bool {
    STATE.lock().unwrap_or_else(|e| e.into_inner()).as_ref().is_some_and(|st| st.forwarding_blocked)
}

/// Reads the host's firewall (see the module documentation), or forgets
/// what was read of it (`Why::Stop`). No chain but Asagiri's own changes:
/// `rebuild` builds Asagiri's own tables (IPv4, IPv6) again as last built,
/// when a flush took them or the relay fallback changed; it does nothing
/// for a table Asagiri has not built.
pub fn sync(why: Why, rebuild: impl Fn([bool; 2])) {
    let mut guard = STATE.lock().unwrap_or_else(|e| e.into_inner());
    let st = guard.get_or_insert_with(State::default);
    if why == Why::Stop {
        stop(st);
        return;
    }
    let chains = match netlink::chains() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("asagiri-init: cannot list the firewall's nftables chains: {e}");
            Vec::new()
        }
    };
    let hook = read_hook(&chains);
    let mut warnings = Vec::new();
    let mut unmanaged_foreign_v4 = false;
    let uplinks = if hook.foreign.is_empty() { Vec::new() } else { uplinks() };
    for (family, table, chain) in &hook.foreign {
        // Already let through (a rule naming Asagiri's bridges).
        if netlink::rules_with(*family, table, chain, b"asagiri").unwrap_or(0) > 0 {
            continue;
        }
        if matches!(*family, NFPROTO_INET | NFPROTO_IPV4) {
            unmanaged_foreign_v4 = true;
        }
        let advice = foreign_advice(*family, table, chain, &uplinks);
        let key = format!("{family} {table} {chain}");
        if !st.told.contains(&key) {
            eprintln!("asagiri-init: {advice}");
            st.told.push(key);
        }
        warnings.push(format!("Linux host: {advice}"));
    }
    let blocked_changed = st.forwarding_blocked != unmanaged_foreign_v4;
    st.forwarding_blocked = unmanaged_foreign_v4;
    // A flush of the whole ruleset (nftables.service starting or
    // reloading) took Asagiri's own tables. The IPv6 one is there only with an
    // IPv6 network, which `rebuild` knows.
    let gone = [why == Why::Event && !hook.asagiri[0], why == Why::Event && !hook.asagiri[1]];
    if gone[0] {
        eprintln!("asagiri-init: Asagiri's nftables table was removed (a flush of the whole ruleset?); building it again");
    }
    write_warnings(st, warnings.join("\n"));
    drop(guard);
    if blocked_changed || gone[0] || gone[1] {
        rebuild([blocked_changed || gone[0], gone[1]]);
    }
}

/// The engine stopping: nothing of the host's firewall to take out, only
/// what was read of it and the warnings for `docker info`.
fn stop(st: &mut State) {
    st.forwarding_blocked = false;
    *netlink::FOREIGN_BRIDGES.lock().unwrap_or_else(|e| e.into_inner()) = Vec::new();
    write_warnings(st, String::new());
}

/// Runs an administrator's program; its output when it succeeded.
fn run(tool: &Path, args: &[&str]) -> Option<String> {
    let mut cmd = std::process::Command::new(tool);
    if tool.file_name().is_some_and(|n| n.to_string_lossy().contains("tables")) {
        // Waits for another program holding the xtables lock (ufw, Docker).
        cmd.args(["-w", "5"]);
    }
    cmd.args(args)
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
}

/// Where the warnings go for `docker info`: a file in the agent's folder,
/// which the engine reads.
pub const WARNINGS_FILE: &str = "firewall-warnings";

fn write_warnings(st: &mut State, text: String) {
    if st.warnings == text {
        return;
    }
    if let Some(dir) = super::transport::host_dir() {
        let path = dir.join(WARNINGS_FILE);
        let _ = if text.is_empty() { std::fs::remove_file(path) } else { std::fs::write(path, &text) };
    }
    st.warnings = text;
}

/// Best-effort `modprobe -q <module>`, returning `true` when it exited 0.
pub fn try_modprobe(module: &str) -> bool {
    let Some(tool) = sbin("modprobe") else { return false };
    std::process::Command::new(tool)
        .args(["-q", module])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

/// Fallback `iptables -t nat` `POSTROUTING` masquerade rules when the kernel
/// lacks `nft_masq` (#1155), matching `netlink::masq4_rule` and
/// `netlink::hairpin_masq4_rule` (#1352) per bridge subnet.
pub fn nat_masq_rules_for(subnets: &[([u8; 4], u8)]) -> Vec<Vec<String>> {
    let mut out = Vec::with_capacity(subnets.len() * 2);
    for &(s, p) in subnets {
        let cidr = format!("{}.{}.{}.{}/{p}", s[0], s[1], s[2], s[3]);
        out.push(vec![
            "-s".into(),
            cidr.clone(),
            "!".into(),
            "-o".into(),
            "asagiri+".into(),
            "-m".into(),
            "comment".into(),
            "--comment".into(),
            "asagiri".into(),
            "-j".into(),
            "MASQUERADE".into(),
        ]);
        out.push(vec![
            "-s".into(),
            cidr,
            "-o".into(),
            "asagiri+".into(),
            "-m".into(),
            "conntrack".into(),
            "--ctstate".into(),
            "DNAT".into(),
            "-m".into(),
            "comment".into(),
            "--comment".into(),
            "asagiri".into(),
            "-j".into(),
            "MASQUERADE".into(),
        ]);
    }
    out
}

/// Idempotent diff bringing Asagiri's `--comment asagiri` rules in `POSTROUTING` of
/// `iptables -t nat -S POSTROUTING` in line with `subnets`.
pub fn nat_masq_changes(listing: &str, subnets: &[([u8; 4], u8)]) -> Vec<Vec<String>> {
    let have: Vec<Vec<String>> = asagiri_lines(listing)
        .into_iter()
        .filter_map(|(chain, args)| (chain == POSTROUTING).then_some(args))
        .collect();
    let want = nat_masq_rules_for(subnets);
    let mut out = Vec::new();
    for args in &have {
        if !want.contains(args) {
            out.push([vec!["-D".to_owned(), POSTROUTING.to_owned()], args.clone()].concat());
        }
    }
    for args in &want {
        if !have.contains(args) {
            out.push([vec!["-A".to_owned(), POSTROUTING.to_owned()], args.clone()].concat());
        }
    }
    out
}

/// Syncs fallback `iptables -t nat` `POSTROUTING` masquerade rules when
/// `nft_masq` is unavailable (#1155). Returns `true` if `iptables` listed and
/// applied all requested rules cleanly.
pub fn sync_nat_masquerade(subnets: &[([u8; 4], u8)]) -> bool {
    let Some(tool) = sbin("iptables").or_else(|| sbin("iptables-legacy")) else {
        return false;
    };
    let Some(listing) = run(&tool, &["-t", "nat", "-S", POSTROUTING]) else {
        return false;
    };
    let mut ok = true;
    for change in nat_masq_changes(&listing, subnets) {
        let mut args = Vec::with_capacity(2 + change.len());
        args.extend(["-t", "nat"]);
        args.extend(change.iter().map(String::as_str));
        ok &= run(&tool, &args).is_some();
    }
    ok
}

/// An administrator's program (iptables) by name, wherever the host keeps
/// it: the agent's PATH may lack the sbin folders.
fn sbin(name: &str) -> Option<PathBuf> {
    let path = std::env::var("PATH").unwrap_or_default();
    path.split(':')
        .chain(["/usr/sbin", "/sbin", "/usr/local/sbin", "/usr/bin", "/bin", "/run/current-system/sw/bin"])
        .filter(|d| !d.is_empty())
        .map(|d| Path::new(d).join(name))
        .find(|p| p.is_file())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chain(family: u8, table: &str, name: &str, hook: Option<u32>, policy: Option<u32>) -> Chain {
        Chain { family, table: table.into(), name: name.into(), handle: 1, hook, policy }
    }

    #[test]
    fn a_host_without_a_firewall_needs_nothing() {
        let chains = [chain(2, "asagiri", "forward", Some(2), Some(1)), chain(2, "asagiri", "postrouting", Some(4), Some(1)), chain(10, "asagiri", "forward", Some(2), Some(1))];
        assert_eq!(read_hook(&chains), Hook { asagiri: [true, true], ..Hook::default() });
    }

    /// Asagiri's contract (docs/linux-firewall.md, tests/linux-firewall.py):
    /// a host whose iptables filter table drops (FORWARD and INPUT policy
    /// DROP, Docker's DOCKER-USER, ufw's chains), or that runs firewalld, is
    /// the operator's to configure. None of it is a foreign chain to give
    /// advice about, and none of it turns on the published-port relays.
    #[test]
    fn an_iptables_or_firewalld_drop_is_left_to_the_operator() {
        let mut chains = vec![
            chain(2, "asagiri", "forward", Some(2), Some(1)),
            chain(2, "filter", "FORWARD", Some(2), Some(0)),
            chain(2, "filter", "INPUT", Some(1), Some(0)),
            chain(2, "filter", "DOCKER-USER", None, None),
            chain(2, "filter", "ufw-before-forward", None, None),
            chain(10, "filter", "FORWARD", Some(2), Some(0)),
            chain(10, "filter", "INPUT", Some(1), Some(0)),
            chain(1, "firewalld", "filter_FORWARD", Some(2), Some(0)),
            chain(1, "firewalld", "filter_FORWARD_POLICIES", None, None),
        ];
        assert_eq!(read_hook(&chains), Hook { asagiri: [true, false], foreign: Vec::new() });
        // An administrator's own nftables chain that drops is still told apart.
        chains.push(chain(1, "filter", "forward", Some(2), Some(0)));
        assert_eq!(read_hook(&chains).foreign, vec![(1, "filter".to_owned(), "forward".to_owned())]);
    }

    #[test]
    fn an_nftables_conf_of_ones_own_is_told_apart_from_accepting_and_input_chains() {
        let own = chain(1, "filter", "forward", Some(2), Some(0));
        let own_input = chain(1, "filter", "input", Some(1), Some(0));
        let own_accepting = chain(2, "mine", "fwd", Some(2), Some(1));
        let h = read_hook(&[own, own_input, own_accepting]);
        assert_eq!(h.foreign, vec![(1, "filter".to_owned(), "forward".to_owned())]);
    }

    /// The advice is the scoped form of docs/linux-firewall.md: out from
    /// Asagiri's bridges through the uplink, established replies back, and
    /// no blanket accept into Asagiri's bridges.
    #[test]
    fn advice_for_an_nftables_conf_is_scoped_to_the_uplink() {
        let a = foreign_advice(1, "filter", "forward", &["eth0".to_owned(), "tailscale0".to_owned()]);
        for up in ["eth0", "tailscale0"] {
            assert!(a.contains(&format!("nft insert rule inet filter forward iifname \"asagiri*\" oifname \"{up}\" accept")), "{a}");
            assert!(a.contains(&format!("nft insert rule inet filter forward iifname \"{up}\" oifname \"asagiri*\" ct state established,related accept")), "{a}");
        }
        assert_eq!(a.matches("nft insert rule").count(), 4);
        assert!(!a.contains("oifname \"asagiri*\" accept"), "no new connections into Asagiri's bridges: {a}");
        assert!(!a.contains("oifname != "), "{a}");
        let none = foreign_advice(10, "f", "fwd", &[]);
        assert!(none.contains("nft insert rule ip6 f fwd iifname \"asagiri*\" oifname \"<uplink>\" accept"), "{none}");
    }

    #[test]
    fn nat_masq_changes_syncs_and_cleans_postrouting_idempotently() {
        let s1 = [([172, 17, 0, 0], 16)];
        let s2 = [([172, 17, 0, 0], 16), ([172, 18, 0, 0], 16)];
        let empty = "-P POSTROUTING ACCEPT\n-A POSTROUTING -s 172.17.0.0/16 ! -o docker0 -j MASQUERADE\n";
        let add = nat_masq_changes(empty, &s1);
        assert_eq!(
            add,
            vec![
                vec!["-A", "POSTROUTING", "-s", "172.17.0.0/16", "!", "-o", "asagiri+", "-m", "comment", "--comment", "asagiri", "-j", "MASQUERADE"],
                vec!["-A", "POSTROUTING", "-s", "172.17.0.0/16", "-o", "asagiri+", "-m", "conntrack", "--ctstate", "DNAT", "-m", "comment", "--comment", "asagiri", "-j", "MASQUERADE"],
            ]
        );

        let with_s1 = format!(
            "{empty}\
             -A POSTROUTING -s 172.17.0.0/16 ! -o asagiri+ -m comment --comment \"asagiri\" -j MASQUERADE\n\
             -A POSTROUTING -s 172.17.0.0/16 -o asagiri+ -m conntrack --ctstate DNAT -m comment --comment \"asagiri\" -j MASQUERADE\n"
        );
        assert!(nat_masq_changes(&with_s1, &s1).is_empty(), "already synced listing must produce zero mutations");

        let grow = nat_masq_changes(&with_s1, &s2);
        assert_eq!(grow.len(), 2);
        assert_eq!(grow[0][0], "-A");
        assert_eq!(grow[0][3], "172.18.0.0/16");
        assert_eq!(grow[1][0], "-A");
        assert_eq!(grow[1][3], "172.18.0.0/16");

        let stop = nat_masq_changes(&with_s1, &[]);
        assert_eq!(
            stop,
            vec![
                vec!["-D", "POSTROUTING", "-s", "172.17.0.0/16", "!", "-o", "asagiri+", "-m", "comment", "--comment", "asagiri", "-j", "MASQUERADE"],
                vec!["-D", "POSTROUTING", "-s", "172.17.0.0/16", "-o", "asagiri+", "-m", "conntrack", "--ctstate", "DNAT", "-m", "comment", "--comment", "asagiri", "-j", "MASQUERADE"],
            ]
        );
    }

    /// In a network namespace of its own (as root; elsewhere it returns at
    /// once): a filter table like Docker's on a ufw host (FORWARD policy
    /// drop jumping to DOCKER-USER, INPUT policy drop) keeps its chains,
    /// policies and rules through every `sync`, with no rule naming Asagiri's
    /// bridges, and an nf_tables event with Asagiri's table gone asks for it
    /// to be built again.
    #[test]
    fn sync_leaves_the_hosts_filter_table_alone_and_rebuilds_only_its_own() {
        // Every rule of `chain` (the table's name is in each one's encoding).
        fn rules(chain: &str) -> Result<usize, String> {
            netlink::rules_with(NFPROTO_IPV4, "filter", chain, b"filter").map_err(|e| format!("{chain}: {e}"))
        }
        fn filter_chains() -> Result<Vec<Chain>, String> {
            Ok(netlink::chains().map_err(|e| e.to_string())?.into_iter().filter(|c| c.table == "filter").collect())
        }
        fn in_own_netns() -> Result<(), String> {
            // SAFETY: plain syscalls in a child that owns its namespace.
            unsafe { libc::alarm(25) };
            if unsafe { libc::unshare(libc::CLONE_NEWNET) } != 0 {
                return Err(format!("unshare: {}", std::io::Error::last_os_error()));
            }
            *STATE.lock().unwrap_or_else(|e| e.into_inner()) = None;
            netlink::install_test_docker_filter(true, true, false).map_err(|e| format!("filter table: {e}"))?;
            let chains = filter_chains()?;
            let names = ["FORWARD", "DOCKER-USER", "INPUT"];
            let counts = names.iter().map(|c| rules(c)).collect::<Result<Vec<_>, _>>()?;
            for (why, want) in [(Why::Start, None), (Why::Bridge, None), (Why::Event, Some([true, true])), (Why::Stop, None)] {
                let rebuilt = std::cell::Cell::new(None);
                sync(why, |tables| rebuilt.set(Some(tables)));
                if rebuilt.get() != want {
                    return Err(format!("{why:?}: rebuild {:?}, want {want:?}", rebuilt.get()));
                }
                if forwarding_blocked() {
                    return Err(format!("{why:?}: iptables' own chains turned on the relay fallback"));
                }
                if filter_chains()? != chains {
                    return Err(format!("{why:?}: the filter table's chains or policies changed"));
                }
                for (chain, &count) in names.iter().zip(&counts) {
                    let now = rules(chain)?;
                    if now != count {
                        return Err(format!("{why:?}: filter {chain} has {now} rules, had {count}"));
                    }
                    let ours = netlink::rules_with(NFPROTO_IPV4, "filter", chain, b"asagiri").map_err(|e| e.to_string())?;
                    if ours != 0 {
                        return Err(format!("{why:?}: {ours} rules naming Asagiri in filter {chain}"));
                    }
                }
            }
            Ok(())
        }

        if unsafe { libc::geteuid() } != 0 {
            return;
        }
        let child = unsafe { libc::fork() };
        assert!(child >= 0);
        if child == 0 {
            let code = match in_own_netns() {
                Ok(()) => 0,
                Err(e) => {
                    eprintln!("{e}");
                    1
                }
            };
            unsafe { libc::_exit(code) };
        }
        let mut status = 0;
        assert_eq!(unsafe { libc::waitpid(child, &mut status, 0) }, child);
        assert!(libc::WIFEXITED(status) && libc::WEXITSTATUS(status) == 0, "netns firewall test child failed: {status:#x}");
    }
}
