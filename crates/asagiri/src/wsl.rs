//! `asagiri k8s`, `asagiri machine`, `asagiri diag`, `asagiri usb`, `asagiri domains`,
//! `asagiri registry-mirror`, `asagiri config` and `asagiri scan` on Windows: the engine's own
//! commands, run by the Linux `asagiri` in the WSL distro Asagiri's engine lives
//! in, as the engine runs (root, with its HOME), so it finds the daemon's
//! socket and store. Arguments go through as they are: Windows paths are not
//! translated. `asagiri machine shell` is the exception: it needs a terminal
//! and a docker CLI, so it runs on Windows (machine_shell below).

use std::io;
use std::path::PathBuf;
use std::process::Command;

/// The commands passed to the engine in WSL.
pub const COMMANDS: &[&str] = &["k8s", "machine", "diag", "usb", "domains", "registry-mirror", "config", "scan"];

/// In Asagiri Linux, asagiri-start wakes the engine if it isn't up; in a distro
/// of the user's own, systemd or wsl.conf runs it.
const SCRIPT: &str = r#"export HOME=/var/lib/asagiri-daemon; [ -x /usr/local/bin/asagiri-start ] && /usr/local/bin/asagiri-start >/dev/null 2>&1; exec /usr/local/bin/asagiri "$@""#;

/// Runs `asagiri <args>` in WSL and exits with its exit code.
pub fn run(args: &[String]) -> io::Result<()> {
    if let [m, verb, name, rest @ ..] = args
        && m == "machine"
        && verb == "shell"
    {
        return machine_shell(name, rest);
    }
    let distro = distro().ok_or_else(|| io::Error::other("Asagiri isn't set up yet. Open Asagiri from the Start menu first"))?;
    // wsl.exe from System32, never one found in the current folder.
    let system = std::env::var_os("SystemRoot").map_or_else(|| PathBuf::from(r"C:\Windows"), PathBuf::from);
    let mut command = Command::new(system.join("System32").join("wsl.exe"));
    command.args(["-d", &distro, "-u", "root", "-e"]);
    if args.first().is_some_and(|arg| arg == "scan") {
        // Scan and history read the distro's image store without starting its engine.
        command.args(["env", "HOME=/var/lib/asagiri-daemon", "/usr/local/bin/asagiri"]);
    } else {
        command.args(["sh", "-c", SCRIPT, "asagiri"]);
    }
    let status = command.args(args)
        .status()
        .map_err(|e| io::Error::other(format!("could not run wsl.exe ({e})")))?;
    std::process::exit(status.code().unwrap_or(1))
}

/// The distro setup put the engine in (crates/asagiri-win/src/setup.rs).
fn distro() -> Option<String> {
    let dir = PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("Asagiri");
    let v: serde_json::Value = serde_json::from_slice(&std::fs::read(dir.join("setup.json")).ok()?).ok()?;
    v["distro"].as_str().map(str::to_owned)
}

/// `asagiri machine shell NAME [-- CMD...]` on Windows: Asagiri's docker.exe runs
/// the exec, with the console as its terminal, as `asagiri exec` does
/// (crates/asagiri/src/docker.rs). Asagiri's WSL distro has no docker CLI, so the
/// Linux `asagiri` could not open it there. The machine was made by root in
/// WSL, so the shell is root's, in /root.
fn machine_shell(name: &str, rest: &[String]) -> io::Result<()> {
    use std::io::IsTerminal;
    let tty = if std::io::stdin().is_terminal() { "-it" } else { "-i" };
    let mut args: Vec<String> = ["exec", tty, "-u", "root", "-w", "/root", "-e", "HOME=/root"].map(str::to_owned).to_vec();
    args.push(format!("machine-{name}"));
    match rest {
        [dd, cmd @ ..] if dd == "--" && !cmd.is_empty() => args.extend(cmd.iter().cloned()),
        // bash when the distro has it, else its sh.
        _ => args.extend(["sh", "-c", "exec $(command -v bash || command -v sh) -l"].map(str::to_owned)),
    }
    crate::docker::run(&args)
}

#[cfg(test)]
mod tests {
    use super::COMMANDS;

    #[test]
    fn forwards_scan_to_wsl() {
        assert!(COMMANDS.contains(&"scan"));
    }
}
