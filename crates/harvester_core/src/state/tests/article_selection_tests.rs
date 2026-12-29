//! The selected article and how it relates to the visible list.

use super::*;

#[test]
fn selecting_completed_job_updates_selected_record() {
    let mut state = AppState::new();
    state.jobs.insert(
        3,
        JobState {
            url: "https://example.com/path".to_string(),
            stage: Stage::Done,
            ..Default::default()
        },
    );
    let (state, _) = update(state, Msg::JobSelected { job_id: 3 });
    let view = state.view();
    let selected = view.desktop_job_list.selected_job.unwrap();
    assert_eq!(selected.job_id, 3);
    assert_eq!(selected.url, "https://example.com/path");
}

#[test]
fn selecting_in_progress_job_exposes_its_stage() {
    let mut state = AppState::new();
    state.jobs.insert(
        4,
        JobState {
            url: "http://sub.example.net/a".to_string(),
            stage: Stage::Downloading,
            ..Default::default()
        },
    );
    let (state, _) = update(state, Msg::JobSelected { job_id: 4 });
    let view = state.view();
    let selected = view.desktop_job_list.selected_job.unwrap();
    assert_eq!(selected.job_id, 4);
    assert_eq!(selected.url, "http://sub.example.net/a");
    assert_eq!(selected.stage, Stage::Downloading);
}

#[test]
fn selecting_same_job_twice_only_sets_dirty_once() {
    let mut state = AppState::new();
    state.jobs.insert(
        5,
        JobState {
            url: "https://repeat.example".to_string(),
            stage: Stage::Done,
            ..Default::default()
        },
    );
    let (state, _) = update(state, Msg::JobSelected { job_id: 5 });
    let mut state = state;
    assert!(state.consume_dirty());
    let (state, _) = update(state, Msg::JobSelected { job_id: 5 });
    let mut state = state;
    assert!(!state.consume_dirty());
}

#[test]
fn selected_job_outside_last_24_hours_reports_outside_scope() {
    let now = utc("2026-05-02T12:00:00Z");
    let mut state = AppState::new();
    insert_done_job(&mut state, 1, "https://example.com/old");
    set_fetched_utc(&mut state, &[(1, Some(now - chrono::Duration::hours(25)))]);
    state.job_list_mode = JobListMode::Last24Hours;
    state.select_job(1);
    state = update(state, Msg::tick_at(now)).0;

    assert_eq!(
        state
            .view()
            .desktop_job_list
            .selected_job
            .as_ref()
            .expect("selected job")
            .list_visibility,
        SelectedJobVisibility::OutsideScope
    );
}

#[test]
fn desktop_list_is_empty_in_results_mode_but_keeps_the_selected_job() {
    let mut state = AppState::new();
    insert_done_job(&mut state, 1, "https://example.com/selected");
    state.job_list_mode = JobListMode::Results;
    state.select_job(1);

    let view = state.view();

    assert!(view.desktop_job_list.rows.is_empty());
    assert_eq!(view.desktop_job_list.scoped_count, 0);
    assert_eq!(view.desktop_job_list.visible_count, 0);
    assert!(!view.desktop_job_list.truncated);
    assert_eq!(
        view.desktop_job_list
            .selected_job
            .as_ref()
            .map(|job| job.job_id),
        Some(1)
    );
    assert_eq!(
        view.desktop_job_list
            .selected_job
            .as_ref()
            .map(|job| job.list_visibility),
        Some(SelectedJobVisibility::OutsideScope)
    );
}

#[test]
fn selected_job_visibility_reports_exactly_one_reason() {
    let mut outside = AppState::new();
    outside.briefing_since_utc = Some(utc("2026-05-01T00:00:00Z"));
    insert_done_job(&mut outside, 1, "https://example.com/old");
    set_fetched_utc(&mut outside, &[(1, Some(utc("2026-04-30T00:00:00Z")))]);
    outside.select_job(1);
    let outside_view = outside.view();
    assert_eq!(
        outside_view
            .desktop_job_list
            .selected_job
            .as_ref()
            .map(|job| job.job_id),
        Some(1)
    );
    assert_eq!(
        outside_view
            .desktop_job_list
            .selected_job
            .as_ref()
            .expect("selected job remains present")
            .list_visibility,
        SelectedJobVisibility::OutsideScope
    );

    let mut mismatch = AppState::new();
    insert_done_job(&mut mismatch, 1, "https://example.com/selected");
    insert_done_job(&mut mismatch, 2, "https://example.com/other");
    mismatch.select_job(1);
    mismatch.set_jobs_search_query("other".to_string());
    let mismatch_view = mismatch.view();
    assert_eq!(
        mismatch_view
            .desktop_job_list
            .selected_job
            .as_ref()
            .map(|job| job.job_id),
        Some(1)
    );
    assert_eq!(
        mismatch_view
            .desktop_job_list
            .selected_job
            .as_ref()
            .expect("selected job remains present")
            .list_visibility,
        SelectedJobVisibility::QueryMismatch
    );

    let mut capped = AppState::new();
    for job_id in 1..=DESKTOP_JOB_LIST_MAX_ROWS + 1 {
        insert_done_job(
            &mut capped,
            job_id as JobId,
            &format!("https://example.com/{job_id}"),
        );
        set_fetched_utc(
            &mut capped,
            &[(
                job_id as JobId,
                Some(utc("2025-01-01T00:00:00Z") + chrono::Duration::days(job_id as i64)),
            )],
        );
    }
    capped.select_job(1);
    let capped_view = capped.view();
    assert_eq!(
        capped_view
            .desktop_job_list
            .selected_job
            .as_ref()
            .map(|job| job.job_id),
        Some(1)
    );
    assert_eq!(
        capped_view
            .desktop_job_list
            .selected_job
            .as_ref()
            .expect("selected job remains present")
            .list_visibility,
        SelectedJobVisibility::Capped
    );

    let mut visible = AppState::new();
    insert_done_job(&mut visible, 1, "https://example.com/visible");
    visible.select_job(1);
    let visible_view = visible.view();
    assert_eq!(
        visible_view
            .desktop_job_list
            .selected_job
            .as_ref()
            .map(|job| job.job_id),
        Some(1)
    );
    assert_eq!(
        visible_view
            .desktop_job_list
            .selected_job
            .as_ref()
            .expect("selected job remains present")
            .list_visibility,
        SelectedJobVisibility::Visible
    );
}

#[test]
fn selected_job_visible_from_results_candidates() {
    use harvester_engine::llm::dto::{Confidence, SignalCandidateResult, SourceTier};

    let candidate_url = "https://example.com/candidate";
    let mut state = AppState::new();
    insert_done_job(&mut state, 1, candidate_url);
    insert_done_job(&mut state, 2, "https://example.com/not-a-candidate");
    state
        .signal_candidate_mut()
        .enqueue(candidate_url.to_string(), "fixture-input".to_string());
    state.signal_candidate_mut().mark_scoring(candidate_url, 1);
    state.signal_candidate_mut().complete(
        candidate_url,
        SignalCandidateResult {
            signal_score: 90,
            signal_key: "candidate".to_string(),
            themes: vec![],
            draft_gist: "gist".to_string(),
            source_tier: SourceTier::Tier1,
            confidence: Confidence::High,
            reasoning: "reason".to_string(),
            input_tokens: 1,
            output_tokens: 1,
        },
    );
    state.job_list_mode = JobListMode::Results;
    crate::fixture_support::save_session_results(&mut state);
    state.select_job(1);
    assert_eq!(
        state
            .view()
            .desktop_job_list
            .selected_job
            .unwrap()
            .list_visibility,
        SelectedJobVisibility::Visible
    );

    state.select_job(2);
    assert_eq!(
        state
            .view()
            .desktop_job_list
            .selected_job
            .unwrap()
            .list_visibility,
        SelectedJobVisibility::OutsideScope
    );
}

#[test]
fn selection_survives_a_search_query_that_excludes_its_row() {
    let mut state = AppState::new();
    insert_done_job(&mut state, 1, "https://example.com/kube");
    insert_done_job(&mut state, 2, "https://example.com/rust");
    state.select_job(1);
    state.set_jobs_search_query("kube".to_string());

    let view = state.view();
    assert_eq!(
        view.desktop_job_list
            .selected_job
            .as_ref()
            .map(|job| job.job_id),
        Some(1)
    );
    assert!(view.desktop_job_list.selected_job.is_some());

    state.set_jobs_search_query("rust".to_string());
    let view = state.view();
    assert_eq!(
        view.desktop_job_list
            .selected_job
            .as_ref()
            .map(|job| job.job_id),
        Some(1)
    );
    assert_eq!(view.desktop_job_list.rows[0].job_id, 2);
    assert!(matches!(
        view.desktop_job_list.selected_job,
        Some(ref selected)
            if selected.list_visibility == SelectedJobVisibility::QueryMismatch
    ));
}

#[test]
fn selected_done_job_exposes_url_stage_and_outcome() {
    let mut state = AppState::new();
    state.jobs.insert(
        1,
        JobState {
            url: "https://epochai.substack.com/p/what".to_string(),
            stage: Stage::Done,
            outcome: Some(JobResultKind::Success),
            ..Default::default()
        },
    );
    state.select_job(1);

    let view = state.view();

    let selected = view.desktop_job_list.selected_job.unwrap();
    assert_eq!(selected.url, "https://epochai.substack.com/p/what");
    assert_eq!(selected.stage, Stage::Done);
    assert_eq!(selected.outcome, Some(JobResultKind::Success));
}

#[test]
fn changing_list_mode_keeps_selected_article_context() {
    let mut state = AppState::new();
    state.jobs.insert(
        1,
        JobState {
            url: "https://epochai.substack.com/p/what".to_string(),
            stage: Stage::Done,
            outcome: Some(JobResultKind::Success),
            ..Default::default()
        },
    );
    state.select_job(1);
    state.set_job_list_mode(crate::JobListMode::Last24Hours);

    let view = state.view();

    assert_eq!(
        view.desktop_job_list.selected_job.unwrap().url,
        "https://epochai.substack.com/p/what"
    );
}
