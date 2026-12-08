//! Background loop of the goals module: every tick it expires goals past
//! their deadline and runs pending platform steps (release, refund). Runs only
//! when goals are enabled; stops with the shutdown signal.

use std::sync::Arc;
use std::time::Duration;

use tokio::sync::watch;

use crate::app::Goals;
use crate::clock::unix_now;

/// Pause between ticks. Short enough for the demo's two-minute goals.
pub const TICK_INTERVAL: Duration = Duration::from_secs(20);

pub async fn run(goals: Arc<Goals>, interval: Duration, mut shutdown: watch::Receiver<bool>) {
    tracing::info!(interval_secs = interval.as_secs(), "goals worker started");
    loop {
        if *shutdown.borrow() {
            break;
        }
        goals.tick(unix_now()).await;
        tokio::select! {
            () = tokio::time::sleep(interval) => {}
            changed = shutdown.changed() => {
                if changed.is_err() {
                    // The sender is gone: nobody can ask us to stop any more.
                    tracing::warn!("shutdown channel closed; goals worker stopping");
                    break;
                }
            }
        }
    }
    tracing::info!("goals worker stopped");
}
