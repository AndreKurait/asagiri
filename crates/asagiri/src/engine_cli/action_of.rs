//! What `asagiri engine <args>` asks for; `None` is a usage error
//! (engine_cli.rs's `parse_args` turns it into InvalidInput with USAGE).
//! Proved for every argument list by proofs/asagiri-engine-cli-action-of.rs.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Action {
    Help,
    Start,
    Stop,
    Restart,
    Status { json: bool },
}

/// Help when any argument is `-h` or `--help`, or the first is `help`;
/// otherwise exactly `start`, `stop`, `restart`, `status` or `status --json`.
pub(super) fn action_of(args: &[String]) -> Option<Action> {
    let mut index = 0usize;
    while index < args.len() {
        let a = args[index].as_str();
        if a == "-h" || a == "--help" {
            return Some(Action::Help);
        }
        index += 1;
    }
    if args.is_empty() {
        return None;
    }
    let first = args[0].as_str();
    if first == "help" {
        return Some(Action::Help);
    }
    if args.len() == 2 && first == "status" && args[1].as_str() == "--json" {
        return Some(Action::Status { json: true });
    }
    if args.len() != 1 {
        return None;
    }
    if first == "start" {
        Some(Action::Start)
    } else if first == "stop" {
        Some(Action::Stop)
    } else if first == "restart" {
        Some(Action::Restart)
    } else if first == "status" {
        Some(Action::Status { json: false })
    } else {
        None
    }
}
