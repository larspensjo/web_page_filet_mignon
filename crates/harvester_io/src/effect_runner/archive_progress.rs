use super::ArchiveReceipts;
use crate::archive_publication::{ArchivePublication, ArchivePublicationObserver, PublishStep};
use engine_logging::engine_warn;
use harvester_core::{morning_archive::PreviousArchiveDisposition, Msg};
use harvester_engine::{ArchiveWindow, PreparedArchive};
use std::{
    path::Path,
    sync::{Arc, Mutex},
    time::Instant,
};

/// Covers quiet work before the first file read and after the last progress message.
pub(super) struct PreparationJob {
    receipts: Arc<Mutex<ArchiveReceipts>>,
    request_id: u64,
}

impl PreparationJob {
    pub(super) fn start(receipts: Arc<Mutex<ArchiveReceipts>>, request_id: u64) -> Self {
        receipts
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .preparing = Some(request_id);
        Self {
            receipts,
            request_id,
        }
    }
}

impl Drop for PreparationJob {
    fn drop(&mut self) {
        let mut receipts = self
            .receipts
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if receipts.preparing == Some(self.request_id) {
            receipts.preparing = None;
        }
    }
}

pub(super) struct PublicationProgress {
    pub request_id: u64,
    pub last_step_at: Instant,
    pub can_still_publish: bool,
    pub previous: Option<ArchivePublication>,
}

/// Owns the interval during which a worker can still replace the target.
pub(super) struct PublicationJob {
    receipts: Arc<Mutex<ArchiveReceipts>>,
    request_id: u64,
    observer: Option<ArchivePublicationObserver>,
}

impl PublicationJob {
    pub(super) fn start(
        receipts: Arc<Mutex<ArchiveReceipts>>,
        request_id: u64,
        observer: Option<ArchivePublicationObserver>,
    ) -> Self {
        receipts
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .publication = Some(PublicationProgress {
            request_id,
            last_step_at: Instant::now(),
            can_still_publish: true,
            previous: None,
        });
        Self {
            receipts,
            request_id,
            observer,
        }
    }

    pub(super) fn observe(&self, step: PublishStep, publication: &ArchivePublication) {
        self.update(|progress| match step {
            PublishStep::KeptPrevious => progress.previous = Some(publication.clone()),
            PublishStep::ReplacedTarget => progress.can_still_publish = false,
            _ => {}
        });
        if let Some(observer) = &self.observer {
            observer(step);
        }
    }

    fn update(&self, update: impl FnOnce(&mut PublicationProgress)) {
        let mut receipts = self
            .receipts
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(progress) = receipts
            .publication
            .as_mut()
            .filter(|progress| progress.request_id == self.request_id)
        {
            update(progress);
            progress.last_step_at = Instant::now();
        }
    }
}

impl Drop for PublicationJob {
    fn drop(&mut self) {
        self.update(|progress| progress.can_still_publish = false);
    }
}

pub(super) struct PreparedPublication {
    pub request_id: u64,
    pub archive: PreparedArchive,
    pub disposition: PreviousArchiveDisposition,
    pub window: ArchiveWindow,
}

impl PreparedPublication {
    pub(super) fn publish(self, output_dir: &Path, job: PublicationJob) -> Msg {
        let request_id = self.request_id;
        let supersedes = |previous_start| {
            self.window
                .since_utc()
                .zip(previous_start)
                .is_some_and(|(since, previous)| since <= previous)
        };
        let result = self.archive.publish(|target, markdown| {
            crate::archive_publication::publish_archive_observed(
                target,
                markdown.as_bytes(),
                self.disposition,
                |step, publication| job.observe(step, publication),
            )
            .inspect(|_| {
                // The archive is already out, so a failed copy must not change the result.
                if let Err(error) = crate::archive_history::keep_copy(
                    output_dir,
                    target,
                    self.window.until_utc(),
                    markdown.as_bytes(),
                ) {
                    engine_warn!(
                        "[morning-archive] target={} history copy not kept: {error}",
                        target.display()
                    );
                }
            })
        });
        match result {
            Ok((summary, publication)) => Msg::BatchArchivePublished {
                request_id,
                doc_count: summary.doc_count,
                previous_kept: publication.previous_kept,
                previous_superseded: supersedes(publication.previous_since_utc),
            },
            Err(error) => Msg::BatchArchivePublicationFailed {
                request_id,
                reason: error.to_string(),
                previous_kept: error.previous_kept,
                previous_superseded: supersedes(error.previous_since_utc),
            },
        }
    }
}
