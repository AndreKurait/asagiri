use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

fn process_args(command: &[String], args: &[String], entrypoint: &[String], cmd: &[String]) -> (result: Vec<String>)
    ensures
        command@.len() > 0 ==> result@ == command@ + args@,
        command@.len() == 0 && args@.len() > 0 ==> result@ == entrypoint@ + args@,
        command@.len() == 0 && args@.len() == 0 ==> result@ == entrypoint@ + cmd@,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let ep = vec![String::from_str("/ep")];
    let c = vec![String::from_str("c")];
    let a = vec![String::from_str("a")];
    let x = vec![String::from_str("/x")];
    let none: Vec<String> = Vec::new();
    let image = process_args(none.as_slice(), none.as_slice(), ep.as_slice(), c.as_slice());
    assert(image@ == ep@ + c@);
    let replaced_cmd = process_args(none.as_slice(), a.as_slice(), ep.as_slice(), c.as_slice());
    assert(replaced_cmd@ == ep@ + a@);
    let replaced_all = process_args(x.as_slice(), a.as_slice(), ep.as_slice(), c.as_slice());
    assert(replaced_all@ == x@ + a@);
    let command_only = process_args(x.as_slice(), none.as_slice(), ep.as_slice(), c.as_slice());
    assert(command_only@ == x@);
    let nothing = process_args(none.as_slice(), none.as_slice(), none.as_slice(), none.as_slice());
    assert(nothing@.len() == 0);
}

}
