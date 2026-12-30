//! Support for the morning archive contract tests. No real keys and no network.

mod fixture;
mod host;
mod provider;
mod run;

use std::time::Duration;

pub use fixture::Fixture;
pub use host::ContractFixture;
pub use run::{Capture, Run};

pub const CHILD_MARKER: &str = "HARVESTER_ARCHIVE_CONTRACT_ARGS";
const WATCHDOG_TIMEOUT: Duration = Duration::from_secs(2);
pub const PREPARATION_HOLD: Duration = WATCHDOG_TIMEOUT.saturating_add(Duration::from_millis(750));
pub const SINCE: &str = "2026-09-18T00:00:00.123Z";
pub const URL: &str = "https://carry-over.synthetic/article-0";
const CHECKPOINT: &str = ".briefing_checkpoint.ron";
const HISTORY_SEED: &str = "fixture-history-seed.ron";
const REAPPEARED_HISTORY: &[u8] = b"(links_in_store: true)\n";
pub const OTHER_TARGET: &str = "other-target-archive.md";
