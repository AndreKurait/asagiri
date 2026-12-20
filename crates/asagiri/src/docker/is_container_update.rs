//! Whose `asagiri update` this is: Asagiri's (alone, with only its own flags,
//! or with `--when-away`) or Docker's (anything else, which names a
//! container). Proved for every argument list by
//! proofs/asagiri-docker-is-container-update.rs.

/// `asagiri update` is two commands. Alone or with `--check` it updates Asagiri;
/// with anything else it is Docker's `update`, which always names a
/// container (`asagiri update --memory 256m web`). `--when-away` (Docker has
/// none) is Asagiri's, with the on or off after it. The `--when-away=` test is
/// `str::starts_with("--when-away=")`, byte by byte.
pub fn is_container_update(args: &[String]) -> bool {
    let mut container = false;
    let mut index = 0usize;
    while index < args.len() {
        let a = args[index].as_str();
        let b = a.as_bytes();
        let when_away_value = b.len() >= 12
            && b[0] == b'-'
            && b[1] == b'-'
            && b[2] == b'w'
            && b[3] == b'h'
            && b[4] == b'e'
            && b[5] == b'n'
            && b[6] == b'-'
            && b[7] == b'a'
            && b[8] == b'w'
            && b[9] == b'a'
            && b[10] == b'y'
            && b[11] == b'=';
        if a == "--when-away" || when_away_value {
            return false;
        }
        let own = a == "--check" || a == "--forge" || a == "-y" || a == "--yes" || a == "-h" || a == "--help";
        if !own {
            container = true;
        }
        index += 1;
    }
    container
}
