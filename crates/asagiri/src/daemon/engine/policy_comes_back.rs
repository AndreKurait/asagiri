//! Whether a restart policy starts its container when the daemon comes up,
//! or on Start after Stop: `always`, and `unless-stopped` unless the user
//! stopped it (`docker stop`), as Docker's daemon does; never a `--rm`
//! container. Proved for every input by
//! proofs/asagiri-engine-policy-comes-back.rs.

pub(super) fn policy_comes_back(policy: &str, stopped_by_user: bool, auto_remove: bool) -> bool {
    (policy == "always" || (policy == "unless-stopped" && !stopped_by_user)) && !auto_remove
}
