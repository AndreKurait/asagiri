//! docker's arguments for a build whose Dockerfile was read here from a
//! path that cannot be read twice. Proved for every argument list by
//! proofs/asagiri-asagiribuild-dockerfile-on-stdin.rs.

/// `rest` with the `-f`/`--file` naming `path` given as `-` (the text
/// goes on docker's stdin): `--file=<path>` becomes `--file=-`, the
/// `<path>` after `-f` or `--file` becomes `-`. Everything else as given,
/// the value of a flag that `takes_value` (a tag spelled like the path)
/// included.
pub(super) fn dockerfile_on_stdin(rest: &[String], path: &str, takes_value: impl Fn(&str) -> bool) -> Vec<String> {
    let flag = "--file=".as_bytes();
    let want = path.as_bytes();
    let mut out = Vec::with_capacity(rest.len());
    let mut i = 0;
    while i < rest.len() {
        let a = &rest[i];
        i += 1;
        // `a` is `--file=` and then exactly `path`.
        let bytes = a.as_str().as_bytes();
        let mut same = bytes.len() >= flag.len() && bytes.len() - flag.len() == want.len();
        let mut k = 0;
        while same && k < bytes.len() {
            same = if k < flag.len() { bytes[k] == flag[k] } else { bytes[k] == want[k - flag.len()] };
            k += 1;
        }
        if same {
            out.push("--file=-".to_owned());
        } else if (a.as_str() == "-f" || a.as_str() == "--file") && i < rest.len() && rest[i].as_str() == path {
            out.push(a.clone());
            out.push("-".to_owned());
            i += 1;
        } else {
            out.push(a.clone());
            if takes_value(a.as_str()) && i < rest.len() {
                out.push(rest[i].clone());
                i += 1;
            }
        }
    }
    out
}
