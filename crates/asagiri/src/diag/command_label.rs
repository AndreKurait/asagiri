//! A useful action name for the log without retaining arbitrary
//! command-line arguments: the command itself when it is 1 to 20 ASCII
//! letters, digits and `-`, `invalid-command` for anything else, and
//! `app-launch` (the window) or `unknown` when there is none.

/// Which process is writing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Ui,
    Daemon,
    Cli,
}

pub fn command_label(command: Option<&str>, part: Part) -> &str {
    let name = match command {
        Some(name) => name,
        None if matches!(part, Part::Ui) => return "app-launch",
        None => return "unknown",
    };
    let bytes = name.as_bytes();
    if bytes.is_empty() || bytes.len() > 20 {
        return "invalid-command";
    }
    let mut index = 0;
    while index < bytes.len() {
        if !matches!(bytes[index], b'0'..=b'9' | b'A'..=b'Z' | b'a'..=b'z' | b'-') {
            return "invalid-command";
        }
        index += 1;
    }
    name
}
