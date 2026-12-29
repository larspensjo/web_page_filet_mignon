//! Tests for the central state, by topic; this file holds the fixtures several topics share.

use super::*;
use crate::fixture_support::ManualPreTriageDecisions;
use crate::{
    update, JobListMode, ManualDecision, Msg, PreTriagePolicy, PreTriageSession,
    SelectedJobVisibility, DESKTOP_JOB_LIST_MAX_ROWS,
};

mod article_selection_tests;
mod article_summary_tests;
mod batch_status_tests;
mod control_availability_tests;
mod intake_tests;
mod job_list_order_tests;
mod job_list_row_tests;
mod job_list_scope_tests;
mod job_list_search_tests;
mod signal_candidate_tests;

fn insert_done_job(state: &mut AppState, job_id: JobId, url: &str) {
    state.jobs.insert(
        job_id,
        JobState {
            url: url.to_string(),
            stage: Stage::Done,
            outcome: Some(JobResultKind::Success),
            ..Default::default()
        },
    );
}

fn utc(ts: &str) -> chrono::DateTime<chrono::Utc> {
    chrono::DateTime::parse_from_rfc3339(ts)
        .expect("valid rfc3339 test timestamp")
        .with_timezone(&chrono::Utc)
}

fn set_summary_titles(state: &mut AppState, titles: &[(&str, &str)]) {
    use crate::briefing::{ArticleSummaryResult, LoadedArticle};

    let mut briefing = crate::briefing::BriefingSession::new_loading();
    briefing.set_articles(
        titles
            .iter()
            .map(|(url, _)| LoadedArticle {
                url: (*url).to_string(),
                source_title: None,
                prepared_text: "text".to_string(),
                content_hash: format!("hash-{url}"),
                fetched_utc: None,
            })
            .collect(),
    );
    briefing.transition_to_summarizing();
    for (idx, (_, title)) in titles.iter().enumerate() {
        briefing.start_article(idx, (idx + 1) as u64);
        briefing.complete_article(
            idx,
            ArticleSummaryResult {
                title: (*title).to_string(),
                summary: "summary".to_string(),
                key_points: vec![],
                input_tokens: 1,
                output_tokens: 1,
                entities: Default::default(),
            },
        );
    }
    state.set_briefing(briefing);
    crate::fixture_support::save_session_results(state);
}

fn set_fetched_utc(
    state: &mut AppState,
    fetched: &[(JobId, Option<chrono::DateTime<chrono::Utc>>)],
) {
    for (job_id, timestamp) in fetched {
        state.jobs.get_mut(job_id).expect("job exists").fetched_utc = *timestamp;
    }
    state.rebuild_saved_results();
}
