use super::archive;
use crate::morning_archive::{
    morning_block_reason, resolve_window, target_key, BatchArchiveOutcome,
    BatchArchiveReason as Reason, BatchArchiveStatus as Status, BriefingCheckpoint,
    CheckpointWrite, ExternalArchiveTarget, FailedStage, GateFacts, LeftOutArticle,
    PortfolioRecord, ResolvedWindow, TargetObservation, WaitingArticle, ARTICLE_UNAVAILABLE,
};
use crate::{AppState, Effect, StartupInputOutcome};
use chrono::{DateTime, Utc};
use engine_logging::{engine_info, engine_warn};
use harvester_engine::{archive_url_key, ArchiveWindow};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct MorningArchive {
    target: PathBuf,
    target_key: String,
    loaded: Option<BriefingCheckpoint>,
    observed: Option<(TargetObservation, DateTime<Utc>)>,
    previous_until_utc: Option<DateTime<Utc>>,
    window: Option<ResolvedWindow>,
    membership: harvester_engine::MorningMembership,
    waiting_urls: Vec<String>,
    ready: bool,
    pending: Option<(u64, SavePurpose)>,
    preparing: Option<(u64, BatchArchiveOutcome)>,
    publishing: Option<(u64, BatchArchiveOutcome)>,
    outcome: Option<BatchArchiveOutcome>,
    interrupted: bool,
    failures: HashMap<String, Vec<FailedStage>>,
    // Keep stage names until the export request supplies the exact age cutoff.
    waiting: HashMap<String, Vec<FailedStage>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum SavePurpose {
    Startup,
    NothingNew(BatchArchiveOutcome),
    Intent {
        request: Box<Effect>,
        outcome: BatchArchiveOutcome,
    },
    Completion(BatchArchiveOutcome),
}

impl AppState {
    /// The host can start intake after the resolved window is durable.
    pub fn batch_archive_window_ready(&self) -> bool {
        self.morning_archive
            .as_ref()
            .is_some_and(|morning| morning.ready)
    }

    pub fn batch_archive_outcome(&self) -> Option<&BatchArchiveOutcome> {
        self.morning_archive.as_ref()?.outcome.as_ref()
    }

    pub fn batch_archive_since_utc(&self) -> Option<DateTime<Utc>> {
        Some(self.morning_archive.as_ref()?.window.as_ref()?.since_utc)
    }

    pub fn batch_archive_previous_until_utc(&self) -> Option<DateTime<Utc>> {
        self.morning_archive.as_ref()?.previous_until_utc
    }

    /// Preparation alone cannot replace the target, even if its reply is lost.
    pub fn batch_archive_preparing(&self) -> Option<u64> {
        self.morning_archive
            .as_ref()?
            .preparing
            .as_ref()
            .map(|(id, _)| *id)
    }

    /// A worker acknowledgement is outstanding for this publication.
    pub fn batch_archive_publication(&self) -> Option<(u64, ArchiveWindow)> {
        let (request_id, outcome) = self.morning_archive.as_ref()?.publishing.as_ref()?;
        Some((*request_id, outcome.window?))
    }

    pub fn batch_archive_pending_record_save(&self) -> Option<u64> {
        self.morning_archive
            .as_ref()?
            .pending
            .as_ref()
            .map(|(id, _)| *id)
    }

    pub(crate) fn morning_membership(&self) -> &harvester_engine::MorningMembership {
        static EMPTY: std::sync::LazyLock<harvester_engine::MorningMembership> =
            std::sync::LazyLock::new(Default::default);
        self.morning_archive
            .as_ref()
            .map_or(&EMPTY, |morning| &morning.membership)
    }

    pub fn batch_archive_waiting_urls(&self) -> &[String] {
        self.morning_archive
            .as_ref()
            .filter(|m| {
                m.outcome.as_ref().is_some_and(|outcome| {
                    matches!(outcome.status, Status::Exported | Status::NothingNew)
                })
            })
            .map_or(&[], |m| &m.waiting_urls)
    }

    pub fn batch_archive_failed_sources(&self) -> usize {
        self.run_poll_counts().1
    }

    pub fn batch_archive_source_failures(&self) -> &[(String, String)] {
        self.run_progress()
            .map_or(&[], |run| run.source_failures.as_slice())
    }

    pub(crate) fn archive_processing_window_available(&self) -> bool {
        self.morning_archive.is_none() || self.batch_archive_window_ready()
    }
}

impl MorningArchive {
    #[cfg(test)]
    pub(super) fn resolved_record(&self) -> &PortfolioRecord {
        &self.window.as_ref().unwrap().record
    }

    pub(crate) fn start_run(&mut self) {
        self.failures.clear();
        self.waiting.clear();
    }

    pub(crate) fn note_failure(&mut self, url: &str, stage: FailedStage) {
        let key = archive_url_key(url);
        let stages = self
            .failures
            .entry(key.clone())
            .or_insert_with(|| self.waiting.remove(&key).unwrap_or_default());
        Self::insert_stage(stages, stage);
    }

    pub(super) fn note_result(
        &mut self,
        url: &str,
        stage: FailedStage,
        result: &crate::LlmResultKind,
        failed: bool,
    ) {
        if !failed {
            if matches!(result, crate::LlmResultKind::Success { .. }) {
                let key = archive_url_key(url);
                if let Some(stages) = self.waiting.get_mut(&key) {
                    stages.retain(|waiting| *waiting != stage);
                    if stages.is_empty() {
                        self.waiting.remove(&key);
                    }
                }
            }
            return;
        }
        if matches!(result, crate::LlmResultKind::SystemFailure { .. }) {
            let key = archive_url_key(url);
            if !self.failures.contains_key(&key) {
                Self::insert_stage(self.waiting.entry(key).or_default(), stage);
                return;
            }
        }
        self.note_failure(url, stage);
    }

    fn insert_stage(stages: &mut Vec<FailedStage>, stage: FailedStage) {
        if let Err(index) = stages.binary_search(&stage) {
            stages.insert(index, stage);
        }
    }
}

pub(super) fn configure(state: &mut AppState, target: PathBuf) -> Vec<Effect> {
    if state.morning_archive.is_some() {
        return Vec::new();
    }
    let reload_checkpoint = state.restored_checkpoint_ready;
    state.startup_inputs.checkpoint = StartupInputOutcome::Pending;
    state.restored_checkpoint_ready = false;
    state.morning_archive = Some(MorningArchive {
        target: target.clone(),
        target_key: target_key(&target),
        loaded: None,
        observed: None,
        previous_until_utc: None,
        window: None,
        membership: Default::default(),
        waiting_urls: Vec::new(),
        pending: None,
        preparing: None,
        publishing: None,
        outcome: None,
        ready: false,
        interrupted: false,
        failures: HashMap::new(),
        waiting: HashMap::new(),
    });
    let mut effects = vec![Effect::ObserveArchiveTarget { target }];
    if reload_checkpoint {
        effects.push(Effect::LoadBriefingCheckpoint);
    }
    effects
}

pub(super) fn checkpoint_loaded(
    state: &mut AppState,
    checkpoint: BriefingCheckpoint,
) -> Vec<Effect> {
    let morning = state.morning_archive.as_mut().expect("configured morning");
    if morning.window.is_some() || morning.outcome.is_some() {
        return Vec::new();
    }
    morning.loaded = Some(checkpoint);
    try_resolve(state)
}

pub(super) fn checkpoint_load_failed(state: &mut AppState, reason: &str) {
    let morning = state.morning_archive.as_mut().expect("configured morning");
    if morning.window.is_some() || morning.outcome.is_some() {
        return;
    }
    engine_warn!(
        "[morning-archive] target={} reason=record_unreadable checkpoint_error={reason}",
        morning.target.display()
    );
    morning.loaded = None;
    morning.observed = None;
    morning.outcome = Some(outcome(
        Status::CycleFailed,
        Some(Reason::RecordUnreadable),
        0,
        None,
    ));
    state.startup_inputs.checkpoint = StartupInputOutcome::Failed;
}

pub(super) fn observed(
    state: &mut AppState,
    target: &Path,
    observation: TargetObservation,
    now: DateTime<Utc>,
) -> Vec<Effect> {
    let Some(morning) = state
        .morning_archive
        .as_mut()
        .filter(|morning| morning.target == target)
    else {
        return Vec::new();
    };
    if morning.window.is_some() || morning.outcome.is_some() {
        return Vec::new();
    }
    if let crate::morning_archive::ObservedArchive::Present { index, .. } = observation.archive {
        morning.previous_until_utc = index.window_until();
    }
    morning.observed = Some((observation, now));
    try_resolve(state)
}

fn try_resolve(state: &mut AppState) -> Vec<Effect> {
    let morning = state.morning_archive.as_mut().expect("configured morning");
    let (Some(checkpoint), Some((observation, now))) = (&morning.loaded, &morning.observed) else {
        return Vec::new();
    };
    let resolved = match resolve_window(checkpoint, &morning.target_key, observation, *now) {
        Ok(resolved) => resolved,
        Err(reason) => {
            engine_warn!(
                "[morning-archive] target={} unresolved reason={} sidecar={:?}",
                morning.target.display(),
                reason.as_str(),
                observation.sidecar
            );
            morning.outcome = Some(outcome(Status::UsageError, Some(reason), 0, None));
            state.startup_inputs.checkpoint = StartupInputOutcome::Failed;
            return Vec::new();
        }
    };
    let previous = checkpoint.portfolio.get(&morning.target_key);
    let record = &resolved.record;
    let must_save = previous != Some(record) || resolved.checkpoint_advance.is_some();
    engine_info!(
        "[morning-archive] target={} R={:?} L={:?} P={:?} E={:?} tracked={} prior_P={:?} pending_tracked={} sidecar={:?} disposition={:?}",
        morning.target.display(), record.window_start_utc, record.last_archive_until_utc,
        record.pending_until_utc, record.consumer_confirmed_until_utc, record.confirmation_tracked,
        previous.and_then(|r| r.pending_until_utc), previous.is_some_and(|r| r.pending_under_tracking),
        resolved.sidecar_status,
        resolved.disposition
    );
    let advance = resolved.checkpoint_advance;
    let record = resolved.record.clone();
    morning.membership = harvester_engine::MorningMembership {
        carried: record
            .waiting
            .iter()
            .map(|(url, item)| (url.clone(), item.fetched_utc))
            .collect(),
        confirmed_undated: record.confirmed_undated.clone(),
    };
    morning.window = Some(resolved);
    morning.loaded = None;
    morning.observed = None;
    if must_save {
        vec![save_record(
            state,
            record,
            advance.map_or(CheckpointWrite::Unchanged, CheckpointWrite::AdvanceTo),
            SavePurpose::Startup,
        )]
    } else {
        window_ready(state);
        Vec::new()
    }
}

fn window_ready(state: &mut AppState) {
    let morning = state.morning_archive.as_mut().expect("configured morning");
    let since = morning
        .window
        .as_ref()
        .expect("resolved before ready")
        .since_utc;
    morning.ready = true;
    state.set_briefing_since_utc(Some(since));
    state.startup_inputs.checkpoint = StartupInputOutcome::Loaded;
    state.restored_checkpoint_ready = true;
    state.clear_briefing_checkpoint_save_tracking();
    state.mark_dirty();
}

fn save_record(
    state: &mut AppState,
    record: PortfolioRecord,
    checkpoint: CheckpointWrite,
    purpose: SavePurpose,
) -> Effect {
    let save_id = state.allocate_next_briefing_checkpoint_save_id();
    let morning = state.morning_archive.as_mut().expect("configured morning");
    debug_assert!(morning.pending.is_none());
    // Each intent becomes the basis for the following worker reply.
    if matches!(purpose, SavePurpose::Intent { .. }) {
        morning.window.as_mut().expect("ready window").record = record.clone();
    }
    morning.pending = Some((save_id, purpose));
    Effect::SavePortfolioRecord {
        save_id,
        target_key: morning.target_key.clone(),
        record,
        checkpoint,
    }
}

pub(super) fn record_saved(
    state: &mut AppState,
    save_id: u64,
    result: Result<(), String>,
) -> Vec<Effect> {
    let runtime_state_withheld = state.runtime_state_unavailable_notice().is_some();
    let Some(morning) = state.morning_archive.as_mut() else {
        return Vec::new();
    };
    if !morning
        .pending
        .as_ref()
        .is_some_and(|(pending, _)| *pending == save_id)
    {
        return Vec::new();
    }
    let (_, purpose) = morning.pending.take().expect("matched save");
    if let Err(error) = &result {
        engine_warn!(
            "[morning-archive] target={} save_id={save_id} record write failed reason={error}",
            morning.target.display()
        );
    }
    match (purpose, result.is_ok()) {
        (SavePurpose::Startup, true) => {
            let advance = morning.window.as_ref().and_then(|w| w.checkpoint_advance);
            window_ready(state);
            if let Some(since) = advance {
                return super::signal_candidate::checkpoint_saved(
                    state,
                    crate::ExclusionWindow {
                        since_utc: Some(since),
                    },
                    "reconciliation",
                    save_id,
                );
            }
        }
        (SavePurpose::Startup, false) => {
            state.startup_inputs.checkpoint = StartupInputOutcome::Failed;
            morning.outcome = Some(outcome(
                Status::CycleFailed,
                Some(Reason::RecordNotSaved),
                0,
                None,
            ));
        }
        (SavePurpose::NothingNew(mut result), saved) => {
            if !saved {
                result.status = Status::CycleFailed;
                result.reason = Some(Reason::RecordNotSaved);
                result.left_out.clear();
            }
            morning.outcome = Some(result);
        }
        (
            SavePurpose::Intent {
                request,
                outcome: mut result,
            },
            saved,
        ) => {
            let blocked = if morning.interrupted {
                Some(Reason::Interrupted)
            } else if runtime_state_withheld {
                Some(Reason::RuntimeStateUnreadable)
            } else {
                None
            };
            if blocked.is_some() || !saved {
                result.status = if blocked.is_some() {
                    Status::CycleFailed
                } else {
                    Status::ExportFailed
                };
                result.reason = Some(blocked.unwrap_or(Reason::RecordNotSaved));
                result.left_out.clear();
                morning.outcome = Some(result);
                if let Effect::PublishPreparedArchive { request_id } = *request {
                    finish_without_publication(state, request_id);
                }
            } else {
                match *request {
                    Effect::ArchiveRequested { request_id, .. } => {
                        morning.preparing = Some((request_id, result));
                        return archive::begin_export(state, request_id, *request);
                    }
                    Effect::PublishPreparedArchive { request_id } => {
                        morning.publishing = Some((request_id, result));
                        return vec![*request];
                    }
                    _ => unreachable!(),
                }
            }
        }
        (SavePurpose::Completion(mut result), saved) => {
            if !saved {
                result.reason = Some(Reason::CheckpointNotSaved);
            }
            let until = result.window.expect("publication window").until_utc();
            morning.outcome = Some(result);
            if saved {
                return super::signal_candidate::checkpoint_saved(
                    state,
                    crate::ExclusionWindow {
                        since_utc: Some(until),
                    },
                    "publication",
                    save_id,
                );
            }
        }
    }
    Vec::new()
}

pub(super) fn interrupt(state: &mut AppState) {
    if let Some(morning) = &mut state.morning_archive {
        morning.interrupted = true;
    }
}

fn outcome(
    status: Status,
    reason: Option<Reason>,
    failed_sources: usize,
    window: Option<ArchiveWindow>,
) -> BatchArchiveOutcome {
    BatchArchiveOutcome {
        status,
        reason,
        failed_sources,
        window,
        left_out: Vec::new(),
        path: None,
        doc_count: 0,
        previous_kept: None,
        previous_superseded: false,
    }
}

pub(super) fn request(
    state: &mut AppState,
    request_id: u64,
    submitted_at: DateTime<Utc>,
) -> Vec<Effect> {
    let Some(morning) = &state.morning_archive else {
        return Vec::new();
    };
    if !morning.ready
        || morning.pending.is_some()
        || morning.preparing.is_some()
        || morning.publishing.is_some()
        || morning.outcome.is_some()
        || state.archive_export_in_flight().is_some()
    {
        return Vec::new();
    }
    let resolved = morning.window.as_ref().expect("ready window");
    let window = ArchiveWindow::from_submission(Some(resolved.since_utc), submitted_at);
    let (sources_scanned, failed_sources) = state.run_poll_counts();
    let facts = GateFacts {
        interrupted: morning.interrupted,
        runtime_state_withheld: state.runtime_state_unavailable_notice().is_some(),
        result_store_refused: state.result_store_failure().is_some(),
        readiness: state.startup_readiness(),
        processing_failed: state
            .run_progress()
            .is_some_and(|run| run.processing_failure.is_some()),
        ai_available: state.triage_ai_available(),
        source_registry_failed: state.source_registry_failure().is_some(),
        model_halt: state.model_dispatch_halt(),
        sources_scanned,
        failed_sources,
    };
    if let Some(reason) = morning_block_reason(facts) {
        engine_info!(
            "[morning-archive] target={} gate=blocked reason={}",
            morning.target.display(),
            reason.as_str()
        );
        state.morning_archive.as_mut().unwrap().outcome = Some(outcome(
            Status::CycleFailed,
            Some(reason),
            failed_sources,
            None,
        ));
        return Vec::new();
    }

    let mut record = resolved.record.clone();
    let (mut left_out, waiting_urls) =
        stage_unfinished(state, morning, &mut record, window, submitted_at);
    let target = ExternalArchiveTarget {
        path: morning.target.clone(),
        disposition: resolved.disposition,
        membership: morning.membership.clone(),
    };
    let prepared = archive::prepare_morning_request(state, request_id, target, window, &record);
    let Effect::ArchiveRequested {
        ordered_urls,
        folds,
        ..
    } = &prepared
    else {
        unreachable!()
    };
    let selected = ordered_urls.len();
    stage_carried(state, &mut record, window, ordered_urls, folds);
    left_out.sort_unstable_by(|a, b| a.url.cmp(&b.url));
    engine_info!(
        "[morning-archive] target={} selected={selected} left_out={}",
        morning.target.display(),
        left_out.len()
    );
    for article in &left_out {
        engine_info!(
            "[morning-archive] left_out target={} url={} reason={}",
            morning.target.display(),
            article.url,
            article.reason
        );
    }
    state.morning_archive.as_mut().unwrap().waiting_urls = waiting_urls;
    if selected == 0 {
        let mut result = outcome(Status::NothingNew, None, failed_sources, None);
        result.left_out = left_out;
        if record.pending_left_out.is_empty()
            && record.pending_waiting.is_empty()
            && record.pending_passed_over.is_empty()
        {
            state.morning_archive.as_mut().unwrap().outcome = Some(result);
            return Vec::new();
        }
        record.commit_articles();
        return vec![save_record(
            state,
            record,
            CheckpointWrite::Unchanged,
            SavePurpose::NothingNew(result),
        )];
    }

    let mut result = outcome(Status::Exported, None, failed_sources, Some(window));
    result.left_out = left_out;
    record.pending_until_utc = Some(window.until_utc());
    record.pending_under_tracking = true;
    vec![save_record(
        state,
        record,
        CheckpointWrite::Unchanged,
        SavePurpose::Intent {
            request: Box::new(prepared),
            outcome: result,
        },
    )]
}

fn stage_unfinished(
    state: &AppState,
    morning: &MorningArchive,
    record: &mut PortfolioRecord,
    window: ArchiveWindow,
    submitted_at: DateTime<Utc>,
) -> (Vec<LeftOutArticle>, Vec<String>) {
    let mut left_out = Vec::new();
    let mut waiting_urls = Vec::new();
    // A pruned article will never reach either processing or selection.
    for (url, carry) in &record.waiting {
        if state.saved_results_for_url(url).is_none() {
            record
                .pending_left_out
                .insert(url.clone(), carry.fetched_utc);
            left_out.push(LeftOutArticle {
                url: url.clone(),
                title: None,
                reason: ARTICLE_UNAVAILABLE.into(),
            });
        }
    }
    for entry in state.saved_results_entries().filter(|entry| {
        entry.is_unsettled(state.briefing_triage_policy())
            && morning.membership.contains(
                window,
                &entry.article.url,
                entry.article.fetched_utc.as_deref(),
            )
    }) {
        let article = &entry.article;
        let key = archive_url_key(&article.url);
        if record.left_out.contains_key(&key) {
            continue;
        }
        let waiting = morning.waiting.get(&key);
        let fetched = omission_date(article.fetched_utc.as_deref());
        // The portfolio may still confirm a previous copy. Keep its document
        // replayable across cache changes unless this run found a content failure.
        if record
            .waiting
            .get(&key)
            .is_some_and(|carry| carry.published_until_utc.is_some())
            && !morning.failures.contains_key(&key)
        {
            continue;
        }
        if waiting.is_some() {
            let carry = record.waiting.get(&key).cloned().unwrap_or(WaitingArticle {
                fetched_utc: fetched,
                first_wait_utc: submitted_at,
                published_until_utc: None,
            });
            let since = carry.fetched_utc.unwrap_or(carry.first_wait_utc);
            if submitted_at - since < chrono::TimeDelta::days(7) {
                record.pending_waiting.insert(key, carry);
                waiting_urls.push(article.url.clone());
                continue;
            }
        }
        let reason = match morning.failures.get(&key).or(waiting) {
            Some(stages) => format!(
                "failed:{}",
                stages
                    .iter()
                    .map(|stage| stage.as_str())
                    .collect::<Vec<_>>()
                    .join("+")
            ),
            None => "not_finished".to_owned(),
        };
        left_out.push(LeftOutArticle {
            url: article.url.clone(),
            title: article.source_title.clone(),
            reason,
        });
        record.pending_left_out.insert(key, fetched);
    }
    (left_out, waiting_urls)
}

fn stage_carried(
    state: &AppState,
    record: &mut PortfolioRecord,
    window: ArchiveWindow,
    ordered_urls: &[String],
    folds: &harvester_engine::ArchiveFoldReport,
) {
    if record.waiting.is_empty() {
        return;
    }
    // A folded member is also represented in the archive. Stage the publication
    // mark only in the intent. Preparation can still report an unavailable URL.
    let represented: std::collections::HashSet<_> = ordered_urls
        .iter()
        .map(|url| archive_url_key(url))
        .chain(
            folds
                .values()
                .flatten()
                .map(|member| archive_url_key(&member.url)),
        )
        .collect();
    for (url, carry) in &record.waiting {
        if record.pending_left_out.contains_key(url) || record.pending_waiting.contains_key(url) {
            continue;
        }
        if represented.contains(url) {
            let mut published = carry.clone();
            published
                .published_until_utc
                .get_or_insert(window.until_utc());
            record.pending_waiting.insert(url.clone(), published);
        } else if state.saved_results_for_url(url).is_some_and(|entry| {
            state
                .morning_membership()
                .contains(window, url, entry.article.fetched_utc.as_deref())
        }) {
            record.pending_passed_over.insert(url.clone());
        }
    }
}

fn omission_date(raw: Option<&str>) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(raw?)
        .ok()
        .map(|date| date.with_timezone(&Utc))
}

fn finish_without_publication(state: &mut AppState, request_id: u64) {
    if state.finish_archive_export(request_id) {
        state.set_archive_export_notice(None);
    }
}

pub(super) fn prepared(
    state: &mut AppState,
    request_id: u64,
    doc_count: usize,
    unavailable: Vec<String>,
) -> Vec<Effect> {
    let Some(morning) = state.morning_archive.as_mut() else {
        return Vec::new();
    };
    let Some((_, mut result)) = morning.preparing.take_if(|(id, _)| *id == request_id) else {
        return Vec::new();
    };
    if morning.interrupted {
        result.status = Status::CycleFailed;
        result.reason = Some(Reason::Interrupted);
        result.left_out.clear();
        morning.outcome = Some(result);
        finish_without_publication(state, request_id);
        return Vec::new();
    }

    let target = morning.target.clone();
    let mut record = morning
        .window
        .as_ref()
        .expect("ready window")
        .record
        .clone();
    for url in unavailable {
        let article = state
            .saved_results_for_url(&url)
            .map(|entry| &entry.article);
        let fetched = omission_date(article.and_then(|article| article.fetched_utc.as_deref()));
        let key = archive_url_key(&url);
        record.pending_waiting.remove(&key);
        record.pending_left_out.insert(key, fetched);
        engine_info!(
            "[morning-archive] left_out target={} url={} reason={ARTICLE_UNAVAILABLE}",
            target.display(),
            url
        );
        result.left_out.push(LeftOutArticle {
            url,
            title: article.and_then(|article| article.source_title.clone()),
            reason: ARTICLE_UNAVAILABLE.into(),
        });
    }
    result.left_out.sort_unstable_by(|a, b| a.url.cmp(&b.url));

    let purpose = if doc_count == 0 {
        finish_without_publication(state, request_id);
        record.commit_articles();
        result.status = Status::NothingNew;
        result.window = None;
        SavePurpose::NothingNew(result)
    } else {
        SavePurpose::Intent {
            request: Box::new(Effect::PublishPreparedArchive { request_id }),
            outcome: result,
        }
    };
    vec![save_record(
        state,
        record,
        CheckpointWrite::Unchanged,
        purpose,
    )]
}

pub(super) fn published(
    state: &mut AppState,
    request_id: u64,
    doc_count: usize,
    previous_kept: Option<PathBuf>,
    previous_superseded: bool,
) -> Vec<Effect> {
    let Some(morning) = state.morning_archive.as_mut() else {
        return Vec::new();
    };
    let Some((_, mut result)) = morning.publishing.take_if(|(id, _)| *id == request_id) else {
        return Vec::new();
    };
    let window = result.window.expect("publication has a window");
    let path = morning.target.clone();
    result.path = Some(path.clone());
    result.doc_count = doc_count;
    result.previous_superseded = previous_kept.is_some() && previous_superseded;
    result.previous_kept = previous_kept;
    let mut record = morning
        .window
        .as_ref()
        .expect("ready window")
        .record
        .clone();
    record.complete_publication(window.until_utc(), record.pending_under_tracking);
    archive::handle_export_completed(state, request_id, &path, doc_count, None);
    vec![save_record(
        state,
        record,
        CheckpointWrite::Set(window.until_utc()),
        SavePurpose::Completion(result),
    )]
}

pub(super) fn publication_failed(
    state: &mut AppState,
    request_id: u64,
    reason: &str,
    previous_kept: Option<PathBuf>,
    previous_superseded: bool,
) -> Vec<Effect> {
    let Some(morning) = state.morning_archive.as_mut() else {
        return Vec::new();
    };
    let Some((_, mut result)) = morning
        .publishing
        .take_if(|(id, _)| *id == request_id)
        .or_else(|| morning.preparing.take_if(|(id, _)| *id == request_id))
    else {
        return Vec::new();
    };
    result.status = Status::ExportFailed;
    result.reason = Some(Reason::ExportWriteFailed);
    result.left_out.clear();
    result.previous_superseded = previous_kept.is_some() && previous_superseded;
    result.previous_kept = previous_kept;
    let target = morning.target.to_string_lossy().into_owned();
    engine_warn!("[morning-archive] target={target} request_id={request_id} publication failed reason={reason}");
    morning.outcome = Some(result);
    archive::handle_export_failed(state, request_id, target, reason.to_owned())
}
