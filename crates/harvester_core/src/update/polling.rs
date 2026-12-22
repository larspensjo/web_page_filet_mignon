use crate::{ActivityRecord, AppState, Effect, IntakeOrigin, IntakeOutcome, SessionState};
use engine_logging::{engine_info, engine_warn};

pub(super) fn handle_poll_sources_clicked(state: &mut AppState) -> Vec<Effect> {
    if !state.archive_processing_window_available()
        || matches!(
            state.session(),
            SessionState::Finishing | SessionState::Finished
        )
        || state.is_poll_in_progress()
    {
        Vec::new()
    } else if state.start_poll() {
        engine_info!("[source-poll] polling requested");
        state.pre_triage_coordinator.note_poll_started();
        vec![Effect::PollAllSources]
    } else {
        Vec::new()
    }
}

pub(super) fn handle_poll_started(state: &mut AppState, total: usize) -> Vec<Effect> {
    state.set_poll_total(total);
    Vec::new()
}

pub(super) fn handle_source_poll_completed(
    state: &mut AppState,
    source_id: harvester_engine::SourceId,
    urls: Vec<String>,
    kind: harvester_engine::SourceKind,
    parsed: usize,
    dedup_filtered: usize,
) -> Vec<Effect> {
    engine_info!("[source-poll] {} returned {} urls", source_id, urls.len());
    state.record_source_poll(&source_id, urls.len());
    let (mut effects, job_ids, emitted, links) = if state.pipeline_intake_open() {
        let ingest = state.ingest_urls(urls, chrono::Utc::now());
        (
            ingest.effects,
            ingest.enqueued_job_ids,
            ingest.enqueued,
            ingest.outcomes,
        )
    } else {
        // Seen-sets are persisted by the poll worker, so preserve these URLs
        // in reducer-owned runtime state for the next Full run.
        let received = urls.len();
        let links = urls
            .iter()
            .map(|url| (url.clone(), IntakeOutcome::Waiting))
            .collect();
        let preserved = state.add_pending_intake_urls(urls);
        engine_info!(
            "[pending-intake] source={} operation=poll_completed_after_stop received={} preserved={}",
            source_id,
            received,
            preserved
        );
        (Vec::new(), Vec::new(), 0, links)
    };
    state.record_poll_stat(crate::SourcePollStat {
        source_id: source_id.clone(),
        kind,
        parsed,
        dedup_filtered,
        emitted,
        skipped: None,
    });
    state.record_poll_pipeline_jobs(&job_ids);
    effects.extend(record_intake(IntakeOrigin::Source(source_id), links));
    effects
}

/// The record of what happened to offered links, or nothing when none were offered.
pub(super) fn record_intake(
    origin: IntakeOrigin,
    links: Vec<(String, IntakeOutcome)>,
) -> Option<Effect> {
    (!links.is_empty()).then(|| Effect::RecordActivity {
        records: vec![ActivityRecord::Intake { origin, links }],
    })
}

pub(super) fn handle_source_poll_skipped(
    state: &mut AppState,
    source_id: harvester_engine::SourceId,
    kind: harvester_engine::SourceKind,
    reason: String,
) -> Vec<Effect> {
    engine_info!("[source-poll] {} skipped: {}", source_id, reason);
    state.record_poll_stat(crate::SourcePollStat {
        source_id,
        kind,
        parsed: 0,
        dedup_filtered: 0,
        emitted: 0,
        skipped: Some(reason),
    });
    Vec::new()
}

pub(super) fn handle_source_poll_failed(
    state: &mut AppState,
    source_id: harvester_engine::SourceId,
    error: String,
) -> Vec<Effect> {
    engine_warn!("[source-poll] {} failed: {}", source_id, error);
    state.record_source_error(&source_id, error);
    Vec::new()
}

pub(super) fn handle_all_sources_poll_ended(state: &mut AppState) -> Vec<Effect> {
    state.end_poll();
    state.pre_triage_coordinator.note_poll_sources_ended();
    Vec::new()
}
