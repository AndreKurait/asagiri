use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

fn flags_problem(stdin: bool, stdout: bool, stderr: bool, tty: bool) -> (result: Option<FlagProblem>)
    ensures
        (!stdin && !stdout && !stderr) ==> result == Some(FlagProblem::NoStream),
        ((stdin || stdout || stderr) && tty && stderr) ==> result == Some(FlagProblem::TtyAndStderr),
        ((stdin || stdout || stderr) && !(tty && stderr)) ==> result == None::<FlagProblem>,
        result == None::<FlagProblem> <==> ((stdin || stdout || stderr) && !(tty && stderr)),
{
/* EXECUTABLE_BODY */
}

fn main() {
    let nothing = flags_problem(false, false, false, false);
    assert(nothing == Some(FlagProblem::NoStream));
    let tty_only = flags_problem(false, false, false, true);
    assert(tty_only == Some(FlagProblem::NoStream));
    let all = flags_problem(true, true, true, true);
    assert(all == Some(FlagProblem::TtyAndStderr));
    let stderr_tty = flags_problem(false, false, true, true);
    assert(stderr_tty == Some(FlagProblem::TtyAndStderr));
    let tty_out = flags_problem(true, true, false, true);
    assert(tty_out == None::<FlagProblem>);
    let stdin_only = flags_problem(true, false, false, false);
    assert(stdin_only == None::<FlagProblem>);
    let stdout_only = flags_problem(false, true, false, false);
    assert(stdout_only == None::<FlagProblem>);
    let stderr_plain = flags_problem(false, false, true, false);
    assert(stderr_plain == None::<FlagProblem>);
}

}
