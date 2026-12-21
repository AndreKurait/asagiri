//! How `asagiri forge build` is routed once its flags are read: the
//! standalone builder for any of --standalone, --push, --oci-dir, an
//! explicit output, a cache flag, several platforms or an insecure
//! registry; --load added only when a cache flag or an insecure registry
//! is the sole reason and --load is not already given. Proved for every
//! combination by proofs/asagiri-builderswitch-forge-route.rs.

/// `(use_standalone, add_load)` for the flags the scan found.
// One flag per argument: the scan in classify_forge_build finds eight.
#[allow(clippy::too_many_arguments)]
pub(super) fn forge_route(standalone: bool, push: bool, oci_dir: bool, explicit_output: bool, cache: bool, multi_platform: bool, insecure_reg: bool, load: bool) -> (bool, bool) {
    let use_standalone = standalone || push || oci_dir || explicit_output || cache || multi_platform || insecure_reg;
    let add_load = use_standalone && !load && !explicit_output && !push && !oci_dir && !standalone && !multi_platform;
    (use_standalone, add_load)
}
