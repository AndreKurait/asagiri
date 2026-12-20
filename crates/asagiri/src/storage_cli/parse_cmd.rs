//! The words after `asagiri storage`: no word or `status` shows the
//! storage, `reclaim` reclaims VM disk space, and `-h`, `--help` or `help`
//! alone, or `-h`/`--help` after `status` or `reclaim`, asks for the usage.
//! Anything else is not a storage command.

/// What `asagiri storage` was asked to do.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Cmd {
    Help,
    Status,
    Reclaim,
}

pub(super) fn parse_cmd(args: &[String]) -> Option<Cmd> {
    if args.is_empty() {
        return Some(Cmd::Status);
    }
    let first = args[0].as_str();
    if args.len() == 1 {
        if first == "status" {
            return Some(Cmd::Status);
        }
        if first == "reclaim" {
            return Some(Cmd::Reclaim);
        }
        if first == "-h" || first == "--help" || first == "help" {
            return Some(Cmd::Help);
        }
        return None;
    }
    if args.len() == 2 && (first == "reclaim" || first == "status") {
        let second = args[1].as_str();
        if second == "-h" || second == "--help" {
            return Some(Cmd::Help);
        }
    }
    None
}
