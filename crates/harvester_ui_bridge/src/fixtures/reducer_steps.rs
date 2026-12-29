//! Reducer steps and model replies that several fixture topics share.

use std::collections::HashMap;

use chrono::{DateTime, Utc};
use harvester_core::{
    AppState, CompletedJobSnapshot, Effect, LinkSnapshotRecord, LlmResultKind, Msg,
};
use harvester_engine::llm::prompt::PromptId;

const FIXTURE_TIME: i64 = 1_700_000_000;

pub(super) fn triage_load_request(mut state: AppState) -> (AppState, u64) {
    for second in 1..=20 {
        let (next, effects) = update(state, Msg::tick_at(time(second)));
        state = next;
        if let Some(request_id) = triage_load_id(&effects) {
            return (state, request_id);
        }
    }
    panic!("fixture triage load request was not emitted");
}

pub(super) fn add_llm_metadata(state: AppState) -> AppState {
    // These fixtures model completed startup hydration, preserving their existing stores.
    let state = harvester_core::fixture_support::hydrate_fixture_result_stores(state);
    let state = reduce(
        state,
        Msg::BriefingCheckpointLoaded {
            invalid_date: false,
            since_utc: None,
            portfolio: Default::default(),
        },
    );
    let active_versions = HashMap::from([
        (PromptId::ArticleTriage, 1),
        (PromptId::ArticleSummary, 1),
        (PromptId::ArticleSignalCandidate, 1),
    ]);
    let effective_models = HashMap::from([
        (PromptId::ArticleTriage, "fixture-triage-model".to_string()),
        (
            PromptId::ArticleSummary,
            "fixture-summary-model".to_string(),
        ),
        (
            PromptId::ArticleSignalCandidate,
            "fixture-signal-model".to_string(),
        ),
    ]);
    let state = reduce(
        state,
        Msg::LlmMetadataLoaded {
            active_versions,
            effective_models,
        },
    );
    let state = reduce(state, Msg::PromptTemplateFilesLoaded);
    reduce(
        state,
        Msg::PromptContextsLoaded {
            contexts: HashMap::new(),
        },
    )
}

pub(super) fn request_id(effects: &[Effect], prompt_id: PromptId, stage: &str) -> u64 {
    effects
        .iter()
        .find_map(|effect| match effect {
            Effect::RequestLlmCompletion {
                request_id,
                prompt_id: actual,
                ..
            } if *actual == prompt_id => Some(*request_id),
            _ => None,
        })
        .unwrap_or_else(|| panic!("fixture {stage} LLM request: {effects:?}"))
}

pub(super) fn triage_success(request_id: u64, priority: u8) -> Msg {
    Msg::LlmCompleted {
        request_id,
        result: LlmResultKind::Success {
            output_json: format!(
                r#"{{"category":"news","priority":{priority},"tags":["fixture","review"],"rationale":"fixture"}}"#
            ),
            input_tokens: 10,
            output_tokens: 5,
            prompt_version: 1,
            resolved_model: "fixture-triage-model".into(),
        },
        metadata: None,
    }
}

pub(super) fn summary_success(request_id: u64) -> Msg {
    Msg::LlmCompleted {
        request_id,
        result: LlmResultKind::Success {
            output_json: r#"{"title":"Fixture summary","summary":"A fixture **summary** with a [Fixture link](https://fixture.invalid/link).","key_points":["Fixture point"]}"#.into(),
            input_tokens: 10,
            output_tokens: 5,
            prompt_version: 1,
            resolved_model: "fixture-summary-model".into(),
        },
        metadata: None,
    }
}

pub(super) fn signal_success(request_id: u64) -> Msg {
    Msg::LlmCompleted {
        request_id,
        result: LlmResultKind::Success {
            output_json: r#"{"signal_score":84,"signal_key":"fixture-signal","themes":["fixture-theme"],"draft_gist":"Fixture outlet reports a concrete event with enough detail for review.","source_tier":"Tier1","confidence":"High","reasoning":"Fixture evidence is concrete and relevant."}"#.into(),
            input_tokens: 10,
            output_tokens: 5,
            prompt_version: 1,
            resolved_model: "fixture-signal-model".into(),
        },
        metadata: None,
    }
}

pub(super) fn completed_job(url: &str, seconds: i64) -> CompletedJobSnapshot {
    CompletedJobSnapshot {
        url: url.into(),
        tokens: Some(42),
        bytes: Some(1024),
        links: vec![LinkSnapshotRecord {
            url: "https://example.invalid/link".into(),
            downloaded_path: None,
        }],
        final_url: None,
        fetched_utc: Some(format!("1970-01-01T00:00:0{seconds}Z")),
    }
}

pub(super) fn completed_job_with_fetch(
    url: &str,
    fetched_utc: Option<DateTime<Utc>>,
) -> CompletedJobSnapshot {
    CompletedJobSnapshot {
        url: url.into(),
        tokens: Some(42),
        bytes: Some(1024),
        links: Vec::new(),
        final_url: None,
        fetched_utc: fetched_utc.map(|timestamp| timestamp.to_rfc3339()),
    }
}

pub(super) fn reduce(state: AppState, msg: Msg) -> AppState {
    update(state, msg).0
}

pub(super) fn time(offset_seconds: i64) -> DateTime<Utc> {
    DateTime::from_timestamp(FIXTURE_TIME + offset_seconds, 0)
        .expect("fixture timestamp")
        .with_timezone(&Utc)
}

pub(super) fn update(mut state: AppState, msg: Msg) -> (AppState, Vec<Effect>) {
    // Mirror the effect worker's metadata publication before its window delta.
    if let Msg::TriageArticlesLoaded { request_id, delta } = &msg {
        state = harvester_core::update(
            state,
            Msg::SavedArticlesLoaded {
                request_id: *request_id,
                articles: delta.members.clone(),
            },
        )
        .0;
    }
    let (state, effects) = harvester_core::update(state, msg);
    harvester_core::fixture_support::complete_processing_start(state, effects, 100_000)
}

pub(super) fn triage_load_id(effects: &[Effect]) -> Option<u64> {
    effects.iter().find_map(|effect| match effect {
        Effect::LoadArticlesForTriage { request_id, .. } => Some(*request_id),
        _ => None,
    })
}
