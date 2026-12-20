//! Entrypoint and Cmd of a new container, by Docker's rules (moby's
//! `daemon/create.go`, `merge`): an empty Cmd counts as none, so `"Cmd": []`
//! takes the image's Cmd like a missing one does (Testcontainers sends `[]`
//! for its Ryuk container). Only a non-empty Entrypoint drops the image's
//! Cmd; a missing one keeps the image's Entrypoint, an empty one clears it.
//! `--entrypoint=` and `--entrypoint ""` reach here as `[""]`: Docker counts
//! that as given, so the image's Cmd is dropped, then clears it, so only the
//! request's Cmd runs, and with none there is nothing to run (None). Kept as
//! `[""]`, the empty name was looked up on PATH and came back as the first
//! PATH directory. An image built with `ENTRYPOINT [""]` holds `[""]` too:
//! Docker clears it after taking the image's, so the Cmd runs alone. `copy`
//! is the parent's copy of an image's word list.

pub(super) fn command_words(entrypoint: Option<Vec<String>>, cmd: Option<Vec<String>>, image_entrypoint: &[String], image_cmd: &[String], copy: impl Fn(&[String]) -> Vec<String>) -> Option<(Vec<String>, Vec<String>)> {
    let mut cmd = cmd.unwrap_or_default();
    let entrypoint = match entrypoint {
        Some(e) if !e.is_empty() => e,
        e => {
            if cmd.is_empty() {
                cmd = copy(image_cmd);
            }
            match e {
                Some(e) => e,
                None => copy(image_entrypoint),
            }
        }
    };
    let reset = entrypoint.len() == 1 && entrypoint[0].is_empty();
    if !reset {
        return Some((entrypoint, cmd));
    }
    if cmd.is_empty() {
        return None;
    }
    Some((Vec::new(), cmd))
}
