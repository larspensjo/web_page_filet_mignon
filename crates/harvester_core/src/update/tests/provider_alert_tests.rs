use super::*;
use harvester_engine::llm::QuotaOrigin;

fn summary_articles(count: usize) -> (Vec<crate::briefing::LoadedArticle>, String) {
    let articles = (0..count)
        .map(|i| crate::briefing::LoadedArticle {
            url: format!("https://provider-alert.example/{i}"),
            source_title: Some(format!("Article {i}")),
            prepared_text: std::iter::repeat_n(format!("article-{i}-content"), 220)
                .collect::<Vec<_>>()
                .join(" "),
            content_hash: format!("provider-alert-hash-{i}"),
            fetched_utc: None,
        })
        .collect();
    (articles, "Provider alert collection".to_string())
}

fn start_summary_run(count: usize, max_in_flight: usize) -> (AppState, Vec<u64>) {
    let mut state = AppState::new();
    state.set_llm_max_in_flight(max_in_flight);
    let (articles, _collection_text) = summary_articles(count);
    let state = start_briefing_after_triage(state, articles.clone());
    let (state, effects) = crate::update::test_support::summarize(state, articles);
    let request_ids = effects
        .iter()
        .filter_map(|effect| match effect {
            Effect::RequestLlmCompletion {
                request_id,
                prompt_id: harvester_engine::llm::prompt::PromptId::ArticleSummary,
                ..
            } => Some(*request_id),
            _ => None,
        })
        .collect();
    (state, request_ids)
}

fn refused(reason: &str) -> LlmResultKind {
    LlmResultKind::AccessRefused {
        reason: reason.into(),
    }
}

fn budget_update() -> Msg {
    Msg::LlmQuotaUsageUpdated {
        reset_generation: 0,
        usage: crate::LlmQuotaUsage {
            calls: 1,
            input_tokens: 10,
            output_tokens: 20,
            cost_microdollars: 27,
        },
        budget_exceeded: Some(harvester_engine::llm::RunBudgetExceeded::InputTokens),
    }
}

#[test]
fn budget_marker_halts_dispatch_without_an_owner() {
    let (state, _) = start_summary_run(3, 1);
    let (state, _) = deliver(state, 99_999, success_result("unowned"));
    let (state, effects) = update(state, budget_update());
    assert_eq!(state.model_dispatch_halt_kind(), Some("run_quota"));
    assert_eq!(state.briefing().pending_count(), 0);
    assert!(next_summary_request(&effects).is_none());
    assert_eq!(state.view().llm_quota.used, 1);
    assert_eq!(state.llm_quota().usage.cost_microdollars, 27);
}

#[test]
fn budget_marker_does_not_replace_an_earlier_key_refusal() {
    let (state, ids) = start_summary_run(2, 2);
    let (state, _) = deliver(state, ids[0], refused("first refusal"));
    let (state, _) = update(state, budget_update());
    assert_eq!(state.model_dispatch_halt_reason(), Some("first refusal"));
    assert_eq!(state.llm_quota().usage.cost_microdollars, 27);
}

#[test]
fn results_in_flight_after_the_halt_are_kept() {
    let (state, ids) = start_summary_run(2, 2);
    let (state, _) = update(state, budget_update());
    let (state, _) = deliver(state, ids[0], success_result("Crossing"));
    assert_eq!(state.article_model_requests_in_flight(), 1);
    let (state, effects) = deliver(state, ids[1], success_result("In flight"));
    assert_eq!(state.briefing().completed_summary_count(), 2);
    assert_eq!(state.briefing().failed_summary_count(), 0);
    assert!(effects
        .iter()
        .any(|e| matches!(e, Effect::SaveResults { .. })));
    assert_eq!(
        state.run_completion_notice().unwrap().ai_stopped_message.as_deref(),
        Some("AI budget for this run used up (quota exceeded: too many LLM input tokens this run). Start another run to process the rest.")
    );
}

#[test]
fn several_refusals_in_flight_set_one_halt_and_one_notice() {
    let (state, ids) = start_summary_run(5, 3);
    assert_eq!(ids.len(), 3);
    let (state, effects) = deliver(state, ids[0], refused("first refusal"));
    assert_eq!(
        state.model_dispatch_halt_reason(),
        Some("first refusal"),
        "first refusal must halt dispatch"
    );
    assert!(next_summary_request(&effects).is_none());
    assert_eq!(state.article_model_requests_in_flight(), 2);
    assert!(state.run_completion_notice().is_none());
    let (state, _) = deliver(state, ids[1], refused("second refusal"));
    assert_eq!(state.model_dispatch_halt_reason(), Some("first refusal"));
    assert!(state.run_completion_notice().is_none());
    let (state, _) = deliver(state, ids[2], success_result("Article 2"));
    assert_eq!(state.briefing().completed_summary_count(), 1);
    assert_eq!(state.article_model_requests_in_flight(), 0);
    let notice = state.run_completion_notice().expect("drained run notice");
    assert_eq!(
        notice.ai_stopped_message.as_deref(),
        Some("The AI provider refused the API key. Check the key, then start another run.")
    );
    let (state, _) = update(state, Msg::RunFinishedNoticeDismissed);
    let (state, _) = update(state, Msg::PipelineRunAdvance);
    assert!(state.run_completion_notice().is_none());
}

#[test]
fn refusal_after_credit_halt_reports_access_refused() {
    let (state, ids) = start_summary_run(2, 2);
    let (state, _) = deliver(state, ids[0], quota_result(QuotaOrigin::Provider));
    assert_eq!(state.model_dispatch_halt_kind(), Some("provider_credits"));
    assert!(state.run_completion_notice().is_none());
    let (state, _) = deliver(state, ids[1], refused("late refusal"));
    assert_eq!(
        state.model_dispatch_halt_kind(),
        Some("ai_access_refused"),
        "credit halt masked the key refusal"
    );
    assert_eq!(
        state
            .run_completion_notice()
            .unwrap()
            .ai_stopped_message
            .as_deref(),
        Some("The AI provider refused the API key. Check the key, then start another run.")
    );
    let (state, _) = update(state, Msg::RunFinishedNoticeDismissed);
    let (state, _) = update(state, Msg::PipelineRunAdvance);
    assert!(state.run_completion_notice().is_none());
}

#[test]
fn refusal_after_run_quota_reports_access_refused() {
    let (state, ids) = start_summary_run(2, 2);
    let (state, _) = deliver(state, ids[0], quota_result(QuotaOrigin::SessionBudget));
    assert_eq!(state.model_dispatch_halt_kind(), Some("run_quota"));
    let (state, _) = deliver(state, ids[1], refused("late refusal"));
    assert_eq!(state.model_dispatch_halt_kind(), Some("ai_access_refused"));
}

#[test]
fn refusal_after_rate_limit_reports_access_refused() {
    let (mut state, ids) = start_summary_run(4, 4);
    for &id in &ids[..3] {
        state = deliver(state, id, rate_limited_result()).0;
    }
    assert_eq!(state.model_dispatch_halt_kind(), Some("rate_limit"));
    let (state, _) = deliver(state, ids[3], refused("late refusal"));
    assert_eq!(state.model_dispatch_halt_kind(), Some("ai_access_refused"));
}

#[test]
fn refused_key_first_survives_a_late_run_quota() {
    let (state, ids) = start_summary_run(2, 2);
    let (state, _) = deliver(state, ids[0], refused("first refusal"));
    let (state, _) = deliver(state, ids[1], quota_result(QuotaOrigin::SessionBudget));
    assert_eq!(
        state.model_dispatch_halt_reason(),
        Some("first refusal"),
        "late quota replaced refusal"
    );
}

#[test]
fn refused_key_halt_clears_when_a_new_run_starts() {
    let (state, ids) = start_summary_run(1, 1);
    let (state, _) = deliver(state, ids[0], refused("denied"));
    assert!(
        state.provider_dispatch_halted(),
        "missing halt before restart"
    );
    let (state, effects) = crate::update(
        state,
        Msg::PipelineRunRequested {
            scope: crate::PipelineRunScope::Resume,
        },
    );
    assert!(effects.contains(&Effect::ResetRunQuotas));
    assert!(state.model_dispatch_halt_reason().is_none());
}

#[test]
fn refused_key_halt_clears_at_interactive_triage_start() {
    let (state, ids) = start_summary_run(1, 1);
    let (mut state, _) = deliver(state, ids[0], refused("denied"));
    assert!(
        state.provider_dispatch_halted(),
        "missing halt before interactive triage"
    );
    state.set_pre_triage(
        ready_pre_triage_state(&["https://example.com/new"])
            .pre_triage()
            .clone(),
    );
    // Exercise the interactive handoff without the new run's separate budget reset.
    crate::update::triage::start_triage_from_pretriage(&mut state);
    assert!(state.model_dispatch_halt_reason().is_none());
}

fn rate_limited_result() -> LlmResultKind {
    LlmResultKind::RateLimited {
        reason: "provider rate limited".to_string(),
    }
}

fn success_result(title: &str) -> LlmResultKind {
    LlmResultKind::Success {
        output_json: summary_json(title),
        input_tokens: 10,
        output_tokens: 5,
        prompt_version: 1,
        resolved_model: "test-model".to_string(),
    }
}

fn quota_result(origin: QuotaOrigin) -> LlmResultKind {
    LlmResultKind::QuotaExhausted {
        reason: match origin {
            QuotaOrigin::Provider => "provider quota exhausted: billing",
            QuotaOrigin::SessionBudget => "session call quota exhausted",
        }
        .to_string(),
        origin,
    }
}

fn deliver(state: AppState, request_id: u64, result: LlmResultKind) -> (AppState, Vec<Effect>) {
    update(
        state,
        Msg::LlmCompleted {
            request_id,
            result,
            metadata: None,
        },
    )
}

fn next_summary_request(effects: &[Effect]) -> Option<u64> {
    request_id_for_prompt(
        effects,
        harvester_engine::llm::prompt::PromptId::ArticleSummary,
    )
}

#[test]
fn three_consecutive_rate_limited_summaries_stop_run_and_retain_reason() {
    init_logging();
    let (state, requests) = start_summary_run(5, 1);
    let request_id = requests[0];
    let (state, effects) = deliver(state, request_id, rate_limited_result());
    let request_id = next_summary_request(&effects).expect("second summary request");
    let (state, effects) = deliver(state, request_id, rate_limited_result());
    let request_id = next_summary_request(&effects).expect("third summary request");
    let (state, _) = deliver(state, request_id, rate_limited_result());

    assert_eq!(state.briefing().pending_count(), 0);
    assert!(state.briefing().failed_summary_count() >= 3);
    assert_eq!(
        state.model_dispatch_halt_reason(),
        Some("provider rate limited")
    );
}

#[test]
fn single_rate_limited_summary_does_not_stop_run() {
    init_logging();
    let (state, requests) = start_summary_run(5, 1);
    let (state, effects) = deliver(state, requests[0], rate_limited_result());
    let next = next_summary_request(&effects).expect("next summary request");
    let (state, _) = deliver(state, next, success_result("Article 1"));

    assert_eq!(state.briefing().failed_summary_count(), 1);
    assert!(state.briefing().pending_count() > 0 || state.briefing().in_progress_count() > 0);
}

#[test]
fn interleaved_unrelated_success_does_not_reset_counter() {
    init_logging();
    let (state, requests) = start_summary_run(5, 1);
    let (state, effects) = deliver(state, requests[0], rate_limited_result());
    let second = next_summary_request(&effects).expect("second summary request");
    let (state, effects) = deliver(state, second, rate_limited_result());
    let third = next_summary_request(&effects).expect("third summary request");
    let (state, _) = deliver(state, 99_999, success_result("unrelated"));
    let (state, _) = deliver(state, third, rate_limited_result());

    assert_eq!(
        state.model_dispatch_halt_reason(),
        Some("provider rate limited")
    );
    assert_eq!(state.briefing().pending_count(), 0);
}

#[test]
fn provider_quota_exhausted_summary_halts_immediately_with_credit_reason() {
    init_logging();
    let (state, requests) = start_summary_run(5, 1);
    let (state, _) = deliver(state, requests[0], quota_result(QuotaOrigin::Provider));

    assert_eq!(
        state.model_dispatch_halt_reason(),
        Some("provider quota exhausted: billing")
    );
    assert_eq!(state.briefing().pending_count(), 0);
    assert_eq!(state.briefing().failed_summary_count(), 5);
}

#[test]
fn run_budget_quota_exhausted_stops_run_with_run_limit_reason() {
    init_logging();
    let (state, requests) = start_summary_run(5, 1);
    let (state, _) = deliver(state, requests[0], quota_result(QuotaOrigin::SessionBudget));

    assert_eq!(
        state.run_quota_halt_reason(),
        Some("session call quota exhausted")
    );
    assert_eq!(state.briefing().pending_count(), 0);
    assert_eq!(state.briefing().failed_summary_count(), 5);
}

#[test]
fn stale_budget_marker_after_new_run_start_does_not_halt_dispatch() {
    let (state, requests) = start_summary_run(1, 1);
    let (state, _) = update(state, budget_update());
    let (state, _) = deliver(state, requests[0], success_result("Crossing"));
    assert_eq!(state.model_dispatch_halt_kind(), Some("run_quota"));

    let (state, _) = start_triage_for_test(state, loaded_triage_articles(3));
    assert!(state.model_dispatch_halt_reason().is_none());
    assert_eq!(state.triage().pending_count(), 2);
    // An unowned request finished before the worker processed the reset.
    let (state, _) = update(state, budget_update());
    assert!(state.model_dispatch_halt_reason().is_none());
    assert_eq!(state.triage().pending_count(), 2);
    assert_eq!(state.triage().failed_count(), 0);
    assert_eq!(state.llm_quota().usage, crate::LlmQuotaUsage::default());
}

#[test]
fn stale_quota_completion_after_new_run_start_does_not_halt_dispatch() {
    init_logging();
    let (mut state, requests) = start_summary_run(3, 2);
    assert_eq!(requests.len(), 2);
    // Replacing the session leaves the old worker completion unowned.
    state.set_briefing(crate::briefing::BriefingSession::new_loading());
    let (state, _) = deliver(state, requests[1], quota_result(QuotaOrigin::SessionBudget));

    assert!(state.model_dispatch_halt_reason().is_none());
    assert!(state.view().ai_unavailable_message.is_none());
}

#[test]
fn provider_credit_halt_resets_when_triage_starts_again() {
    init_logging();
    let mut state = AppState::new();
    state.set_llm_max_in_flight(1);
    let (state, effects) = start_triage_for_test(state, loaded_triage_articles(3));
    let id = request_id_for_prompt(
        &effects,
        harvester_engine::llm::prompt::PromptId::ArticleTriage,
    )
    .unwrap();
    let (state, _) = deliver(state, id, quota_result(QuotaOrigin::Provider));
    assert!(state.model_dispatch_halt_reason().is_some());
    let (state, effects) = start_triage_for_test(state, loaded_triage_articles(2));
    assert!(request_id_for_prompt(
        &effects,
        harvester_engine::llm::prompt::PromptId::ArticleTriage
    )
    .is_some());
    assert!(state.model_dispatch_halt_reason().is_none());
}

#[test]
fn run_quota_halt_resets_when_the_next_run_starts() {
    init_logging();
    let mut state = AppState::new();
    state.set_llm_max_in_flight(1);
    let (state, effects) = start_triage_for_test(state, loaded_triage_articles(3));
    let id = request_id_for_prompt(
        &effects,
        harvester_engine::llm::prompt::PromptId::ArticleTriage,
    )
    .unwrap();
    let (state, _) = deliver(state, id, quota_result(QuotaOrigin::SessionBudget));
    assert_eq!(
        state.run_quota_halt_reason(),
        Some("session call quota exhausted")
    );
    assert!(state.run_progress().unwrap().terminal);
    let (state, effects) = start_triage_for_test(state, loaded_triage_articles(2));
    assert!(request_id_for_prompt(
        &effects,
        harvester_engine::llm::prompt::PromptId::ArticleTriage
    )
    .is_some());
    assert!(state.model_dispatch_halt_reason().is_none());
}

#[test]
fn three_consecutive_rate_limited_triage_results_stop_triage_run() {
    init_logging();
    let mut state = AppState::new();
    state.set_llm_max_in_flight(1);
    let (mut state, effects) = start_triage_for_test(state, loaded_triage_articles(5));
    let mut request_id = request_id_for_prompt(
        &effects,
        harvester_engine::llm::prompt::PromptId::ArticleTriage,
    )
    .expect("first triage request");

    for _ in 0..3 {
        let (next_state, effects) = deliver(state, request_id, rate_limited_result());
        state = next_state;
        if let Some(next) = request_id_for_prompt(
            &effects,
            harvester_engine::llm::prompt::PromptId::ArticleTriage,
        ) {
            request_id = next;
        }
    }

    assert_eq!(state.triage().pending_count(), 0);
    assert_eq!(
        state.model_dispatch_halt_reason(),
        Some("provider rate limited")
    );
    let (state, effects) = start_triage_for_test(state, loaded_triage_articles(2));
    assert!(request_id_for_prompt(
        &effects,
        harvester_engine::llm::prompt::PromptId::ArticleTriage
    )
    .is_some());
    assert!(state.model_dispatch_halt_reason().is_none());
}

#[test]
fn recovered_success_resets_exhausted_rate_limit_halt_counter() {
    let (state, ids) = start_summary_run(7, 1);
    let (state, effects) = deliver(state, ids[0], rate_limited_result());
    let id = next_summary_request(&effects).unwrap();
    let (state, effects) = deliver(state, id, rate_limited_result());
    let id = next_summary_request(&effects).unwrap();
    let mut metadata = harvester_engine::llm::LlmRunMetadata::stub();
    metadata.rate_limit_retries = 2;
    let (state, effects) = update(
        state,
        Msg::LlmCompleted {
            request_id: id,
            result: success_result("recovered"),
            metadata: Some(metadata),
        },
    );
    assert!(state.model_dispatch_halt_reason().is_none());
    let id = next_summary_request(&effects).unwrap();
    let (state, effects) = deliver(state, id, rate_limited_result());
    let id = next_summary_request(&effects).unwrap();
    let (state, _) = deliver(state, id, rate_limited_result());
    assert!(
        state.model_dispatch_halt_reason().is_none(),
        "recovered success reset the counter"
    );
    assert_eq!(state.briefing().completed_summary_count(), 1);
}

fn system_failure() -> LlmResultKind {
    LlmResultKind::SystemFailure {
        reason: crate::SystemFailureReason::WorkerFault { stopping: false },
    }
}

fn summary_sequence(results: impl IntoIterator<Item = LlmResultKind>, count: usize) -> AppState {
    let (mut state, _) = start_summary_run(count, 1);
    for result in results {
        let id = state
            .pending_llm_request_ids()
            .next()
            .expect("expected another dispatch");
        state = deliver(state, id, result).0;
    }
    state
}

#[test]
fn three_system_failures_in_a_row_halt() {
    let state = summary_sequence([system_failure(), system_failure()], 5);
    let id = state.pending_llm_request_ids().next().unwrap();
    let state = deliver(state, 99_999, success_result("unrelated")).0;
    let (state, effects) = deliver(state, id, system_failure());
    assert!(next_summary_request(&effects).is_none());
    assert_eq!(state.model_dispatch_halt_kind(), Some("system_failure"));
    assert_eq!(state.article_model_requests_in_flight(), 0);
    assert_eq!(state.briefing().pending_count(), 0);
}

#[test]
fn success_resets_the_streak() {
    let state = summary_sequence(
        [
            system_failure(),
            system_failure(),
            success_result("recovered"),
            system_failure(),
            rate_limited_result(),
            system_failure(),
            rate_limited_result(),
        ],
        8,
    );
    assert_eq!(state.model_dispatch_halt_kind(), None);
    let id = state.pending_llm_request_ids().next().unwrap();
    let state = deliver(state, id, system_failure()).0;
    assert_eq!(state.model_dispatch_halt_kind(), Some("system_failure"));
}

#[test]
fn validation_failure_neither_counts_nor_resets() {
    let state = summary_sequence(
        [
            system_failure(),
            system_failure(),
            LlmResultKind::ValidationFailed {
                reason: "invalid".into(),
                raw_response: "{}".into(),
            },
        ],
        4,
    );
    assert_eq!(state.model_dispatch_halt_kind(), None);
    let id = state.pending_llm_request_ids().next().unwrap();
    let state = deliver(state, id, system_failure()).0;
    assert_eq!(state.model_dispatch_halt_kind(), Some("system_failure"));
}

#[test]
fn streak_starts_at_zero_in_a_run_with_an_empty_article_set() {
    for failure in [rate_limited_result(), system_failure()] {
        let mut state = summary_sequence([failure.clone(), failure.clone()], 2);
        assert!(state.run_progress().unwrap().is_terminal());
        crate::update::test_support::arm_admitted(&mut state);
        state.pipeline_admission.as_mut().unwrap().intake_open = true;
        crate::update::waves::admit_triage(&mut state, Vec::new());
        assert_eq!(state.article_model_requests_in_flight(), 0);
        let request_id = state.alloc_triage_request_id();
        state.set_triage_in_flight(request_id);
        let (state, _) = crate::update(
            state,
            Msg::TriageArticlesLoaded {
                request_id,
                delta: harvester_engine::TriageArticleDelta::full_window(
                    loaded_triage_articles(2),
                    100_000,
                ),
            },
        );
        let id = state.pending_llm_request_ids().next().unwrap();
        let state = deliver(state, id, failure).0;
        assert_eq!(state.model_dispatch_halt_kind(), None);
        assert_eq!(state.article_model_requests_in_flight(), 1);
    }
}

#[test]
fn system_failure_notice_excludes_the_provider_body() {
    let failure = LlmResultKind::SystemFailure {
        reason: crate::SystemFailureReason::Request {
            kind: harvester_engine::llm::handle::SystemFailureKind::Http(503),
            detail: "HTTP 503 error: <html>outage</html>".into(),
        },
    };
    let state = summary_sequence([system_failure(), system_failure(), failure], 3);
    let notice = state.run_failures().halt_notice.unwrap();
    assert!(!notice.contains("outage"));
    assert_eq!(
        notice,
        "AI requests stopped after repeated connection or system failures (HTTP 503). Start another run later to process the rest."
    );
    assert_eq!(
        state
            .run_completion_notice()
            .unwrap()
            .ai_stopped_message
            .as_ref(),
        Some(&notice)
    );
}

#[test]
fn system_failure_notice_says_start_another_run_later() {
    let state = summary_sequence([system_failure(), system_failure(), system_failure()], 3);
    let notice = "AI requests stopped after repeated connection or system failures (AI worker fault). Start another run later to process the rest.";
    assert_eq!(state.run_failures().halt_notice.as_deref(), Some(notice));
    assert_eq!(
        state
            .run_completion_notice()
            .unwrap()
            .ai_stopped_message
            .as_deref(),
        Some(notice)
    );
    let (state, _) = crate::update(
        state,
        Msg::PipelineRunRequested {
            scope: crate::PipelineRunScope::Resume,
        },
    );
    assert_eq!(state.model_dispatch_halt_kind(), None);
}

#[test]
fn system_failure_halt_precedence() {
    use crate::state::ModelDispatchHalt::*;
    for other in [
        AccessRefused("key".into()),
        WorkerStopped,
        RunQuota("budget".into()),
        RateLimit("rate".into()),
        ProviderCredits("credits".into()),
    ] {
        let system = SystemFailure("offline".into());
        for system_first in [true, false] {
            let mut state = AppState::new();
            let (first, second) = if system_first {
                (&system, &other)
            } else {
                (&other, &system)
            };
            state.halt_model_dispatch(first.clone());
            state.halt_model_dispatch(second.clone());
            let expected = if matches!(other, RateLimit(_) | ProviderCredits(_)) {
                first
            } else {
                &other
            };
            assert_eq!(state.model_dispatch_halt(), Some(expected));
        }
    }
}
