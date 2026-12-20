//! What every test that runs the `asagiri` binary shares.

use std::path::Path;
use std::process::Command;

/// Gives a `asagiri` this test starts a Asagiri Share sign-in file of its own,
/// under the test's folder, so it can never read or sign out the person's
/// (the binary isn't built for tests, so share.rs's own guard is off there).
pub fn own_sign_in<'a>(cmd: &'a mut Command, dir: &Path) -> &'a mut Command {
    cmd.env("ASAGIRI_SHARE_CONFIG", dir.join("share.json"))
}
