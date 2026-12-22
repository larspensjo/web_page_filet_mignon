use engine_logging::{engine_info, engine_warn};

use crate::state::InitialArticleWindowOutcome as StartupWindow;
use crate::{AppState, Effect, Msg, SessionState};

mod archive;
mod briefing;
mod import;
mod llm_completed;
mod model_dispatch;
pub(crate) mod morning;
mod pipeline_run;
mod polling;
pub(crate) mod processing;
mod reuse;
pub(crate) mod signal_candidate;
mod summary_cache_support;
mod triage;
mod url_input;
mod waves;

#[cfg(test)]
pub(crate) mod test_support;
#[cfg(test)]
mod tests;

/// Pure update function: applies a message to state and returns any effects.
pub fn update(mut state: AppState, msg: Msg) -> (AppState, Vec<Effect>) {
    if state.runtime_state_actions_blocked()
        && matches!(
            msg,
            Msg::PipelineRunRequested { .. }
                | Msg::UrlsSubmitted
                | Msg::ArchiveClicked
                | Msg::ArchiveDialogReady { .. }
                | Msg::ArchiveDialogSubmitted { .. }
        )
    {
        return (state, Vec::new());
    }
    if let Msg::LlmWorkerStopped { ref reason } = msg {
        if state.worker_stopped() {
            return (state, Vec::new());
        }
        state.set_ai_availability(crate::AiAvailability::Unavailable {
            reason: crate::AiUnavailableReason::ModelWorkerStopped,
        });
        if state.run_progress_is_active() {
            state.run_progress_mut().unwrap().ai_stopped = true;
            state.processing_start = None;
            if let Some(run) = state.pipeline_admission.as_mut() {
                run.armed = false;
            }
            state.halt_model_dispatch(crate::state::ModelDispatchHalt::WorkerStopped);
        }
        state.mark_dirty();
        // The forwarder has drained all genuine replies. Apply each missing
        // reply through the usual progress, owner and settlement paths.
        let mut pending: Vec<_> = state.pending_llm_request_ids().collect();
        pending.sort_unstable();
        let mut effects = Vec::new();
        for request_id in pending {
            let (next, emitted) = reduce_one(
                state,
                Msg::LlmCompleted {
                    request_id,
                    result: crate::LlmResultKind::SystemFailure {
                        reason: crate::SystemFailureReason::WorkerStopped(reason.clone()),
                    },
                    metadata: None,
                },
            );
            state = next;
            effects.extend(emitted);
        }
        let (state, emitted) = reduce_one(state, msg);
        effects.extend(emitted);
        return (state, effects);
    }
    reduce_one(state, msg)
}

fn record_download(record: crate::ActivityRecord) -> Effect {
    Effect::RecordActivity {
        records: vec![record],
    }
}

fn reduce_one(mut state: AppState, msg: Msg) -> (AppState, Vec<Effect>) {
    state.record_startup_reply(&msg);
    let view_change_requested = matches!(
        &msg,
        Msg::JobSelected { .. }
            | Msg::JobListModeSet { .. }
            | Msg::BriefingCheckpointSaveSucceeded { .. }
            | Msg::BriefingCheckpointSaveRecovered { .. }
    );
    let previous_view_selection = (state.job_list_mode(), state.selected_job_id());
    let run_was_active = state.run_progress_is_active();
    let previous_run_id = state.run_progress().map(|run| run.run_id);
    let stop_requested = matches!(&msg, Msg::StopFinishClicked)
        && state.stop_finish_button_state().policy().is_some();
    let pending_before_preserve = (stop_requested || matches!(msg, Msg::JobDeferred { .. }))
        .then(|| state.pending_intake_urls().len());
    let stopping =
        stop_requested || state.pipeline_run_phase() == crate::PipelineRunPhase::Stopping;
    let progress_before = pipeline_run::progress_before(&state, &msg);
    let unfinished_revisions = state.unfinished_revisions();
    let completed_identity = match &msg {
        Msg::LlmCompleted { request_id, .. } => state
            .signal_candidate()
            .url_for_request(*request_id)
            .and_then(|url| {
                state
                    .pre_triage()
                    .article_content_hash(url)
                    .map(|hash| (url.to_string(), hash.to_string()))
            })
            .or_else(|| {
                state
                    .briefing()
                    .find_article_by_request_id(*request_id)
                    .and_then(|index| state.briefing().articles().get(index))
                    .map(|article| (article.url.clone(), article.content_hash.clone()))
            })
            .or_else(|| {
                state
                    .triage()
                    .find_article_by_request_id(*request_id)
                    .and_then(|index| state.triage().articles().get(index))
                    .map(|article| (article.url.clone(), article.content_hash.clone()))
            }),
        _ => None,
    };
    // The dirty flag drives rendering only. Persist changes to retry eligibility
    // even if the job fails without reporting any progress first.
    let leaving_queue = match &msg {
        Msg::JobProgress { job_id, stage, .. } if *stage != crate::Stage::Queued => {
            state.queue_removal_changes_saved_intake(*job_id)
        }
        Msg::JobDone { job_id, .. } => state.queue_removal_changes_saved_intake(*job_id),
        _ => false,
    };
    let persist_runtime_state = matches!(
        &msg,
        Msg::FetchTimeRecoveryCompleted
            | Msg::ImportSettled
            | Msg::JobDone {
                result: crate::JobResultKind::Success,
                ..
            }
            | Msg::FetchOutcomeClassified {
                class: harvester_engine::FetchOutcomeClass::PermanentBlock
                    | harvester_engine::FetchOutcomeClass::Success,
                ..
            }
    ) || (matches!(&msg, Msg::SourcePollCompleted { .. })
        && !state.pipeline_intake_open());
    let mut effects = match msg {
        Msg::ValidatedResultReceived { record } => {
            match *record {
                crate::SavedResult::Summary(key, entry) => {
                    state.store_summary_result(key, entry.result, entry.created_at_utc)
                }
                crate::SavedResult::Triage(key, entry) => {
                    state.store_frozen_triage_result(key, entry.result, entry.created_at_utc)
                }
                crate::SavedResult::SignalCandidate(key, entry) => {
                    state.store_signal_candidate_result(key, entry.result, entry.created_at_utc)
                }
            }
            Vec::new()
        }
        Msg::ResultStoreUnavailable { reason } => {
            state.refuse_result_store(reason);
            Vec::new()
        }
        Msg::InputChanged(text) => {
            state.set_input_buffer(text);
            Vec::new()
        }
        Msg::JobsSearchQueryChanged(text) => {
            state.set_jobs_search_query(text);
            Vec::new()
        }
        Msg::JobsSearchCleared => {
            state.clear_jobs_search_query();
            Vec::new()
        }
        Msg::RestoreDesktopView {
            mode,
            selected_article_url,
            now,
        } => {
            if let Some(mode) = mode {
                state.set_job_list_mode(mode);
            }
            state.pending_selected_article_url = selected_article_url;
            state.observe_utc(now);
            Vec::new()
        }
        Msg::SavedArticlesLoaded {
            request_id,
            articles,
        } => {
            if state.triage_in_flight_request_id() == Some(request_id) {
                state.saved_articles_loaded(articles);
            }
            Vec::new()
        }
        Msg::StartupHydrationRequested => {
            state.mark_prompt_contexts_pending();
            state.mark_triage_metadata_pending();
            state.startup_inputs = Default::default();
            vec![
                Effect::LoadPromptContexts,
                Effect::LoadLlmMetadata,
                Effect::LoadBriefingCheckpoint,
            ]
        }
        Msg::UrlsSubmitted => {
            let raw = state.input_buffer().to_owned();
            let urls = url_input::parse_urls(&raw);
            if urls.is_empty() {
                return (state, Vec::new());
            }
            if matches!(
                state.session(),
                SessionState::Finishing | SessionState::Finished
            ) {
                return (state, Vec::new());
            }

            let ingest = state.ingest_urls(urls, chrono::Utc::now());
            state.set_last_paste_stats(ingest.enqueued, ingest.skipped);
            if ingest.enqueued > 0 {
                state.clear_input_buffer();
            }
            ingest.effects
        }
        Msg::StopFinishClicked => {
            if let Some(policy) = state.stop_finish_button_state().policy() {
                morning::interrupt(&mut state);
                pipeline_run::handle_stop_for_pipeline(&mut state);
                state.finish_session();
                vec![Effect::StopFinish { policy }]
            } else {
                Vec::new()
            }
        }
        Msg::ArchiveClicked => archive::handle_archive_clicked(&mut state),
        Msg::JobProgress {
            job_id,
            stage,
            tokens,
            bytes,
        } => {
            state.apply_progress(job_id, stage, tokens, bytes);
            Vec::new()
        }
        Msg::JobDeferred { job_id } => {
            let record = state.download_record(job_id, &crate::JobResultKind::Deferred, None);
            state
                .apply_download_deferral(job_id)
                .into_iter()
                .chain(record.map(record_download))
                .collect()
        }
        Msg::JobDone {
            job_id,
            result,
            extracted_links,
            fetched_utc,
            final_url,
        } => {
            let successful = matches!(result, crate::JobResultKind::Success);
            let stopped_drain = state.pipeline_run_phase() == crate::PipelineRunPhase::Stopping
                || state.session() == SessionState::Finishing;
            let link_effect = (successful && !extracted_links.is_empty())
                .then(|| {
                    state.job_url(job_id).map(|url| Effect::StoreArticleLinks {
                        url: url.to_owned(),
                        links: extracted_links.clone(),
                    })
                })
                .flatten();
            let record = state.download_record(job_id, &result, final_url.as_deref());
            state.apply_done(job_id, result, extracted_links, fetched_utc, final_url);
            if successful {
                if let Some(url) = state.job_url(job_id).map(str::to_owned) {
                    state.remove_pending_intake_url(&url);
                }
            }
            if !stopped_drain || successful {
                state.request_pre_triage_refresh_evaluation(true);
            }
            if let Some(crate::ActivityRecord::Download {
                url,
                final_url,
                outcome: crate::DownloadOutcome::Saved { .. },
            }) = &record
            {
                state
                    .unrecorded_texts
                    .insert(harvester_engine::archive_url_key(
                        final_url.as_ref().unwrap_or(url),
                    ));
            }
            link_effect
                .into_iter()
                .chain(record.map(record_download))
                .collect()
        }

        Msg::JobSelected { job_id } => {
            state.pending_selected_article_url = None;
            let previous = state.selected_job_id();
            state.select_job(job_id);
            if state.selected_job_id() == Some(job_id) && previous != Some(job_id) {
                state
                    .article_links_load_url(job_id)
                    .map(|url| Effect::LoadArticleLinks {
                        job_id,
                        url: url.to_owned(),
                    })
                    .into_iter()
                    .collect()
            } else {
                Vec::new()
            }
        }
        Msg::ArticleLinksLoaded { job_id, url, links } => {
            match links {
                Ok(links) => state.article_links_loaded(job_id, &url, links),
                Err(error) => engine_warn!(
                    "[article-links] load job_id={} url={} error={}",
                    job_id,
                    url,
                    error
                ),
            }
            Vec::new()
        }
        Msg::RuntimeStateUnavailable { file, cause } => {
            state.withhold_runtime_saving(file, cause);
            Vec::new()
        }
        Msg::ImportHistoryRestored { snapshot } => {
            state.fetch_time_recovery_done = snapshot.fetch_time_recovery_done;
            state.import_history = Some(snapshot);
            state.startup_inputs.initial_article_window = StartupWindow::Empty;
            Vec::new()
        }
        Msg::ImportSettled => Vec::new(),
        Msg::RuntimeStateReappeared { message } => {
            state.set_runtime_saving_withheld(message);
            Vec::new()
        }
        Msg::RuntimeStateNotice { message } => {
            state.set_runtime_state_notice(message);
            Vec::new()
        }
        Msg::BlacklistNotice { message } => {
            state.set_blacklist_notice(message);
            Vec::new()
        }
        Msg::RuntimeRecoveryMarkerRestored | Msg::FetchTimeRecoveryCompleted => {
            state.fetch_time_recovery_done = true;
            Vec::new()
        }
        Msg::JobListModeSet { mode } => {
            state.pending_selected_article_url = None;
            state.set_job_list_mode(mode);
            Vec::new()
        }
        Msg::PipelineRunRequested { .. } if !state.archive_processing_window_available() => {
            Vec::new()
        }
        Msg::PipelineRunRequested { scope } => {
            pipeline_run::handle_pipeline_requested(&mut state, scope)
        }
        Msg::PipelineRunAdvance => pipeline_run::handle_pipeline_advance(&mut state),
        Msg::RunFinishedNoticeDismissed => {
            pipeline_run::dismiss_run_notice(&mut state);
            Vec::new()
        }
        Msg::ExtractedLinkOpenRequested { job_id, link_index } => state
            .job_extracted_link_url(job_id, link_index)
            .map(|url| Effect::OpenUrlInBrowser { url })
            .into_iter()
            .collect(),
        Msg::RestoreCompletedJobs(entries) => {
            if entries.is_empty() {
                state.startup_inputs.initial_article_window = StartupWindow::Empty;
            } else {
                state.restore_completed_jobs(entries);
                state.startup_inputs.initial_article_window = StartupWindow::Pending;
                state.request_pre_triage_refresh_evaluation(false);
            }
            Vec::new()
        }
        Msg::RestorePendingIntake(urls) => {
            state.restore_pending_intake(urls);
            Vec::new()
        }
        Msg::EvaluatePreTriageRefresh {
            ordered_urls,
            triggered_by_job_done,
        } => triage::handle_evaluate_pre_triage_refresh(
            &mut state,
            ordered_urls,
            triggered_by_job_done,
        ),
        Msg::DesktopWindowResizeCompleted {
            inner_width,
            inner_height,
        } => {
            vec![Effect::PersistDesktopWindowSize {
                width: inner_width,
                height: inner_height,
            }]
        }

        Msg::LlmWorkerStopped { .. } => Vec::new(),
        Msg::LlmCompleted {
            request_id,
            result,
            metadata,
        } => llm_completed::handle(&mut state, request_id, result, metadata),

        Msg::LlmQuotaConfigured { limits } => {
            state.set_llm_quota_limits(limits);
            state.mark_dirty();
            Vec::new()
        }
        Msg::LlmQuotaUsageUpdated {
            reset_generation,
            usage,
            budget_exceeded,
        } => {
            // A previous run's snapshot can arrive while the worker's reset is queued.
            if reset_generation == state.llm_quota_reset_generation {
                state.set_llm_quota_usage(usage);
                if let Some(limit) = budget_exceeded {
                    let reason = harvester_engine::FailureKind::from(limit).to_string();
                    state.halt_model_dispatch(crate::state::ModelDispatchHalt::RunQuota(reason));
                }
                state.mark_dirty();
            }
            Vec::new()
        }

        Msg::BriefingCheckpointLoaded {
            invalid_date,
            since_utc,
            portfolio,
        } => briefing::handle_checkpoint_loaded(
            &mut state,
            crate::morning_archive::BriefingCheckpoint {
                since_utc,
                portfolio,
            },
            !invalid_date,
        ),
        Msg::BriefingCheckpointMissing => {
            briefing::handle_checkpoint_loaded(&mut state, Default::default(), true)
        }
        Msg::BriefingCheckpointMalformed {
            recovered_since_utc,
            position,
        } => briefing::handle_malformed_checkpoint(&mut state, recovered_since_utc, &position),
        Msg::BriefingCheckpointLoadFailed { reason } => {
            briefing::handle_checkpoint_load_failed(&mut state, &reason)
        }
        Msg::BriefingCheckpointSaveSucceeded {
            write_sequence,
            save_id,
        } => briefing::handle_checkpoint_save_succeeded(&mut state, save_id, write_sequence, None),
        Msg::BriefingCheckpointSaveRecovered {
            write_sequence,
            save_id,
            kept_copy,
        } => briefing::handle_checkpoint_save_succeeded(
            &mut state,
            save_id,
            write_sequence,
            Some(&kept_copy),
        ),
        Msg::BriefingCheckpointSaveFailed {
            write_sequence: _,
            save_id,
            reason,
        } => briefing::handle_checkpoint_save_failed(&mut state, save_id, reason),
        Msg::BriefingCheckpointSet(_) if state.morning_archive.is_some() => Vec::new(),
        Msg::BriefingCheckpointSet(since) => briefing::handle_checkpoint_set(&mut state, since),
        Msg::BatchArchiveConfigured { target } => morning::configure(&mut state, target),
        Msg::ArchiveTargetObserved {
            target,
            observation,
            observed_at,
        } => morning::observed(&mut state, &target, observation, observed_at),
        Msg::PortfolioRecordSaved { save_id, result } => {
            morning::record_saved(&mut state, save_id, result)
        }
        Msg::BatchArchiveInterrupted => {
            morning::interrupt(&mut state);
            Vec::new()
        }
        Msg::BatchArchiveRequested {
            request_id,
            submitted_at,
        } => morning::request(&mut state, request_id, submitted_at),
        Msg::BatchArchivePrepared {
            request_id,
            doc_count,
            unavailable,
        } => morning::prepared(&mut state, request_id, doc_count, unavailable),
        Msg::BatchArchivePublished {
            request_id,
            doc_count,
            previous_kept,
            previous_superseded,
        } => morning::published(
            &mut state,
            request_id,
            doc_count,
            previous_kept,
            previous_superseded,
        ),
        Msg::BatchArchivePublicationFailed {
            request_id,
            reason,
            previous_kept,
            previous_superseded,
        } => morning::publication_failed(
            &mut state,
            request_id,
            &reason,
            previous_kept,
            previous_superseded,
        ),
        Msg::ArchiveDialogReady {
            request_id,
            article_count,
            since_utc,
            portfolio_record,
            default_basename,
            default_file_exists,
            export_dir,
            pending_pre_triage_count,
            token_estimates,
            signal_candidate_default,
            signal_candidate_count,
            signal_candidate_scoring_done,
            signal_candidate_scoring_total,
            signal_candidate_token_estimates,
        } => archive::handle_dialog_ready(
            &mut state,
            request_id,
            article_count,
            since_utc,
            portfolio_record.map(|record| *record),
            default_basename,
            default_file_exists,
            export_dir,
            pending_pre_triage_count,
            token_estimates,
            signal_candidate_default,
            signal_candidate_count,
            signal_candidate_scoring_done,
            signal_candidate_scoring_total,
            signal_candidate_token_estimates,
        ),
        Msg::ArchiveDialogSubmitted {
            request_id,
            basename,
            set_checkpoint,
            submitted_at,
            use_summaries,
            use_signal_candidates,
        } => archive::handle_dialog_submitted(
            &mut state,
            request_id,
            basename,
            set_checkpoint,
            submitted_at,
            use_summaries,
            use_signal_candidates,
        ),
        Msg::ArchiveExportProgress {
            request_id,
            files_checked,
            files_total,
        } => archive::handle_export_progress(&mut state, request_id, files_checked, files_total),
        Msg::ArchiveExportCompleted {
            request_id,
            path,
            doc_count,
            requested_checkpoint,
        } => archive::handle_export_completed(
            &mut state,
            request_id,
            &path,
            doc_count,
            requested_checkpoint,
        ),
        Msg::ArchiveExportFailed {
            request_id,
            basename,
            reason,
        } => archive::handle_export_failed(&mut state, request_id, basename, reason),
        Msg::ToggleSignalCandidateExclusion { signal_key } => {
            let mut effects = Vec::new();
            signal_candidate::handle_toggle_exclusion(&mut state, signal_key, &mut effects);
            effects
        }

        Msg::TriageArticlesLoaded { request_id, delta } => {
            triage::handle_articles_loaded(&mut state, request_id, delta)
        }
        Msg::TriageArticlesLoadProgress { .. } => Vec::new(),
        Msg::TriageArticlesLoadFailed { request_id, reason } => {
            triage::handle_articles_load_failed(&mut state, request_id, reason)
        }
        Msg::ProcessingConfigurationLoaded {
            request_id,
            contexts,
            active_versions,
            effective_models,
            preparation_budget,
        } => {
            if state
                .processing_start
                .as_ref()
                .is_some_and(|p| p.configuration_request == Some(request_id))
            {
                state.set_prompt_contexts(contexts);
                state.mark_prompt_template_files_loaded();
                state.set_llm_metadata(active_versions, effective_models);
                state.mark_triage_metadata_ready();
                state.mark_briefing_metadata_ready();
                state.processing_budget = Some(preparation_budget);
                if let Some(run) = state.pipeline_admission.as_mut() {
                    run.configured = true;
                }
                state
                    .processing_start
                    .as_mut()
                    .unwrap()
                    .configuration_request = None;
                processing::resume(&mut state)
            } else {
                Vec::new()
            }
        }
        Msg::ProcessingConfigurationFailed { request_id, reason } => {
            if state
                .processing_start
                .as_ref()
                .is_some_and(|p| p.configuration_request == Some(request_id))
            {
                processing::fail(&mut state, reason);
            }
            Vec::new()
        }
        Msg::PromptContextsLoaded { .. }
        | Msg::PromptContextsLoadFailed { .. }
        | Msg::PromptTemplateFilesLoaded
        | Msg::LlmMetadataLoaded { .. }
            if state.pipeline_ready() =>
        {
            Vec::new()
        }
        Msg::PromptContextsLoaded { contexts } => {
            engine_info!("[PromptContext] Loaded {} context(s)", contexts.len());
            state.set_prompt_contexts(contexts);
            state.mark_triage_metadata_ready();
            state.mark_dirty();
            Vec::new()
        }
        Msg::PromptContextsLoadFailed { reason } => {
            engine_warn!("[PromptContext] Failed to load contexts: {}", reason);
            state.mark_prompt_contexts_load_failed();
            state.mark_triage_metadata_pending();
            state.mark_dirty();
            Vec::new()
        }
        Msg::PromptTemplateFilesLoaded => {
            engine_info!("[prompt-template] Saved template overlays loaded");
            state.mark_prompt_template_files_loaded();
            state.mark_dirty();
            Vec::new()
        }
        Msg::LlmMetadataLoaded {
            active_versions,
            effective_models,
        } => {
            engine_info!(
                "[LlmMetadata] Loaded {} active version(s)",
                active_versions.len()
            );
            state.set_llm_metadata(active_versions, effective_models);
            state.reconcile_ai_availability_from_metadata();
            state.mark_briefing_metadata_ready();
            state.mark_triage_metadata_ready();
            state.mark_dirty();
            Vec::new()
        }
        Msg::AiAvailabilityDetected { availability } => {
            state.set_ai_availability(availability);
            state.mark_dirty();
            Vec::new()
        }
        Msg::StoredKeyStatusDetected { openai, brave } => {
            state.stored_key_status = Some((openai, brave));
            state.mark_dirty();
            Vec::new()
        }
        Msg::SummaryCacheHydrated { cache } => {
            engine_info!(
                "[summary-cache] Hydrated {} entries from persistent store",
                cache.len()
            );
            state.set_summary_cache(cache);
            state.mark_dirty();
            Vec::new()
        }
        Msg::SignalCandidateCacheLoaded { cache } => {
            engine_info!(
                "[signal-cache] Hydrated {} entries from persistent store",
                cache.len()
            );
            signal_candidate::handle_cache_loaded(&mut state, cache);
            Vec::new()
        }
        Msg::SignalCandidateOverridesSaved { result } => {
            signal_candidate::overrides_saved(&mut state, result);
            vec![]
        }
        Msg::SignalCandidateOverridesLoaded { overrides } => {
            engine_info!(
                "[signal-overrides] Hydrated {} override(s) from persistent store",
                overrides.len()
            );
            signal_candidate::handle_overrides_loaded(&mut state, overrides)
        }
        Msg::TriageCacheHydrated { cache } => {
            engine_info!(
                "[triage-cache] Hydrated {} entries from persistent store",
                cache.len()
            );
            state.set_triage_cache(cache);
            state.mark_dirty();
            Vec::new()
        }
        Msg::OpenInBrowserClicked => match state.selected_article_url() {
            Some(url) => {
                engine_info!("[browser] Open in browser requested for URL: {}", url);
                vec![Effect::OpenUrlInBrowser { url }]
            }
            None => Vec::new(),
        },

        Msg::SourceRegistryProblem { path, problem } => {
            state.record_source_registry_problem(path, problem);
            Vec::new()
        }
        Msg::PollStarted { total } => polling::handle_poll_started(&mut state, total),
        Msg::SourcePollCompleted {
            source_id,
            urls,
            kind,
            parsed,
            dedup_filtered,
        } => polling::handle_source_poll_completed(
            &mut state,
            source_id,
            urls,
            kind,
            parsed,
            dedup_filtered,
        ),
        Msg::SourcePollSkipped {
            source_id,
            kind,
            reason,
        } => polling::handle_source_poll_skipped(&mut state, source_id, kind, reason),
        Msg::SourcePollFailed { source_id, error } => {
            polling::handle_source_poll_failed(&mut state, source_id, error)
        }
        Msg::AllSourcesPollEnded => polling::handle_all_sources_poll_ended(&mut state),
        Msg::ImportSavedWebpagesRequested { dir } => {
            import::handle_import_requested(&mut state, dir)
        }
        Msg::ImportSavedWebpagesCompleted { request_id, report } => {
            import::handle_import_completed(&mut state, request_id, report)
        }
        Msg::ImportSavedWebpagesFailed { request_id, reason } => {
            import::handle_import_failed(&mut state, request_id, reason)
        }

        Msg::FetchOutcomeClassified {
            job_id,
            class,
            failure_label,
            recorded_at,
        } => {
            if let Some(url) = state.job_url_for(job_id).map(|s| s.to_string()) {
                let changed = state.blacklist.record_for_url(
                    &url,
                    class,
                    failure_label.as_deref(),
                    recorded_at,
                );
                if changed {
                    state.mark_dirty();
                }
            }
            Vec::new()
        }

        Msg::BlacklistHydrated { state: blacklist } => {
            state.set_blacklist(blacklist);
            Vec::new()
        }

        Msg::Tick { now } => {
            state.observe_utc(now);
            state.advance_tick();
            let tick = state.current_tick();
            let has_in_flight_jobs = state.batch_observation().jobs_in_flight > 0;
            triage::dispatch_pre_triage_if_due(&mut state, tick, has_in_flight_jobs)
        }
    };

    model_dispatch::dispatch_model_work(&mut state, &mut effects);
    let after_revisions = state.unfinished_revisions();
    if after_revisions.0 != unfinished_revisions.0 {
        if after_revisions.1 == unfinished_revisions.1 {
            if let Some((url, content_hash)) = completed_identity {
                state.refresh_unfinished_identity(&url, &content_hash);
            } else {
                state.recompute_unfinished_work();
            }
        } else {
            state.recompute_unfinished_work();
        }
    }
    state.rebuild_saved_results_if_changed();
    if let Some(effect) = state.restore_desktop_selection_if_ready() {
        effects.push(effect);
    }
    pipeline_run::record_progress_after(&mut state, progress_before);
    pipeline_run::finish_if_settled(&mut state);
    let records = std::mem::take(&mut state.pending_results);
    if !records.is_empty() {
        // Save before any flush emitted by settlement, so it includes this completion.
        effects.insert(0, Effect::SaveResults { records });
    }
    if stop_requested || (run_was_active && !state.run_progress_is_active()) {
        effects.push(Effect::FlushResults);
    }
    let run_id = state.run_progress().map(|run| run.run_id);
    if (run_was_active || run_id != previous_run_id) && !state.run_progress_is_active() {
        effects.extend(pipeline_run::settled_run_record(&state, stopping));
    }
    if persist_runtime_state
        || leaving_queue
        || effects
            .iter()
            .any(|effect| matches!(effect, Effect::EnqueueUrl { .. }))
        || (view_change_requested
            && previous_view_selection != (state.job_list_mode(), state.selected_job_id()))
        || pending_before_preserve.is_some_and(|before| state.pending_intake_urls().len() != before)
    {
        effects.push(Effect::PersistRuntimeState {
            snapshot: crate::PersistenceSnapshot::capture(&state),
        });
    }
    (state, effects)
}

#[cfg(test)]
mod desktop_contract_tests {
    use chrono::{DateTime, Utc};

    use super::update;
    use crate::{AppState, Effect, Msg};

    #[test]
    fn snapshot_saves_never_started_downloads_as_pending_intake() {
        let urls = [
            "https://example.com/queued",
            "https://example.com/downloading",
            "https://example.com/saved",
            "https://example.com/other",
            "https://example.com/last",
        ];
        let (mut state, _) = update(AppState::new(), Msg::InputChanged(urls.join("\n")));
        state.consume_dirty();
        let (mut state, queued) = update(state, Msg::UrlsSubmitted);
        assert!(state.consume_dirty(), "queueing marks state dirty");
        let (mut state, started) = update(
            state,
            Msg::JobProgress {
                job_id: 2,
                stage: crate::Stage::Downloading,
                tokens: None,
                bytes: None,
            },
        );
        assert!(state.consume_dirty(), "starting marks state dirty");
        let (state, _) = update(
            state,
            Msg::JobDone {
                job_id: 3,
                result: crate::JobResultKind::Success,
                extracted_links: vec![],
                fetched_utc: None,
                final_url: None,
            },
        );
        let pending = vec![
            "https://example.com/first".to_owned(),
            "https://EXAMPLE.com/OTHER/".into(),
        ];
        for importing in [false, true] {
            let msg = if importing {
                Msg::ImportHistoryRestored {
                    snapshot: Box::new(crate::RuntimeStateSnapshot {
                        pending_intake: pending.clone(),
                        ..Default::default()
                    }),
                }
            } else {
                Msg::RestorePendingIntake(pending.clone())
            };
            let (state, _) = update(state.clone(), msg);
            let before = state.pending_intake_urls().to_vec();
            let snapshot = crate::PersistenceSnapshot::capture(&state);
            assert_eq!(
                snapshot.pending_intake,
                [&pending[0], &pending[1], urls[0], urls[4]],
                "snapshot must append only never-started URLs in job order (import={importing})"
            );
            assert_eq!(state.pending_intake_urls(), before);
        }
        assert!(
            matches!(queued.last(), Some(Effect::PersistRuntimeState { snapshot })
            if snapshot.pending_intake == urls),
            "queueing must emit the new retry set"
        );
        assert!(
            matches!(started.last(), Some(Effect::PersistRuntimeState { snapshot })
            if snapshot.pending_intake == [urls[0], urls[2], urls[3], urls[4]]),
            "starting must remove the in-flight URL from the next save"
        );
        let (_, failed) = update(
            state,
            Msg::JobDone {
                job_id: 1,
                result: crate::JobResultKind::Failed {
                    reason: "connection failed".into(),
                },
                extracted_links: vec![],
                fetched_utc: None,
                final_url: None,
            },
        );
        assert!(
            matches!(failed.last(), Some(Effect::PersistRuntimeState { snapshot })
            if snapshot.pending_intake == [urls[3], urls[4]]),
            "a failure before first progress must also leave the saved queue"
        );
    }

    #[test]
    fn stop_cancellations_do_not_resave_pending_downloads() {
        const COUNT: crate::JobId = 32;
        let mut urls: Vec<_> = (1..=COUNT)
            .map(|id| format!("https://example.com/{id}"))
            .collect();
        let (state, _) = update(AppState::new(), Msg::InputChanged(urls.join("\n")));
        let (state, _) = update(state, Msg::UrlsSubmitted);
        // An earlier discovery of the same URL can have a different spelling.
        urls[0] = "https://EXAMPLE.com/1/".into();
        let (state, _) = update(state, Msg::RestorePendingIntake(vec![urls[0].clone()]));
        let (mut state, stopped) = update(state, Msg::StopFinishClicked);
        assert!(
            matches!(stopped.last(), Some(Effect::PersistRuntimeState { snapshot })
            if snapshot.pending_intake == urls),
            "Stop must save every waiting URL once"
        );
        let mut saves = 0;
        for job_id in 1..=COUNT {
            let (next, effects) = update(
                state,
                Msg::JobDone {
                    job_id,
                    result: crate::JobResultKind::Cancelled,
                    extracted_links: vec![],
                    fetched_utc: None,
                    final_url: None,
                },
            );
            state = next;
            saves += effects
                .iter()
                .filter(|effect| matches!(effect, Effect::PersistRuntimeState { .. }))
                .count();
        }
        assert_eq!(
            saves, 0,
            "cancellations must not recapture URLs already saved by Stop"
        );
        assert_eq!(
            crate::PersistenceSnapshot::capture(&state).pending_intake,
            urls
        );
    }

    #[test]
    fn restart_queues_each_saved_url_exactly_once() {
        let urls = [
            "https://example.com/a",
            "https://example.com/b",
            "https://example.com/c",
        ];
        let (state, _) = update(AppState::new(), Msg::InputChanged(urls.join("\n")));
        let (state, _) = update(state, Msg::UrlsSubmitted);
        let (state, _) = update(
            state,
            Msg::JobDone {
                job_id: 2,
                result: crate::JobResultKind::Success,
                extracted_links: vec![],
                fetched_utc: None,
                final_url: None,
            },
        );
        // A late duplicate discovery can overlap saved history.
        let (state, _) = update(state, Msg::RestorePendingIntake(vec![urls[1].into()]));
        let snapshot = crate::PersistenceSnapshot::capture(&state);
        let jobs = snapshot
            .completed
            .into_iter()
            .map(|job| crate::CompletedJobSnapshot {
                url: job.url,
                final_url: job.final_url,
                tokens: job.tokens,
                bytes: job.bytes,
                fetched_utc: job.fetched_utc,
                links: vec![],
            })
            .collect();
        let (state, _) = update(AppState::new(), Msg::RestoreCompletedJobs(jobs));
        let (state, _) = update(state, Msg::RestorePendingIntake(snapshot.pending_intake));
        let (_, effects) = update(
            state,
            Msg::PipelineRunRequested {
                scope: crate::PipelineRunScope::Full,
            },
        );
        let queued: Vec<_> = effects
            .into_iter()
            .filter_map(|effect| match effect {
                Effect::EnqueueUrl { url, .. } => Some(url),
                _ => None,
            })
            .collect();
        assert_eq!(
            queued,
            [urls[0], urls[2]],
            "restart must queue each unsaved download once"
        );
    }

    #[test]
    fn successful_job_completion_emits_a_runtime_persistence_snapshot() {
        let (state, _effects) = update(
            AppState::default(),
            Msg::InputChanged("https://example.com/article".to_string()),
        );
        let (state, effects) = update(state, Msg::UrlsSubmitted);
        let job_id = effects
            .iter()
            .find_map(|effect| match effect {
                Effect::EnqueueUrl { job_id, .. } => Some(*job_id),
                _ => None,
            })
            .expect("URL submission must enqueue a job");

        let (_state, effects) = update(
            state,
            Msg::JobDone {
                job_id,
                result: crate::JobResultKind::Success,
                extracted_links: Vec::new(),
                final_url: None,
                fetched_utc: None,
            },
        );

        assert!(matches!(
            effects.last(),
            Some(Effect::PersistRuntimeState { snapshot })
                if snapshot.completed.len() == 1 && snapshot.completed[0].url == "https://example.com/article"
        ));
        assert!(!effects
            .iter()
            .any(|effect| matches!(effect, Effect::StoreArticleLinks { .. })));
    }

    #[test]
    fn urls_submitted_clears_the_pasted_input_buffer() {
        let input = "https://a.example.com \n\n  https://b.example.com\n   \n";
        let (state, _) = update(AppState::new(), Msg::InputChanged(input.into()));
        assert_eq!(state.input_buffer(), input);

        let (state, effects) = update(state, Msg::UrlsSubmitted);
        assert!(state.input_buffer().is_empty());
        assert_eq!(state.view().job_count, 2);
        assert_eq!(
            effects
                .iter()
                .filter(|e| matches!(e, Effect::EnqueueUrl { .. }))
                .count(),
            2
        );

        let (state, effects) = update(state, Msg::UrlsSubmitted);
        assert!(state.input_buffer().is_empty());
        assert_eq!(state.view().job_count, 2);
        assert!(effects.is_empty());
    }

    #[test]
    fn tick_observes_time_and_makes_view_deterministic() {
        let now = DateTime::parse_from_rfc3339("2026-09-03T12:00:00Z")
            .unwrap()
            .with_timezone(&Utc);
        let (state, _) = update(AppState::default(), Msg::tick_at(now));
        assert_eq!(state.last_observed_utc(), Some(now));
        assert_eq!(state.view(), state.view());
    }

    #[test]
    fn extracted_link_opening_is_resolved_by_core_index() {
        let (state, _) = update(
            AppState::default(),
            Msg::InputChanged("https://article.example".into()),
        );
        let (state, _) = update(state, Msg::UrlsSubmitted);
        let (state, _) = update(
            state,
            Msg::JobDone {
                job_id: 1,
                result: crate::JobResultKind::Success,
                extracted_links: vec![harvester_engine::ExtractedLink {
                    url: "https://linked.example".into(),
                    text: None,
                    kind: harvester_engine::LinkKind::Hyperlink,
                }],
                final_url: None,
                fetched_utc: None,
            },
        );
        let (_, effects) = update(
            state.clone(),
            Msg::ExtractedLinkOpenRequested {
                job_id: 1,
                link_index: 0,
            },
        );
        assert_eq!(
            effects,
            vec![Effect::OpenUrlInBrowser {
                url: "https://linked.example/".into()
            }]
        );
        let (_, effects) = update(
            state,
            Msg::ExtractedLinkOpenRequested {
                job_id: 1,
                link_index: 1,
            },
        );
        assert!(effects.is_empty());
    }
}
