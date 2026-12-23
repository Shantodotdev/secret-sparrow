//! Two clocks: one for dates, one for deadlines.

use nix::time::{ClockId, clock_gettime};
use std::time::{SystemTime, UNIX_EPOCH};

/// The date and time, in milliseconds since 1970. Only for what is stored and shown.
pub fn wall_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|time| i64::try_from(time.as_millis()).ok())
        .unwrap_or(0)
}

/// Milliseconds since the computer started, including sleep. Every deadline uses this clock,
/// because changing the date cannot move it.
pub fn boot_ms() -> i64 {
    clock_gettime(ClockId::CLOCK_BOOTTIME)
        .map(|time| time.tv_sec() * 1_000 + time.tv_nsec() / 1_000_000)
        // Without a clock every deadline counts as passed, so everything locks.
        .unwrap_or(i64::MAX)
}

/// The date at which a deadline on the boot clock passes.
pub fn to_wall(deadline: i64) -> i64 {
    wall_ms().saturating_add(deadline.saturating_sub(boot_ms()))
}
