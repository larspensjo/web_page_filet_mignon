use std::path::PathBuf;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    mpsc, Arc, RwLock,
};
use std::time::Instant;

use engine_logging::{engine_info, engine_warn};
use harvester_core::Msg;
use harvester_engine::llm::PromptRegistry;
use harvester_engine::{ArticleScanProgress, TriageLoadEntry};

/// Execute a single pre-triage article load in the calling thread.
///
/// Batching and quiet-period policy are handled by the reducer-owned
/// `PreTriageRefreshCoordinator`; this function is pure IO.
#[allow(clippy::too_many_arguments)]
pub(super) fn run_triage_refresh_load(
    index: Arc<std::sync::Mutex<harvester_engine::CorpusScanIndex>>,
    reset_requested: Arc<AtomicBool>,
    held: Vec<harvester_engine::HeldArticle>,
    request_id: u64,
    ordered_entries: Vec<TriageLoadEntry>,
    since_utc: Option<chrono::DateTime<chrono::Utc>>,
    membership: harvester_engine::MorningMembership,
    msg_tx: mpsc::Sender<Msg>,
    output_dir: PathBuf,
    registry: Arc<RwLock<PromptRegistry>>,
    max_input_bytes: usize,
) {
    let load_started = Instant::now();
    let progress_tx = msg_tx.clone();
    let mut last_progress: Option<ArticleScanProgress> = None;
    engine_info!(
        "[pre-triage-refresh] load start request_id={} urls={}",
        request_id,
        ordered_entries.len(),
    );

    let guard = registry
        .read()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let mut index = index
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if reset_requested.swap(false, Ordering::AcqRel) {
        index.clear();
    }
    match index.load_delta(
        &output_dir,
        max_input_bytes,
        &guard,
        &ordered_entries,
        since_utc,
        &membership,
        &held,
        Some(request_id),
        |progress| {
            last_progress = Some(progress);
            let should_emit = progress.files_scanned == 1
                || progress.files_scanned == progress.files_total
                || progress.files_scanned % 25 == 0;
            if !should_emit {
                return;
            }

            let _ = progress_tx.send(Msg::TriageArticlesLoadProgress {
                request_id,
                files_scanned: progress.files_scanned,
                files_total: progress.files_total,
            });
        },
    ) {
        Ok((delta, stats)) => {
            engine_info!("[corpus-index] request_id={} files={} reused={} read={} reprepared={} removed={} budget={} elapsed_ms={}",
                request_id, stats.files, stats.reused, stats.read, stats.reprepared, stats.removed,
                delta.preparation_budget, load_started.elapsed().as_millis());
            let _ = msg_tx.send(Msg::SavedArticlesLoaded {
                request_id,
                articles: index.article_metadata(),
            });
            let _ = msg_tx.send(Msg::TriageArticlesLoaded { request_id, delta });
        }
        Err(reason) => {
            let (files_scanned, files_total) = last_progress
                .map(|progress| (progress.files_scanned, progress.files_total))
                .unwrap_or((0, 0));
            engine_warn!(
                "[pre-triage-refresh] load failed request_id={} urls={} files_scanned={} files_total={} elapsed_ms={} reason={}",
                request_id,
                ordered_entries.len(),
                files_scanned,
                files_total,
                load_started.elapsed().as_millis(),
                reason
            );
            let _ = msg_tx.send(Msg::TriageArticlesLoadFailed { request_id, reason });
        }
    }
}
