//! Wall clock in unix seconds, shared by the modules that check timestamps
//! (signed profile edits, goal deadlines).

use std::time::{SystemTime, UNIX_EPOCH};

/// Seconds since the Unix epoch. A clock before 1970 reads as 0, which makes
/// every signature stale and no deadline pass, instead of crashing.
pub fn unix_now() -> i64 {
    match SystemTime::now().duration_since(UNIX_EPOCH) {
        Ok(elapsed) => i64::try_from(elapsed.as_secs()).unwrap_or(i64::MAX),
        Err(err) => {
            tracing::error!(error = %err, "system clock is before 1970");
            0
        }
    }
}
