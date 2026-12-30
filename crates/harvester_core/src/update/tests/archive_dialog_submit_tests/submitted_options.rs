//! How the choices made in the dialog reach the export.

use super::*;

#[test]
fn archive_dialog_submitted_validates_basename_and_checkpoint_flag() {
    init_logging();
    let since = chrono::DateTime::parse_from_rfc3339("2026-03-21T18:17:00Z")
        .unwrap()
        .with_timezone(&chrono::Utc);
    let state = add_completed_job_for_test(AppState::new(), "https://example.com/1");
    let (state, _) = update(state, Msg::ArchiveClicked);
    let request_id = state.archive_request_id();

    let (_state, effects) = update(
        state,
        Msg::ArchiveDialogSubmitted {
            request_id,
            basename: "custom-archive.md".to_string(),
            set_checkpoint: true,
            submitted_at: since - chrono::TimeDelta::microseconds(1),
            use_summaries: false,
            use_signal_candidates: false,
        },
    );
    let effect = effects
        .into_iter()
        .find(|effect| matches!(effect, Effect::ArchiveRequested { .. }))
        .expect("ArchiveRequested effect expected");
    match effect {
        Effect::ArchiveRequested {
            request_id,
            basename,
            external,
            ordered_urls,
            window,
            requested_checkpoint,
            use_summaries,
            summaries,
            annotations: _,
            priority_snapshot: _,
            folds: _,
        } => {
            assert!(external.is_none());
            assert_eq!(request_id, 1);
            assert_eq!(basename, "custom-archive.md");
            assert_eq!(ordered_urls.len(), 0);
            assert!(window.since_utc().is_none());
            assert_eq!(window.until_utc(), since);
            assert_eq!(requested_checkpoint, Some(since));
            assert!(!use_summaries);
            assert!(summaries.is_empty());
        }
        _ => unreachable!(),
    }
}

#[test]
fn archive_dialog_submitted_with_only_pre_triage_ready_exports_zero_urls() {
    init_logging();
    let since = chrono::DateTime::parse_from_rfc3339("2026-03-21T18:17:00Z")
        .unwrap()
        .with_timezone(&chrono::Utc);
    let state = ready_pre_triage_state(&["https://example.com/1"]);
    let (state, _) = update(state, Msg::ArchiveClicked);
    let request_id = state.archive_request_id();

    let (_state, effects) = submit_archive(state, request_id, since, false);
    let effect = effects
        .into_iter()
        .find(|effect| matches!(effect, Effect::ArchiveRequested { .. }))
        .expect("ArchiveRequested effect expected");
    match effect {
        Effect::ArchiveRequested {
            ordered_urls,
            window,
            requested_checkpoint,
            ..
        } => {
            assert_eq!(ordered_urls, Vec::<String>::new());
            assert!(window.since_utc().is_none());
            assert_eq!(window.until_utc(), since);
            assert_eq!(requested_checkpoint, None);
        }
        _ => unreachable!(),
    }
}

#[test]
fn archive_submitted_with_use_summaries_true_and_cached_summary_populates_map() {
    use crate::briefing::ArticleSummaryResult;
    use crate::summary_cache::SummaryCacheKey;
    use harvester_engine::archive_url_key;
    use harvester_engine::llm::dto::SummaryEntities;
    use harvester_engine::llm::prompt::PromptId;

    init_logging();
    let url = "https://triage-complete.com/0".to_string();
    let mut state = complete_triage_state_for_test(1);
    state.store_summary_result(
        SummaryCacheKey {
            content_hash: "hash-tc-0".to_string(),
            prompt_id: PromptId::ArticleSummary,
            prompt_version: 4,
            model_id: "model".to_string(),
            context_hash: "ctx".to_string(),
        },
        ArticleSummaryResult {
            title: "Art".to_string(),
            summary: "compact".to_string(),
            key_points: vec!["point one".to_string()],
            input_tokens: 10,
            output_tokens: 5,
            entities: SummaryEntities::default(),
        },
        "2026-04-01T00:00:00Z".to_string(),
    );

    let (state, _) = update(state, Msg::ArchiveClicked);
    let request_id = state.archive_request_id();
    let (_state, effects) = update(
        state,
        Msg::ArchiveDialogSubmitted {
            request_id,
            basename: "archive.md".to_string(),
            set_checkpoint: false,
            submitted_at: "2026-09-29T00:00:00Z".parse().unwrap(),
            use_summaries: true,
            use_signal_candidates: false,
        },
    );
    let effect = effects
        .into_iter()
        .find(|effect| matches!(effect, Effect::ArchiveRequested { .. }))
        .expect("ArchiveRequested effect expected");
    match effect {
        Effect::ArchiveRequested {
            use_summaries,
            summaries,
            ..
        } => {
            assert!(use_summaries);
            let body = summaries
                .get(&archive_url_key(&url))
                .expect("summary body for url");
            assert!(body.contains("## Summary\ncompact"));
            assert!(body.contains("## Key Points\n- point one"));
        }
        _ => unreachable!(),
    }
}

#[test]
fn archive_submitted_with_use_summaries_false_emits_empty_summary_map() {
    init_logging();
    let state = complete_triage_state_for_test(1);
    let (state, _) = update(state, Msg::ArchiveClicked);
    let request_id = state.archive_request_id();

    let (_state, effects) = submit_archive(
        state,
        request_id,
        "2026-09-29T00:00:00Z".parse().unwrap(),
        false,
    );
    let effect = effects
        .into_iter()
        .find(|effect| matches!(effect, Effect::ArchiveRequested { .. }))
        .expect("ArchiveRequested effect expected");
    match effect {
        Effect::ArchiveRequested {
            use_summaries,
            summaries,
            ..
        } => {
            assert!(!use_summaries);
            assert!(summaries.is_empty());
        }
        _ => unreachable!(),
    }
}

#[test]
fn archive_dialog_submitted_rejects_invalid_basename() {
    init_logging();
    let state = add_completed_job_for_test(AppState::new(), "https://example.com/1");
    let (state, _) = update(state, Msg::ArchiveClicked);
    let (_, effects) = update(
        state,
        Msg::ArchiveDialogSubmitted {
            request_id: 1,
            basename: "../bad.md".to_string(),
            set_checkpoint: true,
            submitted_at: chrono::Utc::now(),
            use_summaries: false,
            use_signal_candidates: false,
        },
    );
    assert!(effects.is_empty());
}
