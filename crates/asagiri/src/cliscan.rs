//! `asagiri scan <image>`: scan an image in Asagiri's store for known
//! vulnerabilities, without the daemon. The same scan the window's Security
//! tab runs (crate::scan): Grype reads the image through an OCI layout of
//! the store's own blobs, so the VM isn't woken and nothing is uploaded.
//! The first scan downloads Grype and its database (about 230 MB, 3 GB
//! unpacked), kept for every scan after.
//!
//! On a Linux host running the `asagiri` system service (`/run/asagiri/docker.sock`),
//! a user without direct access to `/var/lib/asagiri-daemon` scans through the
//! daemon's `/asagiri/images/scan` and `/asagiri/images/scans` endpoints
//! (Kiri-818).

use std::io;

use serde_json::Value;

fn invalid(msg: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, msg.into())
}

/// When a scan was run, for the history table: `2026-11-16 20:07`.
fn stamp(at: u64) -> String {
    let r = crate::daemon::time::rfc3339(std::time::UNIX_EPOCH + std::time::Duration::from_secs(at));
    r[..16].replace('T', " ")
}

/// The severity counts as one line, worst first, in crate::scan's order:
/// `1 Critical, 3 Medium`, or `no vulnerabilities found`.
fn count_line(vulns: &[Value]) -> String {
    let mut counts = std::collections::BTreeMap::new();
    for v in vulns {
        let s = v["severity"].as_str().unwrap_or("Unknown").to_owned();
        *counts.entry(s).or_insert(0u64) += 1;
    }
    let mut parts = Vec::new();
    for s in ["Critical", "High", "Medium", "Low", "Negligible", "Unknown"] {
        if let Some(n) = counts.remove(s).filter(|n| *n > 0) {
            parts.push(format!("{n} {s}"));
        }
    }
    // A severity grype may add some day, after this list.
    for (s, n) in counts {
        if n > 0 {
            parts.push(format!("{n} {}", sanitize(&s)));
        }
    }
    if parts.is_empty() { "no vulnerabilities found".to_owned() } else { parts.join(", ") }
}

const USAGE: &str = "usage: asagiri scan [--json] [--history] <image>";

/// One of the image's scans, printed: `asagiri scan` runs a fresh one and
/// `--history` lists the ones kept (the newest KEEP, crate::scan).
pub fn run(args: &[String]) -> io::Result<()> {
    let mut json = false;
    let mut history = false;
    let mut names: Vec<String> = Vec::new();
    for a in args {
        match a.as_str() {
            "--json" => json = true,
            "--history" => history = true,
            "-h" | "--help" => {
                println!("{USAGE}\n       --json     the full report, as JSON\n       --history  the image's kept scans, newest first, without scanning again");
                return Ok(());
            }
            s if s.starts_with('-') => return Err(invalid(format!("unknown flag {s}; {USAGE}"))),
            s => names.push(s.to_owned()),
        }
    }
    let name = names.first().ok_or_else(|| invalid(USAGE))?.to_owned();
    if names.len() > 1 {
        return Err(invalid(format!("one image at a time; {USAGE}")));
    }
    if history {
        let h = run_history(&name)?;
        if json {
            println!("{}", serde_json::to_string_pretty(&h).map_err(io::Error::other)?);
            return Ok(());
        }
        return print_history(&h);
    }
    let report = run_scan(&name, &mut |phase, pct| {
        if pct == 0 || pct == 100 {
            eprintln!("{phase} {pct}%");
        }
    })?;
    if json {
        println!("{}", serde_json::to_string_pretty(&report).map_err(io::Error::other)?);
        return Ok(());
    }
    print_report(&name, &report)
}

/// On a Linux host running `asagiri.service`, the store lives under
/// `/var/lib/asagiri-daemon` (root-owned); regular users scan via the daemon's
/// socket instead of reading `~/.local/share/asagiri`.
#[cfg(target_os = "linux")]
fn use_service_daemon() -> bool {
    std::env::var_os("ASAGIRI_DATA_DIR").is_none()
        && std::env::var_os("ASAGIRI_SOCKET").is_none()
        && std::env::var_os("HOME").as_deref() != Some(std::ffi::OsStr::new("/var/lib/asagiri-daemon"))
        && std::path::Path::new(crate::client::SERVICE_SOCKET).exists()
        && crate::client::alive()
}

#[cfg(any(target_os = "linux", test))]
mod query_escape_bytes;
#[cfg(any(target_os = "linux", test))]
use query_escape_bytes::query_escape_bytes;

/// The escaped bytes are ASCII (proofs/asagiri-cliscan-query-escape.rs), so
/// each one is its own char.
#[cfg(any(target_os = "linux", test))]
fn query_escape(s: &str) -> String {
    query_escape_bytes(s.as_bytes()).into_iter().map(char::from).collect()
}

#[cfg(target_os = "linux")]
fn daemon_history(name: &str) -> io::Result<Value> {
    crate::client::get(&format!("/asagiri/images/scans?name={}", query_escape(name)))
}

#[cfg(target_os = "linux")]
fn daemon_scan(name: &str, progress: &mut dyn FnMut(&str, u8)) -> io::Result<Value> {
    let mut end = None;
    let status = crate::client::post_lines_unbounded(&format!("/asagiri/images/scan?name={}", query_escape(name)), |v| {
        if let Some(phase) = v["phase"].as_str() {
            progress(phase, v["pct"].as_u64().unwrap_or(0).min(100) as u8);
        } else if let Some(e) = v["error"].as_str() {
            end = Some(Err(io::Error::other(e.to_owned())));
        } else if let Some(m) = v["message"].as_str() {
            end = Some(Err(io::Error::other(m.to_owned())));
        } else if v.get("result").is_some() {
            end = Some(Ok(v["result"].clone()));
        }
    })?;
    if !(200..300).contains(&status) {
        return Err(io::Error::other(format!("scan failed (HTTP {status})")));
    }
    end.unwrap_or_else(|| Err(io::Error::other("the scan stopped before it finished")))
}

fn run_history(name: &str) -> io::Result<Value> {
    #[cfg(target_os = "linux")]
    if use_service_daemon() {
        return daemon_history(name);
    }
    crate::scan::history(name)
}

fn run_scan(name: &str, progress: &mut dyn FnMut(&str, u8)) -> io::Result<Value> {
    #[cfg(target_os = "linux")]
    if use_service_daemon() {
        return daemon_scan(name, progress);
    }
    crate::scan::scan(name, progress)
}

/// Strips ANSI CSI escape sequences and control characters from untrusted
/// image metadata before printing to a terminal (Kiri-818).
fn sanitize(s: &str) -> String {
    let stripped = crate::scan::strip_ansi(s);
    let mut out = String::with_capacity(stripped.len());
    for c in stripped.chars() {
        if c == '\r' || c == '\n' || c == '\t' {
            out.push(' ');
        } else if !c.is_control() {
            out.push(c);
        }
    }
    out
}

fn print_history(h: &serde_json::Value) -> io::Result<()> {
    let scans = h["scans"].as_array().ok_or_else(|| io::Error::other("no scans"))?;
    if scans.is_empty() {
        println!("no scans yet");
        return Ok(());
    }
    println!("{0:<25} {1:<30} {2:>6} {3:>8} {4:>9}", "scanned", "found", "vulns", "fixable", "packages");
    for s in scans {
        let counts = s["counts"].as_object().map(|c| {
            c.iter().filter(|(_, n)| n.as_u64().unwrap_or(0) > 0).map(|(k, n)| format!("{n} {}", sanitize(k))).collect::<Vec<_>>().join(", ")
        }).unwrap_or_default();
        println!(
            "{0:<25} {1:<30} {2:>6} {3:>8} {4:>9}",
            stamp(s["scanned"].as_u64().unwrap_or(0)),
            counts,
            s["vulns"].as_u64().unwrap_or(0),
            s["fixable"].as_u64().unwrap_or(0),
            s["packages"].as_u64().unwrap_or(0),
        );
    }
    Ok(())
}

/// The summary a scan prints: the counts first, then one row per finding,
/// worst severity first as crate::scan ordered them.
fn print_report(name: &str, report: &serde_json::Value) -> io::Result<()> {
    let vulns = report["vulns"].as_array().ok_or_else(|| io::Error::other("the scan wrote no report"))?;
    let fixable = vulns.iter().filter(|v| v["fixed"].as_array().is_some_and(|f| !f.is_empty())).count();
    let db = sanitize(report["db"].as_str().unwrap_or(""));
    let name = sanitize(name);
    println!(
        "{name}: {} packages, {} finding{}, {} with a fix available, database built {}",
        report["packages"].as_u64().unwrap_or(0),
        vulns.len(),
        if vulns.len() == 1 { "" } else { "s" },
        fixable,
        db,
    );
    let counts = count_line(vulns);
    println!("{counts}");
    if vulns.is_empty() {
        return Ok(());
    }
    println!();
    println!("{0:<12} {1:<34} {2:<22} {3:<18} fix", "severity", "vulnerability", "package", "version");
    for v in vulns {
        let fixed = v["fixed"].as_array().map(|f| f.iter().filter_map(Value::as_str).map(sanitize).collect::<Vec<_>>().join(", ")).unwrap_or_default();
        println!(
            "{0:<12} {1:<34} {2:<22} {3:<18} {4}",
            sanitize(v["severity"].as_str().unwrap_or("Unknown")),
            sanitize(v["id"].as_str().unwrap_or("")),
            format!("{} ({})", sanitize(v["package"].as_str().unwrap_or("")), sanitize(v["kind"].as_str().unwrap_or(""))),
            sanitize(v["version"].as_str().unwrap_or("")),
            if fixed.is_empty() { "-".to_owned() } else { format!("fixed in {fixed}") },
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{count_line, query_escape, sanitize};
    use serde_json::json;

    // Kiri-818: image metadata is untrusted; no escape or control
    // character reaches the terminal.
    #[test]
    fn sanitizes_control_and_ansi_sequences() {
        let out = sanitize("\x1b[31mevil\x1b[0m 1.0\r CVE-1\nFAKE\x07");
        assert!(!out.contains(['\x1b', '\r', '\n', '\x07']), "{out:?}");
        assert!(out.starts_with("evil 1.0"), "{out:?}");
        assert!(out.contains("CVE-1 FAKE"), "{out:?}");
    }

    #[test]
    fn escapes_image_names_for_the_daemon_query() {
        assert_eq!(query_escape("localhost:5000/app:1.0"), "localhost%3A5000%2Fapp%3A1.0");
        assert_eq!(query_escape("a b&c=d"), "a%20b%26c%3Dd");
    }

    #[test]
    fn counts_worst_first() {
        let vulns = json!([
            {"severity": "Medium"},
            {"severity": "Critical"},
            {"severity": "Medium"},
            {"severity": "High"},
        ]);
        assert_eq!(count_line(vulns.as_array().unwrap()), "1 Critical, 1 High, 2 Medium");
    }

    #[test]
    fn counts_empty() {
        assert_eq!(count_line(&[]), "no vulnerabilities found");
    }
}
