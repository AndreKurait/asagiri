use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// A help flag after a subcommand.
spec fn help_flag(word: Seq<char>) -> bool {
    word == "-h"@ || word == "--help"@
}

// The meaning of the words after `asagiri storage`, for every list.
spec fn meaning(args: Seq<String>) -> Option<Cmd> {
    if args.len() == 0 {
        Some(Cmd::Status)
    } else if args.len() == 1 {
        if args[0]@ == "status"@ {
            Some(Cmd::Status)
        } else if args[0]@ == "reclaim"@ {
            Some(Cmd::Reclaim)
        } else if help_flag(args[0]@) || args[0]@ == "help"@ {
            Some(Cmd::Help)
        } else {
            None
        }
    } else if args.len() == 2 && (args[0]@ == "reclaim"@ || args[0]@ == "status"@) && help_flag(args[1]@) {
        Some(Cmd::Help)
    } else {
        None
    }
}

fn parse_cmd(args: &[String]) -> (result: Option<Cmd>)
    ensures
        result == meaning(args@),
        args@.len() == 0 ==> result == Some(Cmd::Status),
        args@.len() > 2 ==> result == None::<Cmd>,
        result == Some(Cmd::Reclaim) ==> args@.len() == 1 && args@[0]@ == "reclaim"@,
        args@.len() == 2 && !help_flag(args@[1]@) ==> result == None::<Cmd>,
{
/* EXECUTABLE_BODY */
}

fn words1(a: &str) -> (v: Vec<String>)
    ensures v@.len() == 1, v@[0]@ == a@,
{
    let mut v: Vec<String> = Vec::new();
    v.push(a.to_string());
    v
}

fn words2(a: &str, b: &str) -> (v: Vec<String>)
    ensures v@.len() == 2, v@[0]@ == a@, v@[1]@ == b@,
{
    let mut v: Vec<String> = Vec::new();
    v.push(a.to_string());
    v.push(b.to_string());
    v
}

fn main() {
    let none: Vec<String> = Vec::new();
    let r = parse_cmd(none.as_slice());
    assert(r == Some(Cmd::Status));
    let v = words1("status");
    let r = parse_cmd(v.as_slice());
    assert(r == Some(Cmd::Status));
    let v = words1("reclaim");
    let r = parse_cmd(v.as_slice());
    assert(r == Some(Cmd::Reclaim));
    let v = words1("--help");
    let r = parse_cmd(v.as_slice());
    assert(r == Some(Cmd::Help));
    let v = words1("-h");
    let r = parse_cmd(v.as_slice());
    assert(r == Some(Cmd::Help));
    let v = words1("help");
    let r = parse_cmd(v.as_slice());
    assert(r == Some(Cmd::Help));
    let v = words2("reclaim", "--help");
    let r = parse_cmd(v.as_slice());
    assert(r == Some(Cmd::Help));
    let v = words2("status", "-h");
    let r = parse_cmd(v.as_slice());
    assert(r == Some(Cmd::Help));
    let v = words1("bogus");
    let r = parse_cmd(v.as_slice());
    assert(r == None::<Cmd>);
    let v = words1("");
    let r = parse_cmd(v.as_slice());
    assert(r == None::<Cmd>);
    let v = words2("status", "extra");
    let r = parse_cmd(v.as_slice());
    assert(r == None::<Cmd>);
    let v = words2("reclaim", "--now");
    let r = parse_cmd(v.as_slice());
    assert(r == None::<Cmd>);
    let v = words2("help", "-h");
    let r = parse_cmd(v.as_slice());
    assert(r == None::<Cmd>);
    let v = words2("reclaim", "help");
    let r = parse_cmd(v.as_slice());
    assert(r == None::<Cmd>);
    let mut three = words2("status", "-h");
    three.push("-h".to_string());
    let r = parse_cmd(three.as_slice());
    assert(r == None::<Cmd>);
}

}
