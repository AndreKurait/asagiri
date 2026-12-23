//! Whether one `--security-opt` asks for no-new-privileges, as Docker reads
//! it (moby's `parseSecurityOpt`): the bare option, or the key with `=` (or
//! the deprecated `:`) and a value Go's `strconv.ParseBool` reads as true:
//! `1`, `t`, `T`, `TRUE`, `true` or `True`. Proved for every option by
//! proofs/asagiri-engine-asks-no-new-privileges.rs.

pub(super) fn asks_no_new_privileges(option: &str) -> bool {
    // The bare option and `true` (the spellings Asagiri read before), then
    // Go's other true spellings with `=` and with `:`.
    option == "no-new-privileges"
        || option == "no-new-privileges=true"
        || option == "no-new-privileges:true"
        || option == "no-new-privileges=1"
        || option == "no-new-privileges=t"
        || option == "no-new-privileges=T"
        || option == "no-new-privileges=TRUE"
        || option == "no-new-privileges=True"
        || option == "no-new-privileges:1"
        || option == "no-new-privileges:t"
        || option == "no-new-privileges:T"
        || option == "no-new-privileges:TRUE"
        || option == "no-new-privileges:True"
}
