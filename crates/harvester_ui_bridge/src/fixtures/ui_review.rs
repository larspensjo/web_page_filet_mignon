//! The scenarios of the desktop UI review.

use std::collections::VecDeque;

use harvester_core::{
    AppState, ArchiveMeterStatus, CompletedJobSnapshot, Effect, JobListMode, LinkSnapshotRecord,
    LlmResultKind, Msg, StoredKeyState,
};
use harvester_engine::llm::prompt::PromptId;
use harvester_engine::{SourceId, SourceKind};

use super::reducer_steps::{
    add_llm_metadata, completed_job_with_fetch, reduce, time, triage_load_id, triage_load_request,
    update,
};

const REVIEW_HEADLINE: &str = "Regional utilities prepare a shared power reserve as demand rises with new storage projects and transmission upgrades scheduled across three provinces";
const REVIEW_LONG: &str = "regional-power-reserve";
const REVIEW_EXCLUDED: &str = "coastal-rail-upgrade";
const REVIEW_SYSTEM_FAILURE: &str = "Connection lost during scoring";
const REVIEW_CONTENT_FAILURE: &str = "Scoring response omitted the evidence";

fn review_url(slug: &str) -> String {
    format!("https://review.invalid/{slug}")
}

fn review_downloads(extra: usize) -> impl Iterator<Item = CompletedJobSnapshot> {
    (0..extra)
        .map(|index| {
            completed_job_with_fetch(
                &review_url(&format!("download-{index:03}")),
                Some(time(-60)),
            )
        })
        .chain(
            (0..2).map(|index| {
                completed_job_with_fetch(&review_url(&format!("undated-{index}")), None)
            }),
        )
}

fn review_scoring(slugs: &[&str], extra_downloads: usize) -> AppState {
    let articles: Vec<_> = slugs
        .iter()
        .map(|slug| harvester_core::LoadedArticle {
            url: review_url(slug),
            source_title: Some(slug.replace('-', " ")),
            prepared_text: format!(
                "{slug}\n{}",
                "A local report describes the event and the evidence. ".repeat(120)
            ),
            content_hash: format!("review-content-{slug}"),
            fetched_utc: Some(time(0).to_rfc3339()),
        })
        .collect();
    let jobs = articles
        .iter()
        .map(|article| {
            let mut job = completed_job_with_fetch(&article.url, Some(time(0)));
            job.links.push(LinkSnapshotRecord {
                url: review_url("original-report"),
                downloaded_path: None,
            });
            job
        })
        .chain(review_downloads(extra_downloads))
        .collect();
    let state = add_llm_metadata(reduce(AppState::new(), Msg::tick_at(time(0))));
    let state = reduce(state, Msg::RestoreCompletedJobs(jobs));
    let state = reduce(
        state,
        Msg::JobListModeSet {
            mode: JobListMode::Last24Hours,
        },
    );
    let state = reduce(
        state,
        Msg::EvaluatePreTriageRefresh {
            ordered_urls: articles.iter().map(|article| article.url.clone()).collect(),
            triggered_by_job_done: false,
        },
    );
    let (state, startup_load_id) = triage_load_request(state);
    let state = reduce(
        state,
        Msg::TriageArticlesLoaded {
            request_id: startup_load_id,
            delta: harvester_engine::TriageArticleDelta::full_window(articles.clone(), 100_000),
        },
    );
    let (state, effects) = harvester_core::update(
        state,
        Msg::PipelineRunRequested {
            scope: harvester_core::PipelineRunScope::Resume,
        },
    );
    let (state, effects) =
        harvester_core::fixture_support::complete_processing_configuration(state, effects, 100_000);
    let load_id = triage_load_id(&effects).expect("review run loads its article window");
    let (mut state, effects) = update(
        state,
        Msg::TriageArticlesLoaded {
            request_id: load_id,
            delta: harvester_engine::TriageArticleDelta::full_window(articles, 100_000),
        },
    );
    let mut pending = VecDeque::from(effects);
    while let Some(effect) = pending.pop_front() {
        let Effect::RequestLlmCompletion {
            request_id,
            prompt_id,
            input_content,
            ..
        } = effect
        else {
            continue;
        };
        let result = match prompt_id {
            PromptId::ArticleTriage => review_success(
                "triage",
                serde_json::json!({
                    "category": "news", "priority": 5, "rationale": "A concrete development",
                    "tags": ["energy", "infrastructure", "regional policy", "power reserve", "grid storage",
                             "transmission", "utilities", "demand", "regulation", "investment", "resilience", "planning"]
                }),
            ),
            PromptId::ArticleSummary => {
                let slug = input_content.lines().next().expect("article slug");
                let title = if slug == REVIEW_LONG {
                    REVIEW_HEADLINE.into()
                } else {
                    slug.replace('-', " ")
                };
                review_success(
                    "summary",
                    serde_json::json!({
                        "title": title, "summary": format!("The review article follows {slug}."),
                        "key_points": ["The report describes an event and its local impact."]
                    }),
                )
            }
            PromptId::ArticleSignalCandidate => {
                let url = state
                    .signal_candidate()
                    .url_for_request(request_id)
                    .expect("scoring URL");
                let slug = url.rsplit('/').next().unwrap();
                match slug {
                    "scoring-in-progress" => continue,
                    "system-scoring-failure" => LlmResultKind::SystemFailure {
                        reason: harvester_core::SystemFailureReason::Request {
                            kind: harvester_engine::llm::handle::SystemFailureKind::Network,
                            detail: REVIEW_SYSTEM_FAILURE.into(),
                        },
                    },
                    "content-scoring-failure" => LlmResultKind::ValidationFailed {
                        reason: REVIEW_CONTENT_FAILURE.into(),
                        raw_response: "{}".into(),
                    },
                    _ => review_success(
                        "signal",
                        serde_json::json!({
                            "signal_score": if slug == "completed-zero-score" { 0 } else { 84 },
                            "signal_key": slug, "themes": ["local-development"],
                            "draft_gist": format!("A local outlet reports new details about {}.", slug.replace('-', " ")),
                            "source_tier": "Tier1", "confidence": "High",
                            "reasoning": "The outlet provides concrete evidence about a named event."
                        }),
                    ),
                }
            }
        };
        let (next, effects) = update(
            state,
            Msg::LlmCompleted {
                request_id,
                result,
                metadata: None,
            },
        );
        state = next;
        pending.extend(effects);
    }
    let state = reduce(state, Msg::PipelineRunAdvance);
    reduce(state, Msg::PipelineRunAdvance)
}

fn review_success(stage: &str, output: serde_json::Value) -> LlmResultKind {
    LlmResultKind::Success {
        output_json: output.to_string(),
        input_tokens: 10,
        output_tokens: 5,
        prompt_version: 1,
        resolved_model: format!("fixture-{stage}-model"),
    }
}

fn review_exclude(state: AppState, signal_key: &str) -> AppState {
    reduce(
        state,
        Msg::ToggleSignalCandidateExclusion {
            signal_key: signal_key.into(),
        },
    )
}

pub(super) fn review_archive_states() -> [(&'static str, AppState); 3] {
    [
        (
            "archive_only_candidate_excluded",
            review_exclude(review_scoring(&[REVIEW_LONG], 0), REVIEW_LONG),
        ),
        (
            "archive_one_of_two_candidates_excluded",
            review_exclude(
                review_scoring(&[REVIEW_LONG, REVIEW_EXCLUDED], 0),
                REVIEW_LONG,
            ),
        ),
        (
            "archive_every_score_failed",
            review_scoring(&["content-scoring-failure"], 0),
        ),
    ]
}

fn review_select_first(state: AppState) -> AppState {
    // The first restored job is the article whose summary we want to read.
    reduce(state, Msg::JobSelected { job_id: 1 })
}

fn review_download_feed(state: AppState, run: &str, count: usize) -> AppState {
    // The configuration worker has not replied while this first burst of downloads runs.
    let (state, effects) = harvester_core::update(
        state,
        Msg::PipelineRunRequested {
            scope: harvester_core::PipelineRunScope::Full,
        },
    );
    assert!(effects
        .iter()
        .any(|effect| matches!(effect, Effect::LoadProcessingConfiguration { .. })));
    let state = reduce(state, Msg::PollStarted { total: 2 });
    let urls = (0..count)
        .map(|index| review_url(&format!("{run}-activity-{index:02}")))
        .collect();
    let (mut state, effects) = update(
        state,
        Msg::SourcePollCompleted {
            source_id: SourceId::new(run).expect("review source id"),
            urls,
            kind: SourceKind::Rss,
            parsed: count,
            dedup_filtered: 0,
        },
    );
    // Keep source intake open so later stages still have pending work.
    for (index, job_id) in effects
        .into_iter()
        .filter_map(|effect| match effect {
            Effect::EnqueueUrl { job_id, .. } => Some(job_id),
            _ => None,
        })
        .enumerate()
    {
        state = reduce(
            state,
            Msg::JobProgress {
                job_id,
                stage: harvester_core::Stage::Downloading,
                tokens: None,
                bytes: Some(1024),
            },
        );
        state = reduce(
            state,
            Msg::JobDone {
                job_id,
                result: if index == 0 {
                    harvester_core::JobResultKind::Failed {
                        reason: "Source unavailable".into(),
                    }
                } else {
                    harvester_core::JobResultKind::Success
                },
                extracted_links: Vec::new(),
                final_url: None,
                fetched_utc: Some(time(0).to_rfc3339()),
            },
        );
    }
    state
}

fn review_run_sequence(state: AppState) -> (AppState, AppState, AppState) {
    let download_count = harvester_core::ACTIVITY_FEED_CAPACITY / 2;
    let first = review_download_feed(review_key_status(state), "run-one", download_count);
    let idle = reduce(first.clone(), Msg::StopFinishClicked);
    let idle = reduce(idle, Msg::AllSourcesPollEnded);
    let second = review_download_feed(idle.clone(), "run-two", download_count);
    (first, idle, second)
}

fn review_key_status(state: AppState) -> AppState {
    reduce(
        state,
        Msg::StoredKeyStatusDetected {
            openai: StoredKeyState::Found,
            brave: StoredKeyState::Missing,
        },
    )
}

fn review_pending_stage_feed(extra_downloads: usize) -> AppState {
    // Resume keeps scanning and downloading pending. Seventeen articles settle
    // triage and summary, while sixteen settle scoring to fill the activity feed.
    let more: Vec<_> = (0..14)
        .map(|index| format!("local-development-{index:02}"))
        .collect();
    let mut articles = vec![REVIEW_LONG, "content-scoring-failure"];
    articles.extend(more.iter().map(String::as_str));
    articles.push("scoring-in-progress");
    review_key_status(review_select_first(review_scoring(
        &articles,
        extra_downloads,
    )))
}

pub(super) fn review_snapshot_states() -> Vec<(&'static str, AppState)> {
    let results = review_scoring(
        &[
            REVIEW_LONG,
            REVIEW_EXCLUDED,
            "completed-zero-score",
            "system-scoring-failure",
            "content-scoring-failure",
            "scoring-in-progress",
        ],
        0,
    );
    let results = review_exclude(results, REVIEW_EXCLUDED);
    let results = reduce(
        review_select_first(results),
        Msg::JobListModeSet {
            mode: JobListMode::Results,
        },
    );
    let select_result = |slug| {
        let url = review_url(slug);
        let job_id = results
            .view()
            .signal_candidate_rows
            .into_iter()
            .find(|row| row.url == url)
            .expect("review result row")
            .job_id;
        reduce(results.clone(), Msg::JobSelected { job_id })
    };
    let waiting_reader = select_result("system-scoring-failure");
    let failed_reader = select_result("content-scoring-failure");
    let long = review_select_first(review_scoring(&[REVIEW_LONG], 0));
    let short_feed = review_download_feed(review_key_status(long.clone()), "short-run", 1);
    let (first, idle, second) = review_run_sequence(long.clone());
    let combined = review_pending_stage_feed(400);
    let scored_corpus = review_scoring(&[REVIEW_LONG, REVIEW_EXCLUDED], 6);
    let [only_excluded, one_of_two, all_failed] = review_archive_states();
    vec![
        ("review_waiting_reader", waiting_reader),
        ("review_failed_reader", failed_reader),
        ("review_results_score_states", results),
        ("review_long_article", long),
        ("review_run_two_activity_entries", short_feed),
        (
            "review_active_run_pending_stages",
            review_pending_stage_feed(0),
        ),
        ("review_run_one_full_activity", first),
        ("review_between_runs_idle", idle),
        ("review_run_two_full_activity", second),
        ("review_combined_workspace", combined),
        ("review_idle_scored_undated_corpus", scored_corpus),
        (only_excluded.0, review_select_first(only_excluded.1)),
        (one_of_two.0, review_select_first(one_of_two.1)),
        (all_failed.0, review_select_first(all_failed.1)),
    ]
}

/// The meter status each review scenario must show; `None` for a name this topic does not own.
pub(super) fn review_meter_status(name: &str) -> Option<ArchiveMeterStatus> {
    match name {
        "review_results_score_states"
        | "review_waiting_reader"
        | "review_failed_reader"
        | "review_long_article"
        | "review_active_run_pending_stages"
        | "review_run_two_activity_entries"
        | "review_run_one_full_activity"
        | "review_between_runs_idle"
        | "review_run_two_full_activity"
        | "review_combined_workspace"
        | "review_idle_scored_undated_corpus"
        | "archive_only_candidate_excluded"
        | "archive_one_of_two_candidates_excluded" => Some(ArchiveMeterStatus::Scored),
        "archive_every_score_failed" => Some(ArchiveMeterStatus::NotScoredYet),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::archive::archive_command;
    use crate::UiCommand;
    use std::collections::HashMap;

    #[test]
    fn review_fixtures_cover_the_ui_review_scenarios() {
        use harvester_core::{
            ArchiveMeterStatus, PipelineStage, RunState, SignalCandidateDialogDefault,
            SignalCandidateOutcome, SignalCandidateRowState, StageStatus,
        };

        let states: HashMap<_, _> = review_snapshot_states().into_iter().collect();
        let results = states["review_results_score_states"].view();
        assert_eq!(results.desktop_job_list.mode, JobListMode::Results);
        assert_eq!(results.signal_candidate_rows.len(), 6);
        let row = |slug| {
            let url = review_url(slug);
            results
                .signal_candidate_rows
                .iter()
                .find(|row| row.url == url)
                .unwrap()
        };
        assert_eq!(
            row("scoring-in-progress").state_label,
            SignalCandidateRowState::Scoring
        );
        assert_eq!(
            row("system-scoring-failure").state_label,
            SignalCandidateRowState::Waiting {
                reason: REVIEW_SYSTEM_FAILURE.into(),
                retries_next_run: true
            }
        );
        assert_eq!(
            row("content-scoring-failure").state_label,
            SignalCandidateRowState::Failed {
                reason: format!("validation: {REVIEW_CONTENT_FAILURE}")
            }
        );
        let zero = row("completed-zero-score");
        assert_eq!(
            (zero.state_label.clone(), zero.score),
            (SignalCandidateRowState::Scored, 0)
        );
        assert_eq!(
            row(REVIEW_LONG).outcome,
            Some(SignalCandidateOutcome::Selected)
        );
        assert_eq!(
            row(REVIEW_EXCLUDED).outcome,
            Some(SignalCandidateOutcome::Excluded)
        );
        assert_eq!(
            results.desktop_job_list.selected_job.unwrap().job_id,
            row(REVIEW_LONG).job_id
        );

        for name in [
            "review_long_article",
            "review_run_two_activity_entries",
            "review_active_run_pending_stages",
            "review_combined_workspace",
        ] {
            let view = states[name].view();
            let selected = view.desktop_job_list.selected_job.unwrap();
            assert_eq!(
                selected.summary_title.unwrap().chars().count(),
                150,
                "{name}"
            );
            assert_eq!(selected.triage_annotation.unwrap().tags.len(), 12, "{name}");
            assert!(
                selected.has_summary && selected.tokens.is_some() && selected.fetched_utc.is_some(),
                "{name}"
            );
            assert!(view.right_pane.summary_markdown.is_some(), "{name}");
            assert_eq!(selected.links.len(), 1, "{name}");
            assert_eq!(
                selected.links[0].url,
                review_url("original-report"),
                "{name}"
            );
            assert!(
                view.signal_candidate_rows
                    .iter()
                    .any(|row| row.job_id == selected.job_id
                        && row.state_label == SignalCandidateRowState::Scored),
                "{name}"
            );
        }
        let short_feed = states["review_run_two_activity_entries"].view();
        assert_eq!(short_feed.run_state, RunState::Active);
        assert_eq!(short_feed.run_progress.activity.len(), 2);
        for name in [
            "review_active_run_pending_stages",
            "review_combined_workspace",
        ] {
            let view = states[name].view();
            assert_eq!(view.run_state, RunState::Active, "{name}");
            assert!(view.run_progress.run_active, "{name}");
            assert_eq!(view.run_progress.activity.len(), 50, "{name}");
            assert!(view.key_status_line.is_some(), "{name}");
            assert_eq!(
                view.run_progress
                    .stages
                    .iter()
                    .map(|stage| stage.stage)
                    .collect::<Vec<_>>(),
                PipelineStage::ALL,
                "{name}",
            );
            assert!(
                view.run_progress
                    .stages
                    .iter()
                    .any(|stage| stage.status == StageStatus::Pending && stage.total == 0),
                "{name}"
            );
        }

        let first = &states["review_run_one_full_activity"];
        let idle = &states["review_between_runs_idle"];
        let second = &states["review_run_two_full_activity"];
        assert_eq!(
            (first.run_state(), idle.run_state(), second.run_state()),
            (RunState::Active, RunState::Idle, RunState::Active)
        );
        let run_id = |state: &AppState| state.run_progress().unwrap().run_id();
        assert_eq!(run_id(first), run_id(idle));
        assert_ne!(run_id(first), run_id(second));
        for (state, slug) in [(first, "run-one"), (second, "run-two")] {
            let progress = state.run_progress_view();
            assert_eq!(progress.activity.len(), 50);
            assert!(progress
                .activity
                .iter()
                .all(|activity| activity.url.starts_with(&review_url(slug))));
        }

        let combined = states["review_combined_workspace"].view().desktop_job_list;
        assert_eq!(combined.mode, JobListMode::Last24Hours);
        assert!(
            combined.truncated
                && combined.scoped_count >= 401
                && combined.hidden_without_fetch_time > 0
        );
        assert_eq!(combined.rows.len(), 400);
        let corpus = &states["review_idle_scored_undated_corpus"];
        let corpus_view = corpus.view();
        assert_eq!(corpus_view.run_state, RunState::Idle);
        assert!(corpus
            .completed_jobs_snapshot()
            .iter()
            .any(|job| job.fetched_utc.is_none()));
        assert!(corpus_view.desktop_job_list.hidden_without_fetch_time > 0);
        assert_eq!(corpus_view.archive_meter.status, ArchiveMeterStatus::Scored);
        assert!(corpus_view.archive_meter.selected_count > 0);

        for (name, expected, exclusions, score_count, picked) in [
            (
                "archive_only_candidate_excluded",
                SignalCandidateDialogDefault::OffEmpty,
                1,
                1,
                0,
            ),
            (
                "archive_one_of_two_candidates_excluded",
                SignalCandidateDialogDefault::OnAllSettled,
                1,
                2,
                1,
            ),
            (
                "archive_every_score_failed",
                SignalCandidateDialogDefault::OffEmpty,
                0,
                0,
                0,
            ),
        ] {
            let state = &states[name];
            assert_eq!(
                state.signal_exclusions().excluded().len(),
                exclusions,
                "{name}"
            );
            assert_eq!(state.signal_candidate_cache().len(), score_count, "{name}");
            let UiCommand::ShowArchiveDialog(request) = archive_command(state.clone());
            assert_eq!(request.signal_candidate_default, expected, "{name}");
            assert_eq!(request.signal_candidate_count, picked, "{name}");
            assert_eq!(
                request.signal_candidate_scored_count as usize, score_count,
                "{name}"
            );
            assert_eq!(
                request.signal_candidate_excluded_count, exclusions,
                "{name}"
            );
            assert_eq!(request.full_archive_excluded_count, exclusions, "{name}");
            assert_eq!(
                request.signal_candidate_failed_count,
                u32::from(score_count == 0),
                "{name}"
            );
            if score_count == 0 {
                let progress = state.view().signal_candidate_rows;
                assert!(!progress.is_empty());
                assert!(progress
                    .iter()
                    .all(|row| matches!(row.state_label, SignalCandidateRowState::Failed { .. })));
                assert!(request.signal_candidate_scoring_total > 0);
                assert_eq!(
                    request.signal_candidate_scoring_done,
                    request.signal_candidate_scoring_total
                );
            }
        }
    }
}
