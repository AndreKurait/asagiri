//! containerd's rules for a CRI container's process args.

/// The container's OCI process args from the CRI `command` and `args` and
/// the image's `entrypoint` and `cmd`: a CRI command replaces both image
/// parts, CRI args replace only the image cmd.
pub(super) fn process_args(command: &[String], args: &[String], entrypoint: &[String], cmd: &[String]) -> Vec<String> {
    let (first, second) = if !command.is_empty() {
        (command, args)
    } else if !args.is_empty() {
        (entrypoint, args)
    } else {
        (entrypoint, cmd)
    };
    let mut out = Vec::new();
    let mut index = 0;
    while index < first.len() {
        out.push(first[index].clone());
        index += 1;
    }
    index = 0;
    while index < second.len() {
        out.push(second[index].clone());
        index += 1;
    }
    out
}
