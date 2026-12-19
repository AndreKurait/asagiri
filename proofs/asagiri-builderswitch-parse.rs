use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

/// Argument `i` is exactly the word `w`.
spec fn word(a: Seq<String>, i: int, w: &str) -> bool {
    a[i]@ == w@
}

/// The second argument asks for help.
spec fn help2(a: Seq<String>) -> bool {
    word(a, 1, "-h") || word(a, 1, "--help")
}

/// Every argument vector that is Asagiri's, not docker's.
spec fn asagiri_form(a: Seq<String>) -> bool {
    a.len() == 0
        || (a.len() == 1 && (word(a, 0, "status") || word(a, 0, "-h") || word(a, 0, "--help") || word(a, 0, "help")
            || word(a, 0, "use") || word(a, 0, "check") || word(a, 0, "update")))
        || (a.len() == 2 && word(a, 0, "use") && (help2(a) || word(a, 1, "forge") || word(a, 1, "asagiri") || word(a, 1, "buildkit")))
        || (a.len() == 2 && word(a, 0, "check") && help2(a))
        || (a.len() == 2 && word(a, 0, "update") && (help2(a) || word(a, 1, "--check") || word(a, 1, "-y") || word(a, 1, "--yes")))
}

fn parse(args: &[String]) -> (result: Option<Cmd>)
    ensures
        args@.len() == 0 ==> result == Some(Cmd::Status),
        args@.len() == 1 && word(args@, 0, "status") ==> result == Some(Cmd::Status),
        args@.len() == 1 && (word(args@, 0, "-h") || word(args@, 0, "--help") || word(args@, 0, "help")) ==> result == Some(Cmd::Help),
        args@.len() == 1 && word(args@, 0, "use") ==> result == Some(Cmd::Usage),
        args@.len() == 1 && word(args@, 0, "check") ==> result == Some(Cmd::Check),
        args@.len() == 1 && word(args@, 0, "update") ==> result == Some(Cmd::Update { yes: false }),
        args@.len() == 2 && (word(args@, 0, "use") || word(args@, 0, "check") || word(args@, 0, "update")) && help2(args@) ==> result == Some(Cmd::Help),
        args@.len() == 2 && word(args@, 0, "use") && (word(args@, 1, "forge") || word(args@, 1, "asagiri")) ==> result == Some(Cmd::Use(Builder::Forge)),
        args@.len() == 2 && word(args@, 0, "use") && word(args@, 1, "buildkit") ==> result == Some(Cmd::Use(Builder::Buildkit)),
        args@.len() == 2 && word(args@, 0, "update") && word(args@, 1, "--check") ==> result == Some(Cmd::Check),
        args@.len() == 2 && word(args@, 0, "update") && (word(args@, 1, "-y") || word(args@, 1, "--yes")) ==> result == Some(Cmd::Update { yes: true }),
        result.is_some() == asagiri_form(args@),
{
/* EXECUTABLE_BODY */
}

fn main() {
    let none: Vec<String> = Vec::new();
    let r = parse(none.as_slice());
    assert(r == Some(Cmd::Status));
    let mut a: Vec<String> = Vec::new();
    a.push("use".to_string());
    a.push("asagiri".to_string());
    let r = parse(a.as_slice());
    assert(r == Some(Cmd::Use(Builder::Forge)));
    a.push("--global".to_string());
    let r = parse(a.as_slice());
    assert(r.is_none());
    let mut b: Vec<String> = Vec::new();
    b.push("use".to_string());
    b.push("asagiri-build".to_string());
    let r = parse(b.as_slice());
    assert(r.is_none()) by {
        reveal_strlit("asagiri-build");
        reveal_strlit("forge");
        reveal_strlit("asagiri");
        reveal_strlit("buildkit");
        reveal_strlit("-h");
        reveal_strlit("--help");
    }
    let mut c: Vec<String> = Vec::new();
    c.push("update".to_string());
    c.push("--yes".to_string());
    let r = parse(c.as_slice());
    assert(r == Some(Cmd::Update { yes: true }));
    let mut d: Vec<String> = Vec::new();
    d.push("Status".to_string());
    let r = parse(d.as_slice());
    assert(r.is_none()) by {
        reveal_strlit("Status");
        reveal_strlit("status");
        reveal_strlit("-h");
        reveal_strlit("--help");
        reveal_strlit("help");
        reveal_strlit("use");
        reveal_strlit("check");
        reveal_strlit("update");
    }
}

}
