use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

fn resolve_engine_token(engine: &'static str, created: Option<u64>, trust: TokenTrust, is_system_session0: impl FnOnce() -> bool) -> (result: ProcessInfo)
    requires
        // The Session 0 check may be made only for a denied token: the
        // other three results are proved without ever calling it.
        trust == TokenTrust::Denied ==> is_system_session0.requires(()),
    ensures
        trust == TokenTrust::Trusted ==> result == (ProcessInfo::Known { engine: Some(engine), created }),
        trust == TokenTrust::Untrusted ==> result == (ProcessInfo::Known { engine: None, created }),
        trust == TokenTrust::Gone ==> result == ProcessInfo::Gone,
        trust == TokenTrust::Denied ==> exists|system: bool| #![auto] is_system_session0.ensures((), system)
            && result == (ProcessInfo::Known { engine: if system { Some(engine) } else { None }, created }),
        result != ProcessInfo::Denied,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let system = resolve_engine_token("dockerd.exe", Some(42), TokenTrust::Denied, || -> (r: bool) ensures r { true });
    assert(system == (ProcessInfo::Known { engine: Some("dockerd.exe"), created: Some(42) }));
    let user = resolve_engine_token("Docker Desktop.exe", Some(42), TokenTrust::Denied, || -> (r: bool) ensures !r { false });
    assert(user == (ProcessInfo::Known { engine: None, created: Some(42) }));
    let unknown_time = resolve_engine_token("Docker Desktop.exe", None, TokenTrust::Denied, || -> (r: bool) ensures !r { false });
    assert(unknown_time == (ProcessInfo::Known { engine: None, created: None }));
    // A check that cannot be made at all: the other results never ask it.
    let trusted = resolve_engine_token("Docker Desktop.exe", Some(42), TokenTrust::Trusted, || -> (r: bool) requires false { true });
    assert(trusted == (ProcessInfo::Known { engine: Some("Docker Desktop.exe"), created: Some(42) }));
    let untrusted = resolve_engine_token("Docker Desktop.exe", Some(42), TokenTrust::Untrusted, || -> (r: bool) requires false { true });
    assert(untrusted == (ProcessInfo::Known { engine: None, created: Some(42) }));
    let gone = resolve_engine_token("Docker Desktop.exe", Some(42), TokenTrust::Gone, || -> (r: bool) requires false { true });
    assert(gone == ProcessInfo::Gone);
}

}
