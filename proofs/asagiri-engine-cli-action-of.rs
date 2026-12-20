use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

/// `-h` or `--help`, anywhere in the arguments, asks for help.
spec fn help_flag(s: Seq<char>) -> bool {
    s == "-h"@ || s == "--help"@
}

spec fn any_help_flag(args: Seq<String>) -> bool {
    exists|i: int| 0 <= i < args.len() && help_flag(#[trigger] args[i]@)
}

/// Help: a help flag anywhere, or `help` first.
spec fn wants_help(args: Seq<String>) -> bool {
    any_help_flag(args) || (args.len() > 0 && args[0]@ == "help"@)
}

/// The action an argument list asks for; None is a usage error.
spec fn action(args: Seq<String>) -> Option<Action> {
    if wants_help(args) {
        Some(Action::Help)
    } else if args.len() == 1 && args[0]@ == "start"@ {
        Some(Action::Start)
    } else if args.len() == 1 && args[0]@ == "stop"@ {
        Some(Action::Stop)
    } else if args.len() == 1 && args[0]@ == "restart"@ {
        Some(Action::Restart)
    } else if args.len() == 1 && args[0]@ == "status"@ {
        Some(Action::Status { json: false })
    } else if args.len() == 2 && args[0]@ == "status"@ && args[1]@ == "--json"@ {
        Some(Action::Status { json: true })
    } else {
        None
    }
}

fn action_of(args: &[String]) -> (result: Option<Action>)
    ensures
        result == action(args@),
        wants_help(args@) ==> result == Some(Action::Help),
        args@.len() == 0 ==> result == None::<Action>,
        args@.len() > 2 && !wants_help(args@) ==> result == None::<Action>,
        result == Some(Action::Status { json: true }) ==> wants_help(args@) || (args@.len() == 2 && args@[1]@ == "--json"@),
{
/* EXECUTABLE_BODY */
}

fn main() {
    proof {
        reveal_strlit("-h");
        reveal_strlit("--help");
        reveal_strlit("help");
        reveal_strlit("start");
        reveal_strlit("stop");
        reveal_strlit("restart");
        reveal_strlit("status");
        reveal_strlit("--json");
        reveal_strlit("--bogus");
        reveal_strlit("extra");
    }
    let empty: Vec<String> = Vec::new();
    let r = action_of(empty.as_slice());
    assert(r == None::<Action>);

    let mut start: Vec<String> = Vec::new();
    start.push(String::from_str("start"));
    assert(!help_flag(start@[0]@));
    let r = action_of(start.as_slice());
    assert(r == Some(Action::Start));

    let mut status: Vec<String> = Vec::new();
    status.push(String::from_str("status"));
    assert(!help_flag(status@[0]@));
    let r = action_of(status.as_slice());
    assert(r == Some(Action::Status { json: false }));

    let mut json: Vec<String> = Vec::new();
    json.push(String::from_str("status"));
    json.push(String::from_str("--json"));
    assert(!help_flag(json@[0]@));
    assert(!help_flag(json@[1]@));
    let r = action_of(json.as_slice());
    assert(r == Some(Action::Status { json: true }));

    let mut json_help: Vec<String> = Vec::new();
    json_help.push(String::from_str("status"));
    json_help.push(String::from_str("--json"));
    json_help.push(String::from_str("-h"));
    assert(help_flag(json_help@[2]@));
    let r = action_of(json_help.as_slice());
    assert(r == Some(Action::Help));

    let mut help: Vec<String> = Vec::new();
    help.push(String::from_str("help"));
    let r = action_of(help.as_slice());
    assert(r == Some(Action::Help));

    let mut bogus: Vec<String> = Vec::new();
    bogus.push(String::from_str("status"));
    bogus.push(String::from_str("--bogus"));
    assert(!help_flag(bogus@[0]@));
    assert(!help_flag(bogus@[1]@));
    let r = action_of(bogus.as_slice());
    assert(r == None::<Action>);

    let mut extra: Vec<String> = Vec::new();
    extra.push(String::from_str("start"));
    extra.push(String::from_str("extra"));
    assert(!help_flag(extra@[0]@));
    assert(!help_flag(extra@[1]@));
    let r = action_of(extra.as_slice());
    assert(r == None::<Action>);
}

}
