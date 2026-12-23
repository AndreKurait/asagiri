//! CI entrypoint for the desktop migration module, using real Docker contexts.
//! Linux forwards `asagiri image import` to Docker's rootfs-import command;
//! bare `asagiri import` runs the desktop migration command.
//! Build this example only for the disposable engine migration fixture.

#[cfg(target_os = "linux")]
#[path = "../src/client.rs"]
mod client;
#[cfg(target_os = "linux")]
#[path = "../src/wsl_paths.rs"]
mod wsl_paths;
#[cfg(target_os = "linux")]
#[path = "../src/flavor.rs"]
mod flavor;
#[cfg(target_os = "linux")]
#[path = "../src/import.rs"]
#[allow(dead_code)] // The fixture exercises the migration CLI entry point.
mod import;

// Image and volume copies use the Docker CLI. Container creation uses the
// production HTTP client, including its real operation-context header.
#[cfg(target_os = "linux")]
#[path = "../src/diag/ops.rs"]
#[allow(dead_code)] // The fixture only consumes the HTTP operation header.
mod diag;

// client.rs asks tools.rs whether a docker CLI it finds is usable. tools.rs
// needs the whole daemon; inside the disposable Linux test engine an
// executable file is a usable CLI (no Docker Desktop WSL stub there).
#[cfg(target_os = "linux")]
mod tools {
    pub fn is_usable_docker_cli(path: &std::path::Path) -> bool {
        use std::os::unix::fs::PermissionsExt;
        std::fs::metadata(path).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
    }
}

#[cfg(target_os = "linux")]
fn main() -> std::process::ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match import::run(&args) {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            std::process::ExitCode::FAILURE
        }
    }
}

#[cfg(not(target_os = "linux"))]
fn main() {
    eprintln!("This CI fixture runs only inside disposable Linux test engines.");
    std::process::exit(2);
}
