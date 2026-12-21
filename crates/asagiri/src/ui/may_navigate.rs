//! Whether the Mac or Linux window may go to `url`: only the page itself,
//! in the one load the host just started (`host_load`), into the main
//! frame, from memory (`about:blank`). A link, a dropped file, a form or a
//! script sending the window elsewhere is cancelled, as Windows' page.rs
//! may_navigate does; links open through the "open" command instead.
//! Proved for every address by proofs/asagiri-ui-may-navigate.rs.

pub(super) fn may_navigate(host_load: bool, main_frame: bool, url: &str) -> bool {
    host_load && main_frame && url == "about:blank"
}
