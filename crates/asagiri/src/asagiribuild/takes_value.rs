//! The flags the native builder reads that take a value. Proved with
//! `dockerfile_on_stdin` by proofs/asagiri-asagiribuild-dockerfile-on-stdin.rs.

/// The flags the native builder reads that take a value.
pub(crate) fn takes_value(name: &str) -> bool {
    name == "-t"
        || name == "--tag"
        || name == "-f"
        || name == "--file"
        || name == "--build-arg"
        || name == "--target"
        || name == "--label"
        || name == "--platform"
        || name == "--progress"
        || name == "--iidfile"
        || name == "--secret"
        || name == "--ssh"
        || name == "--build-context"
        || name == "-o"
        || name == "--output"
        || name == "--network"
        || name == "--allow"
        || name == "--shm-size"
        || name == "--ulimit"
        || name == "--no-cache-filter"
}
