use vstd::prelude::*;

verus! {

/// The two builders, as `crate::builderswitch::Builder` declares them. A
/// variant added on either side makes the production match or this proof's
/// match fail to compile, so the set of variants cannot drift.
mod builderswitch {
    use vstd::prelude::*;

    verus! {

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum Builder {
        Forge,
        Buildkit,
    }

    }
}

use builderswitch::Builder;

/* EXECUTABLE_ITEMS */

/// Where a build goes once the engine has answered `engine` (None: it did not answer).
spec fn engine_route(engine: Option<Builder>) -> Route {
    match engine {
        Some(Builder::Forge) => Route::Native { asked: false },
        Some(Builder::Buildkit) => Route::Buildkit { say: true },
        None => Route::Buildkit { say: false },
    }
}

fn route(choice: Option<crate::builderswitch::Builder>, engine: impl FnOnce() -> Option<crate::builderswitch::Builder>, alive: impl FnOnce() -> bool) -> (result: Route)
    requires
        // The engine may be asked only when the build made no choice, and
        // `alive` only when it chose Forge: a body that asks either one in
        // another case cannot prove the call's precondition.
        choice == None::<Builder> ==> engine.requires(()),
        choice == Some(Builder::Forge) ==> alive.requires(()),
    ensures
        // BuildKit chosen: BuildKit, the line may be printed.
        choice == Some(Builder::Buildkit) ==> result == (Route::Buildkit { say: true }),
        // Forge chosen: Forge exactly when an engine is alive, else BuildKit with no line.
        choice == Some(Builder::Forge) ==> exists|a: bool| #[trigger] alive.ensures((), a)
            && result == (if a { Route::Native { asked: true } } else { Route::Buildkit { say: false } }),
        // No choice: the engine's answer decides.
        choice == None::<Builder> ==> exists|e: Option<Builder>| #[trigger] engine.ensures((), e) && result == engine_route(e),
        // Forge asked for by the build is only ever reported as asked.
        result == (Route::Native { asked: true }) ==> choice == Some(Builder::Forge),
        result == (Route::Native { asked: false }) ==> choice == None::<Builder>,
{
/* EXECUTABLE_BODY */
}

fn main() {
    // BuildKit chosen: neither question may be asked.
    let r = route(Some(Builder::Buildkit), || -> (r: Option<Builder>) requires false { None }, || -> (r: bool) requires false { true });
    assert(r == (Route::Buildkit { say: true }));
    // Forge chosen, an engine alive; the engine's setting is not asked.
    let r = route(Some(Builder::Forge), || -> (r: Option<Builder>) requires false { None }, || -> (r: bool) ensures r { true });
    assert(r == (Route::Native { asked: true }));
    // Forge chosen, no engine: BuildKit with no line.
    let r = route(Some(Builder::Forge), || -> (r: Option<Builder>) requires false { None }, || -> (r: bool) ensures !r { false });
    assert(r == (Route::Buildkit { say: false }));
    // No choice: the engine says Forge, BuildKit, or nothing; `alive` is not asked.
    let r = route(None, || -> (r: Option<Builder>) ensures r == Some(Builder::Forge) { Some(Builder::Forge) }, || -> (r: bool) requires false { true });
    assert(r == (Route::Native { asked: false }));
    let r = route(None, || -> (r: Option<Builder>) ensures r == Some(Builder::Buildkit) { Some(Builder::Buildkit) }, || -> (r: bool) requires false { true });
    assert(r == (Route::Buildkit { say: true }));
    let r = route(None, || -> (r: Option<Builder>) ensures r == None::<Builder> { None }, || -> (r: bool) requires false { true });
    assert(r == (Route::Buildkit { say: false }));
}

}
