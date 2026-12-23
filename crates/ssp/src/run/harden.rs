//! Keeping other programs out of the memory of `ssp`.

use super::RunError;

/// Switches off core dumps and debugger attach, and fails when a debugger is already attached.
/// Release builds only. Call it before any value is received.
///
/// A process that is not dumpable writes no core file, so the core size limit is left alone: the
/// child would inherit a limit of zero, and an unprivileged process cannot raise it again. The
/// dumpable flag is reset when the child's program starts.
pub fn harden() -> Result<(), RunError> {
    if cfg!(debug_assertions) {
        return Ok(());
    }

    secmem_proc::components::disable_tracing_prctl()
        .and_then(|()| secmem_proc::components::check_tracer_procfs())
        .map_err(|error| {
            RunError::System("protect the process", std::io::Error::other(error.to_string()))
        })
}
