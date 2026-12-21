//! For a test that measures something every test of the process shares (its
//! open descriptors, its environment, its address space, the loopback ports
//! it has just let go): it runs again alone, in a process of its own, so the
//! tests running beside it cannot move what it measures. It asserts the same
//! things there; only its neighbours are gone. The pattern of
//! `sshfwd::tests::extra_descriptors_are_closed`, for several tests.

use std::process::{Command, Stdio};

const VAR: &str = "ASAGIRI_TEST_ALONE";

/// `name` is the test's path as the test binary lists it
/// (`bridge::tests::...`). In the test run: runs that one test again, alone,
/// in a new process of this test binary, fails if it failed there or did not
/// run, and returns false (the caller returns). In that process: returns true
/// (the caller goes on with the test itself).
pub(crate) fn rerun(name: &str) -> bool {
    if std::env::var(VAR).is_ok_and(|v| v == name) {
        return true;
    }
    let child = {
        // The new process takes this one's environment as it starts: not
        // while another test has changed a process-wide variable.
        let _env = crate::forge_mgr::TEST_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        Command::new(std::env::current_exe().unwrap())
            .args([name, "--exact", "--test-threads=1", "--nocapture"])
            .env(VAR, name)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap()
    };
    let o = child.wait_with_output().unwrap();
    let out = String::from_utf8_lossy(&o.stdout).into_owned() + &String::from_utf8_lossy(&o.stderr);
    assert!(o.status.success() && out.contains("1 passed"), "{name}, run alone in a process of its own:\n{out}");
    false
}
