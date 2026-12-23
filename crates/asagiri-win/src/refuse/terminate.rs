//! Which WSL distro `wsl --terminate` may stop (engine.rs's
//! terminate_asagiri_distro). Proved for every input by
//! proofs/win-refuse-terminate-target.rs.

/// Returns `Some(d)` only when `distro` is Asagiri's dedicated bundled distro
/// (`asagiri_distro`, i.e. `"asagiri"`). Never returns a shared user distro such as
/// Ubuntu so explicit Stop / Stop-on-quit never kills unrelated WSL shells.
pub(crate) fn terminate_target<'a>(distro: Option<&'a str>, asagiri_distro: &str) -> Option<&'a str> {
    match distro {
        Some(d) if d == asagiri_distro => Some(d),
        _ => None,
    }
}
