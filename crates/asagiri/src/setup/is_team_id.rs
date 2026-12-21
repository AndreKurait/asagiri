//! Whether a codesign `TeamIdentifier` is an Apple team id: exactly ten bytes,
//! each an uppercase ASCII letter or a digit. Both the parsed team id and the
//! one embedded in the helper's codesign requirement pass this check, so no
//! quote or other byte can enter the `codesign -R` argument.

// The prover reads byte ranges, not `u8::is_ascii_uppercase`/`is_ascii_digit`.
#[allow(clippy::manual_is_ascii_check)]
pub(super) fn is_team_id(team: &[u8]) -> bool {
    if team.len() != 10 {
        return false;
    }
    let mut i = 0;
    while i < team.len() {
        if !matches!(team[i], b'A'..=b'Z' | b'0'..=b'9') {
            return false;
        }
        i += 1;
    }
    true
}
