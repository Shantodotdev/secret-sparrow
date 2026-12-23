//! `ssp shell`: the user's shell, run like any other command so that its output is masked.

use crate::run::resolve_program;
use std::{ffi::OsString, path::PathBuf};

/// The variable a prompt can show, holding `project/stage`.
pub const SHELL_VAR: &str = "SSP_SHELL";

/// The command for the subshell: `$SHELL` when it is an absolute path to a program, else
/// `/bin/sh`.
pub fn shell_argv() -> Vec<OsString> {
    vec![choose(std::env::var_os("SHELL")).into_os_string()]
}

/// The variable that names what the subshell holds.
pub fn shell_var(project: &str, stage: &str) -> (String, String) {
    (SHELL_VAR.to_owned(), format!("{project}/{stage}"))
}

fn choose(shell: Option<OsString>) -> PathBuf {
    shell
        .filter(|shell| PathBuf::from(shell).is_absolute())
        .and_then(|shell| resolve_program(&shell).ok())
        .unwrap_or_else(|| PathBuf::from("/bin/sh"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shell_that_cannot_be_run_falls_back_to_sh() {
        for shell in [None, Some(""), Some("bash"), Some("/nonexistent/shell"), Some("/etc/passwd")]
        {
            assert_eq!(choose(shell.map(OsString::from)), PathBuf::from("/bin/sh"), "{shell:?}");
        }
        assert_eq!(choose(Some("/bin/bash".into())), PathBuf::from("/bin/bash"));
    }
}
