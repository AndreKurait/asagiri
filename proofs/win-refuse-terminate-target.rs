use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */
fn terminate_target<'a>(distro: Option<&'a str>, asagiri_distro: &str) -> (result: Option<&'a str>)
    ensures
        result == match distro {
            Some(d) => if d@ == asagiri_distro@ { Some(d) } else { None::<&'a str> },
            None => None::<&'a str>,
        },
        distro.is_none() ==> result.is_none(),
        result.is_some() ==> distro == result && result.unwrap()@ == asagiri_distro@,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let own = terminate_target(Some("asagiri"), "asagiri");
    assert(own == Some("asagiri"));
    let ubuntu = terminate_target(Some("Ubuntu"), "asagiri");
    assert(ubuntu.is_none());
    let versioned = terminate_target(Some("Ubuntu-26.04"), "asagiri");
    assert(versioned.is_none());
    let debian = terminate_target(Some("Debian"), "asagiri");
    assert(debian.is_none());
    let longer = terminate_target(Some("asagiri-linux"), "asagiri");
    assert(longer.is_none());
    let shorter = terminate_target(Some("asagir"), "asagiri");
    assert(shorter.is_none());
    let case = terminate_target(Some("Asagiri"), "asagiri");
    assert(case.is_none());
    let empty = terminate_target(Some(""), "asagiri");
    assert(empty.is_none());
    let none = terminate_target(None, "asagiri");
    assert(none.is_none());
}

}
