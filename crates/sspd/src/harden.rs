//! Switching off the usual ways another process of the same user reads this one's memory.

use nix::sys::stat::{Mode, umask};

/// Turns off core dumps and debugger attach, refuses to run under a tracer, and makes new files
/// private. Call it first in `main`, before any secret exists.
///
/// Debug builds do nothing, so they can be debugged. Fails when a step fails or a tracer is
/// attached; the caller must then stop.
pub fn harden_process() -> Result<(), String> {
    if cfg!(debug_assertions) {
        return Ok(());
    }

    harden()
}

/// The steps themselves, compiled in every build so that tests cover them.
fn harden() -> Result<(), String> {
    secmem_proc::harden_process()
        .map_err(|error| format!("the process could not be hardened: {error}"))?;
    umask(Mode::S_IRWXG | Mode::S_IRWXO);

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, process::Command};

    const CHILD: &str = "SSP_HARDEN_TEST_CHILD";

    /// Hardening changes the whole process, so it runs in a copy of the test binary.
    #[test]
    fn a_hardened_process_cannot_be_dumped_or_traced() {
        if std::env::var_os(CHILD).is_some() {
            check_in_child();
            return;
        }

        let output = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "harden::tests::a_hardened_process_cannot_be_dumped_or_traced"])
            .arg("--nocapture")
            .env(CHILD, "1")
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&output.stdout);

        assert!(output.status.success(), "{text}{}", String::from_utf8_lossy(&output.stderr));
        assert!(text.contains("hardened child checked"), "{text}");
    }

    fn check_in_child() {
        assert!(nix::sys::prctl::get_dumpable().unwrap());

        harden().unwrap();

        assert!(!nix::sys::prctl::get_dumpable().unwrap());
        let limits = fs::read_to_string("/proc/self/limits").unwrap();
        let core = limits.lines().find(|line| line.starts_with("Max core file size")).unwrap();
        assert_eq!(core.split_whitespace().skip(4).take(2).collect::<Vec<_>>(), ["0", "0"]);
        let status = fs::read_to_string("/proc/self/status").unwrap();
        let mask = status.lines().find(|line| line.starts_with("Umask:")).unwrap();
        assert!(mask.ends_with("0077"), "{mask}");

        println!("hardened child checked");
    }
}
