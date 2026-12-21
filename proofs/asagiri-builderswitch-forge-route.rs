use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

fn forge_route(standalone: bool, push: bool, oci_dir: bool, explicit_output: bool, cache: bool, multi_platform: bool, insecure_reg: bool, load: bool) -> (result: (bool, bool))
    ensures
        // The standalone builder exactly when one of its seven reasons is given.
        result.0 == (standalone || push || oci_dir || explicit_output || cache || multi_platform || insecure_reg),
        // --load is only ever added to a standalone build.
        result.1 ==> result.0,
        // --load is added exactly when a cache flag or an insecure registry is
        // the only reason for the standalone builder and --load is not given.
        result.1 == ((cache || insecure_reg) && !load && !standalone && !push && !oci_dir && !explicit_output && !multi_platform),
        // An explicit --load is never doubled.
        load ==> !result.1,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let plain = forge_route(false, false, false, false, false, false, false, false);
    assert(plain == (false, false));
    let cache = forge_route(false, false, false, false, true, false, false, false);
    assert(cache == (true, true));
    let insecure = forge_route(false, false, false, false, false, false, true, false);
    assert(insecure == (true, true));
    let cache_loaded = forge_route(false, false, false, false, true, false, false, true);
    assert(cache_loaded == (true, false));
    let cache_pushed = forge_route(false, true, false, false, true, false, false, false);
    assert(cache_pushed == (true, false));
    let standalone = forge_route(true, false, false, false, false, false, false, false);
    assert(standalone == (true, false));
    let multi = forge_route(false, false, false, false, true, true, false, false);
    assert(multi == (true, false));
    let output = forge_route(false, false, false, true, false, false, true, false);
    assert(output == (true, false));
    let oci = forge_route(false, false, true, false, false, false, false, false);
    assert(oci == (true, false));
    let load_only = forge_route(false, false, false, false, false, false, false, true);
    assert(load_only == (false, false));
}

}
