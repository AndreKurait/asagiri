//! Which `asagiri builder ARGS` are Asagiri's own subcommands and which are
//! docker's, word for word and case-sensitive.

/// Which builder a `asagiri build` uses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Builder {
    /// Forge, Asagiri's own build engine (`asagiri-forge`).
    Forge,
    /// BuildKit, as `asagiri build` always built.
    Buildkit,
}

/// A `asagiri builder` subcommand that is Asagiri's, not docker's.
#[derive(Debug, PartialEq, Eq)]
pub enum Cmd {
    Status,
    Use(Builder),
    Check,
    Update { yes: bool },
    Help,
    /// `asagiri builder use` with nothing after it.
    Usage,
}

/// `asagiri builder ARGS` (ARGS without `builder`): Asagiri's form, or None for
/// docker's (`prune`, `ls`, `use NAME` for a buildx builder…).
pub fn parse(args: &[String]) -> Option<Cmd> {
    if args.is_empty() {
        return Some(Cmd::Status);
    }
    let first = args[0].as_str();
    if args.len() == 1 {
        return if first == "status" {
            Some(Cmd::Status)
        } else if first == "-h" || first == "--help" || first == "help" {
            Some(Cmd::Help)
        } else if first == "use" {
            Some(Cmd::Usage)
        } else if first == "check" {
            Some(Cmd::Check)
        } else if first == "update" {
            Some(Cmd::Update { yes: false })
        } else {
            None
        };
    }
    if args.len() > 2 {
        return None;
    }
    let second = args[1].as_str();
    let help = second == "-h" || second == "--help";
    if first == "use" {
        return if help {
            Some(Cmd::Help)
        } else if second == "forge" || second == "asagiri" {
            Some(Cmd::Use(Builder::Forge))
        } else if second == "buildkit" {
            Some(Cmd::Use(Builder::Buildkit))
        } else {
            None
        };
    }
    if first == "check" {
        return if help { Some(Cmd::Help) } else { None };
    }
    if first == "update" {
        return if help {
            Some(Cmd::Help)
        } else if second == "--check" {
            Some(Cmd::Check)
        } else if second == "-y" || second == "--yes" {
            Some(Cmd::Update { yes: true })
        } else {
            None
        };
    }
    None
}
