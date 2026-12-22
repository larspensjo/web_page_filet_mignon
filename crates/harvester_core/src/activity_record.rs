//! What the reducer decided about links and downloads, for the private source
//! record. The host adds the time and the run name when it writes them.

use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ActivityRecord {
    RunStarted {
        run_id: u64,
    },
    RunEnded {
        run_id: u64,
        outcome: RunEndOutcome,
    },
    Intake {
        origin: IntakeOrigin,
        links: Vec<(String, IntakeOutcome)>,
    },
    Download {
        url: String,
        /// Set only when redirects led somewhere else.
        final_url: Option<String>,
        outcome: DownloadOutcome,
    },
    /// Harvester's own readability filter, before any AI rating.
    Text {
        url: String,
        usable: bool,
        reasons: Vec<crate::FilterReason>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RunEndOutcome {
    Finished,
    Stopped,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IntakeOrigin {
    Source(harvester_engine::SourceId),
    /// Kept from a run that ended before it could download the link.
    EarlierRun,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum IntakeOutcome {
    Queued,
    AlreadyKnown,
    Blocked,
    /// The run was already stopping, so the link waits for the next one.
    Waiting,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DownloadOutcome {
    Saved { words: Option<u32> },
    Failed { reason: String },
    Cancelled,
    Deferred,
}
