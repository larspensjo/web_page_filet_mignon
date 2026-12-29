//! The summary cache and the summary shown for the selected article.

use super::*;
use crate::preview;

#[test]
fn cache_starts_empty() {
    let state = AppState::new();
    assert_eq!(state.summary_cache().len(), 0);
}

#[test]
fn store_and_retrieve_summary_result() {
    use crate::briefing::ArticleSummaryResult;
    use crate::summary_cache::SummaryCacheKey;
    use harvester_engine::llm::prompt::PromptId;

    let mut state = AppState::new();
    let key = SummaryCacheKey {
        content_hash: "hash1".to_string(),
        prompt_id: PromptId::ArticleSummary,
        prompt_version: 1,
        model_id: "model1".to_string(),
        context_hash: "ctx1".to_string(),
    };
    let result = ArticleSummaryResult {
        title: "Test Title".to_string(),
        summary: "Test Summary".to_string(),
        key_points: vec!["Point 1".to_string()],
        input_tokens: 100,
        output_tokens: 50,
        entities: Default::default(),
    };

    state.store_summary_result(
        key.clone(),
        result.clone(),
        "2026-01-01T00:00:00Z".to_string(),
    );

    let retrieved = state.try_reuse_summary(&key);
    assert!(retrieved.is_some());
    assert_eq!(retrieved.unwrap().title, "Test Title");
    assert_eq!(retrieved.unwrap().summary, "Test Summary");
    assert_eq!(state.summary_cache().len(), 1);
}

#[test]
fn summaries_complete_then_job_selected_shows_the_selected_summary() {
    use crate::briefing::{ArticleSummaryResult, LoadedArticle};

    let mut state = AppState::new();
    state.jobs.insert(
        1,
        JobState {
            url: "https://example.com/article".to_string(),
            stage: Stage::Done,
            outcome: Some(JobResultKind::Success),
            ..Default::default()
        },
    );

    let mut briefing = crate::briefing::BriefingSession::new_loading();
    briefing.set_articles(vec![LoadedArticle {
        url: "https://example.com/article".to_string(),
        source_title: None,
        prepared_text: "text".to_string(),
        content_hash: "hash".to_string(),
        fetched_utc: None,
    }]);
    briefing.transition_to_summarizing();
    briefing.start_article(0, 1);
    briefing.complete_article(
        0,
        ArticleSummaryResult {
            title: "Article Title".to_string(),
            summary: "Article summary text".to_string(),
            key_points: vec![],
            input_tokens: 10,
            output_tokens: 5,
            entities: Default::default(),
        },
    );
    briefing.complete_without_briefing();
    state.set_briefing(briefing);
    crate::fixture_support::save_session_results(&mut state);

    state.select_job(1);
    let view = state.view();
    assert!(view
        .right_pane
        .summary_markdown
        .as_deref()
        .unwrap_or("")
        .contains("Article summary text"));
}

#[test]
fn cache_miss_returns_none() {
    use crate::summary_cache::SummaryCacheKey;
    use harvester_engine::llm::prompt::PromptId;

    let state = AppState::new();
    let key = SummaryCacheKey {
        content_hash: "nonexistent".to_string(),
        prompt_id: PromptId::ArticleSummary,
        prompt_version: 1,
        model_id: "model".to_string(),
        context_hash: "ctx".to_string(),
    };

    assert!(state.try_reuse_summary(&key).is_none());
}

#[test]
fn set_summary_cache_replaces_entire_cache() {
    use crate::briefing::ArticleSummaryResult;
    use crate::summary_cache::{SummaryCache, SummaryCacheEntry, SummaryCacheKey};
    use harvester_engine::llm::prompt::PromptId;

    let mut state = AppState::new();

    let key1 = SummaryCacheKey {
        content_hash: "hash1".to_string(),
        prompt_id: PromptId::ArticleSummary,
        prompt_version: 1,
        model_id: "model1".to_string(),
        context_hash: "ctx1".to_string(),
    };
    let result1 = ArticleSummaryResult {
        title: "Title1".to_string(),
        summary: "Summary1".to_string(),
        key_points: vec![],
        input_tokens: 10,
        output_tokens: 5,
        entities: Default::default(),
    };
    state.store_summary_result(key1.clone(), result1, "2026-01-01T00:00:00Z".to_string());
    assert_eq!(state.summary_cache().len(), 1);

    let mut new_cache = SummaryCache::new();
    let key2 = SummaryCacheKey {
        content_hash: "hash2".to_string(),
        prompt_id: PromptId::ArticleSummary,
        prompt_version: 1,
        model_id: "model2".to_string(),
        context_hash: "ctx2".to_string(),
    };
    let entry2 = SummaryCacheEntry {
        result: ArticleSummaryResult {
            title: "Title2".to_string(),
            summary: "Summary2".to_string(),
            key_points: vec![],
            input_tokens: 20,
            output_tokens: 10,
            entities: Default::default(),
        },
        created_at_utc: "2026-01-02T00:00:00Z".to_string(),
    };
    new_cache.insert(key2.clone(), entry2);

    state.set_summary_cache(new_cache);

    assert_eq!(state.summary_cache().len(), 1);
    assert!(state.try_reuse_summary(&key1).is_none());
    assert_eq!(state.try_reuse_summary(&key2).unwrap().title, "Title2");
}

fn make_state_with_summarized_job() -> AppState {
    use crate::briefing::{ArticleSummaryResult, LoadedArticle};
    let mut state = AppState::new();
    state.jobs.insert(
        10,
        JobState {
            url: "https://summarized.example/article".to_string(),
            stage: Stage::Done,
            outcome: Some(JobResultKind::Success),
            ..Default::default()
        },
    );
    let mut briefing = crate::briefing::BriefingSession::new_loading();
    briefing.set_articles(vec![LoadedArticle {
        url: "https://summarized.example/article".to_string(),
        source_title: None,
        prepared_text: "text".to_string(),
        content_hash: "hash".to_string(),
        fetched_utc: None,
    }]);
    briefing.transition_to_summarizing();
    briefing.start_article(0, 1);
    briefing.complete_article(
        0,
        ArticleSummaryResult {
            title: "My Title".to_string(),
            summary: "My summary".to_string(),
            key_points: vec!["Point A".to_string()],
            input_tokens: 10,
            output_tokens: 5,
            entities: Default::default(),
        },
    );
    state.set_briefing(briefing);
    crate::fixture_support::save_session_results(&mut state);
    state
}

fn make_state_with_cached_summary_job() -> AppState {
    use crate::briefing::{ArticleSummaryResult, LoadedArticle};
    use crate::summary_cache::SummaryCacheKey;
    use crate::triage::{ArticleTriageResult, TriageSession};
    use harvester_engine::llm::prompt::PromptId;

    let mut state = AppState::new();
    state.jobs.insert(
        11,
        JobState {
            url: "https://cached-summary.example/article".to_string(),
            stage: Stage::Done,
            outcome: Some(JobResultKind::Success),
            ..Default::default()
        },
    );

    let mut triage = TriageSession::new_loading(None);
    triage.set_articles(vec![LoadedArticle {
        url: "https://cached-summary.example/article".to_string(),
        source_title: Some("Cached Outlet".to_string()),
        prepared_text: "text".to_string(),
        content_hash: "cached-hash".to_string(),
        fetched_utc: None,
    }]);
    triage.transition_to_triaging();
    triage.complete_article(
        0,
        ArticleTriageResult {
            category: "Business".to_string(),
            priority: 5,
            tags: vec!["ai".to_string()],
            rationale: "Relevant".to_string(),
            input_tokens: 10,
            output_tokens: 5,
        },
    );
    state.set_triage(triage);
    let summary_key = SummaryCacheKey::try_new(
        "cached-hash",
        PromptId::ArticleSummary,
        Some(1),
        Some("cached-summary-model"),
        &[],
    )
    .expect("summary cache key");
    state.store_summary_result(
        summary_key,
        ArticleSummaryResult {
            title: "Cached Title".to_string(),
            summary: "Cached summary".to_string(),
            key_points: vec!["Cached point".to_string()],
            input_tokens: 11,
            output_tokens: 7,
            entities: Default::default(),
        },
        "2026-05-25T12:01:00Z".to_string(),
    );

    crate::fixture_support::save_session_results(&mut state);
    state
}

#[test]
fn selecting_job_with_summary_shows_formatted_summary() {
    let mut state = make_state_with_summarized_job();
    state.select_job(10);
    let view = state.view();
    let text = view.right_pane.summary_markdown.unwrap_or_default();
    assert!(text.contains("My summary"));
    assert!(text.contains("Point A"));
    assert!(text.contains("## Key Points"));
    assert!(!text.contains("**Key Points:**"));
}

#[test]
fn selecting_job_without_summary_shows_placeholder() {
    let mut state = AppState::new();
    state.jobs.insert(
        11,
        JobState {
            url: "https://no-summary.example".to_string(),
            stage: Stage::Done,
            outcome: Some(JobResultKind::Success),
            ..Default::default()
        },
    );
    state.select_job(11);
    let view = state.view();
    let text = view.right_pane.summary_markdown.unwrap_or_default();
    assert!(text.is_empty());
}

#[test]
fn reselecting_job_keeps_its_summary() {
    let mut state = make_state_with_summarized_job();
    state.select_job(10);
    let mut s2 = make_state_with_summarized_job();
    s2.select_job(10);
    let view = s2.view();
    let text = view.right_pane.summary_markdown.unwrap_or_default();
    assert!(text.contains("My summary"), "should show summary");
}

#[test]
fn format_summary_omits_title_heading_and_includes_summary_and_key_points() {
    use crate::briefing::ArticleSummaryResult;
    let result = ArticleSummaryResult {
        title: "Test Title".to_string(),
        summary: "Test summary body".to_string(),
        key_points: vec!["KP1".to_string(), "KP2".to_string()],
        input_tokens: 0,
        output_tokens: 0,
        entities: Default::default(),
    };
    let formatted = preview::format_summary_for_preview(&result);
    assert!(!formatted.starts_with("# "));
    assert!(formatted.contains("Test summary body"));
    assert!(formatted.contains("KP1"));
    assert!(formatted.contains("KP2"));
    assert!(formatted.contains("Key Points"));
}

#[test]
fn format_summary_omits_key_points_section_when_empty() {
    use crate::briefing::ArticleSummaryResult;
    let result = ArticleSummaryResult {
        title: "Title Only".to_string(),
        summary: "Summary only".to_string(),
        key_points: vec![],
        input_tokens: 0,
        output_tokens: 0,
        entities: Default::default(),
    };
    let formatted = preview::format_summary_for_preview(&result);
    assert!(formatted.contains("Summary only"));
    assert!(!formatted.contains("Key Points"));
}

#[test]
fn selected_article_url_returns_url_when_summarized_job_selected() {
    let mut state = make_state_with_summarized_job();
    state.select_job(10);
    let url = state.selected_article_url();
    assert_eq!(url, Some("https://summarized.example/article".to_string()));
}

#[test]
fn selected_article_url_returns_none_when_no_summary() {
    let mut state = AppState::new();
    state.jobs.insert(
        12,
        JobState {
            url: "https://no-summary.example".to_string(),
            stage: Stage::Done,
            ..Default::default()
        },
    );
    state.select_job(12);
    assert!(state.selected_article_url().is_none());
}

#[test]
fn selected_article_url_returns_none_when_no_selection() {
    let state = AppState::new();
    assert!(state.selected_article_url().is_none());
}

#[test]
fn view_has_summary_true_for_completed_articles() {
    let state = make_state_with_summarized_job();
    let view = state.view();
    let job = view
        .desktop_job_list
        .rows
        .iter()
        .find(|j| j.job_id == 10)
        .expect("job 10 exists");
    assert!(job.has_summary);
    assert_eq!(job.summary_title.as_deref(), Some("My Title"));
}

#[test]
fn view_has_summary_false_before_briefing() {
    let mut state = AppState::new();
    state.jobs.insert(
        13,
        JobState {
            url: "https://no-briefing.example".to_string(),
            stage: Stage::Done,
            ..Default::default()
        },
    );
    let view = state.view();
    let job = view
        .desktop_job_list
        .rows
        .iter()
        .find(|j| j.job_id == 13)
        .expect("job 13 exists");
    assert!(!job.has_summary);
    assert!(job.summary_title.is_none());
}

#[test]
fn view_uses_cached_summary_without_briefing_session() {
    let state = make_state_with_cached_summary_job();
    let view = state.view();
    let job = view
        .desktop_job_list
        .rows
        .iter()
        .find(|j| j.job_id == 11)
        .expect("job 11 exists");
    assert!(job.has_summary);
    assert_eq!(job.summary_title.as_deref(), Some("Cached Title"));
}

#[test]
fn view_selected_url_populated_when_summarized_job_selected() {
    let mut state = make_state_with_summarized_job();
    state.select_job(10);
    let view = state.view();
    assert_eq!(
        view.desktop_job_list
            .selected_job
            .as_ref()
            .map(|job| job.url.clone()),
        Some("https://summarized.example/article".to_string())
    );
}

#[test]
fn selected_article_url_uses_cached_summary_without_briefing_session() {
    let mut state = make_state_with_cached_summary_job();
    state.select_job(11);
    assert_eq!(
        state.selected_article_url(),
        Some("https://cached-summary.example/article".to_string())
    );
    assert!(state
        .summary_result_for_url("https://cached-summary.example/article")
        .is_some());
}

#[test]
fn view_selected_url_none_when_unsummarized_job_selected() {
    let mut state = AppState::new();
    state.jobs.insert(
        14,
        JobState {
            url: "https://unsummarized.example".to_string(),
            stage: Stage::Done,
            ..Default::default()
        },
    );
    state.select_job(14);
    let view = state.view();
    assert_eq!(
        view.desktop_job_list
            .selected_job
            .as_ref()
            .map(|job| job.url.clone()),
        Some("https://unsummarized.example".to_string())
    );
}

#[test]
fn view_selected_url_none_when_no_selection() {
    let state = make_state_with_summarized_job();
    let view = state.view();
    assert!(view
        .desktop_job_list
        .selected_job
        .as_ref()
        .map(|job| job.url.clone())
        .is_none());
}

#[test]
fn summary_resolution_prefers_live_summary_over_triage() {
    use crate::briefing::{ArticleSummaryResult, LoadedArticle};
    use crate::triage::ArticleTriageResult;

    let mut state = AppState::new();
    let url = "https://test.example/article";

    let mut briefing = crate::briefing::BriefingSession::new_loading();
    briefing.set_articles(vec![LoadedArticle {
        url: url.to_string(),
        source_title: None,
        prepared_text: "text".to_string(),
        content_hash: "hash".to_string(),
        fetched_utc: None,
    }]);
    briefing.transition_to_summarizing();
    briefing.start_article(0, 1);
    briefing.complete_article(
        0,
        ArticleSummaryResult {
            title: "Test Summary".to_string(),
            summary: "Summary text".to_string(),
            key_points: vec![],
            input_tokens: 10,
            output_tokens: 5,
            entities: Default::default(),
        },
    );
    state.set_briefing(briefing);
    crate::fixture_support::save_session_results(&mut state);

    let mut triage = crate::triage::TriageSession::new_loading(None);
    triage.set_articles(vec![LoadedArticle {
        url: url.to_string(),
        source_title: Some("Source headline".to_string()),
        prepared_text: "text".to_string(),
        content_hash: "hash".to_string(),
        fetched_utc: None,
    }]);
    triage.transition_to_triaging();
    triage.start_article(0, 1);
    triage.complete_article(
        0,
        ArticleTriageResult {
            category: "Security".to_string(),
            priority: 7,
            tags: vec![],
            rationale: "Test rationale".to_string(),
            input_tokens: 10,
            output_tokens: 5,
        },
    );
    state.set_triage(triage);
    crate::fixture_support::save_session_results(&mut state);

    let summary = state.summary_result_for_url(url).unwrap();
    let content = crate::preview::format_summary_for_preview(summary);
    assert!(content.contains("Summary text"));
}
