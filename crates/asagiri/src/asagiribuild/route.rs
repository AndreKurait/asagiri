//! Where a build goes, decided before anything of the build is read. Proved
//! for every choice and every engine answer by
//! proofs/asagiri-asagiribuild-route.rs.

/// Where a build goes, decided before anything of the build is read.
#[derive(Debug, PartialEq)]
pub(super) enum Route {
    /// BuildKit, the build `asagiri build` has always run, given exactly as
    /// typed; `say`: the builder line may be printed (an engine answered or
    /// the build chose BuildKit).
    Buildkit { say: bool },
    /// Forge; `asked`: this build asked for it (flag or
    /// environment) rather than the engine's setting.
    Native { asked: bool },
}

/// The builder for this build, in order: its flag or `ASAGIRI_NATIVE_BUILD`
/// (`choice`), else what the engine says (`engine`: None when it does not
/// answer). Forge asked for with no engine there is BuildKit's
/// build, as before. `engine` is asked only when there is no choice, and
/// `alive` only when the choice is Forge.
pub(super) fn route(choice: Option<crate::builderswitch::Builder>, engine: impl FnOnce() -> Option<crate::builderswitch::Builder>, alive: impl FnOnce() -> bool) -> Route {
    match choice {
        Some(crate::builderswitch::Builder::Buildkit) => Route::Buildkit { say: true },
        Some(crate::builderswitch::Builder::Forge) if alive() => Route::Native { asked: true },
        Some(crate::builderswitch::Builder::Forge) => Route::Buildkit { say: false },
        None => match engine() {
            Some(crate::builderswitch::Builder::Forge) => Route::Native { asked: false },
            Some(crate::builderswitch::Builder::Buildkit) => Route::Buildkit { say: true },
            None => Route::Buildkit { say: false },
        },
    }
}
