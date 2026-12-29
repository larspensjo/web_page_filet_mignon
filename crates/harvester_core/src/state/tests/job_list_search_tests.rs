//! Searching the desktop job list.

use super::*;

#[test]
fn desktop_list_last_24_hours_searches_within_mode() {
    let now = utc("2026-05-02T12:00:00Z");
    let mut state = AppState::new();
    insert_done_job(&mut state, 1, "https://example.com/selected");
    insert_done_job(&mut state, 2, "https://example.com/match");
    set_fetched_utc(&mut state, &[(1, Some(now)), (2, Some(now))]);
    set_summary_titles(
        &mut state,
        &[
            ("https://example.com/selected", "Other article"),
            ("https://example.com/match", "Needle article"),
        ],
    );
    state.select_job(1);
    state.set_jobs_search_query("needle".to_string());
    state.job_list_mode = JobListMode::Last24Hours;
    state = update(state, Msg::tick_at(now)).0;

    let view = state.view();
    assert_eq!(view.desktop_job_list.scoped_count, 1);
    assert_eq!(view.desktop_job_list.rows[0].job_id, 2);
    assert_eq!(
        view.desktop_job_list
            .selected_job
            .as_ref()
            .expect("selected job")
            .list_visibility,
        SelectedJobVisibility::QueryMismatch
    );
}

#[test]
fn desktop_list_last_24_hours_searches_before_cap() {
    let now = utc("2026-05-02T12:00:00Z");
    let mut state = AppState::new();
    for job_id in 1..=DESKTOP_JOB_LIST_MAX_ROWS + 1 {
        let url = if job_id == 1 {
            "https://example.com/needle".to_string()
        } else {
            format!("https://example.com/{job_id}")
        };
        insert_done_job(&mut state, job_id as JobId, &url);
        set_fetched_utc(
            &mut state,
            &[(
                job_id as JobId,
                Some(
                    now - chrono::Duration::seconds(
                        (DESKTOP_JOB_LIST_MAX_ROWS + 1 - job_id) as i64,
                    ),
                ),
            )],
        );
    }
    state.job_list_mode = JobListMode::Last24Hours;
    state = update(state, Msg::tick_at(now)).0;
    assert!(!state
        .view()
        .desktop_job_list
        .rows
        .iter()
        .any(|row| row.job_id == 1));

    state.set_jobs_search_query("needle".to_string());
    let view = state.view();
    assert_eq!(view.desktop_job_list.scoped_count, 1);
    assert!(!view.desktop_job_list.truncated);
    assert_eq!(
        view.desktop_job_list
            .rows
            .iter()
            .map(|row| row.job_id)
            .collect::<Vec<_>>(),
        vec![1]
    );
}

#[test]
fn desktop_list_search_survives_last_24_hours_mode_switch() {
    let now = utc("2026-05-02T12:00:00Z");
    let mut state = AppState::new();
    insert_done_job(&mut state, 1, "https://example.com/needle");
    insert_done_job(&mut state, 2, "https://example.com/other");
    set_fetched_utc(
        &mut state,
        &[(1, Some(now - chrono::Duration::hours(2))), (2, Some(now))],
    );
    state.briefing_since_utc = Some(now - chrono::Duration::hours(1));
    state.set_jobs_search_query("needle".to_string());
    state = update(state, Msg::tick_at(now)).0;

    let since_view = state.view();
    assert!(since_view.desktop_job_list.rows.is_empty());
    state = update(
        state,
        Msg::JobListModeSet {
            mode: JobListMode::Last24Hours,
        },
    )
    .0;
    let recent_view = state.view();
    assert_eq!(recent_view.desktop_job_list.query, "needle");
    assert_eq!(recent_view.desktop_job_list.rows[0].job_id, 1);

    state = update(
        state,
        Msg::JobListModeSet {
            mode: JobListMode::SinceCheckpoint,
        },
    )
    .0;
    let restored_view = state.view();
    assert_eq!(restored_view.desktop_job_list.query, "needle");
    assert!(restored_view.desktop_job_list.rows.is_empty());
}

#[test]
fn desktop_list_search_narrows_the_scope_case_insensitively() {
    let mut state = AppState::new();
    insert_done_job(&mut state, 1, "https://example.com/plain");
    insert_done_job(&mut state, 2, "https://github.com/example/project");
    insert_done_job(&mut state, 3, "https://example.com/other");
    set_summary_titles(
        &mut state,
        &[
            ("https://example.com/plain", "A quiet article"),
            ("https://github.com/example/project", "Release notes"),
            ("https://example.com/other", "Another article"),
        ],
    );

    state.set_jobs_search_query("RELEASE".to_string());
    let title_view = state.view();
    assert_eq!(
        title_view
            .desktop_job_list
            .rows
            .iter()
            .map(|row| row.job_id)
            .collect::<Vec<_>>(),
        vec![2]
    );

    state.set_jobs_search_query("GITHUB".to_string());
    let url_view = state.view();
    assert_eq!(
        url_view
            .desktop_job_list
            .rows
            .iter()
            .map(|row| row.job_id)
            .collect::<Vec<_>>(),
        vec![2]
    );
}

#[test]
fn desktop_list_cap_applies_after_search() {
    let mut state = AppState::new();
    for job_id in 1..=DESKTOP_JOB_LIST_MAX_ROWS + 1 {
        let url = format!("https://example.com/{job_id}");
        insert_done_job(&mut state, job_id as JobId, &url);
        set_fetched_utc(
            &mut state,
            &[(
                job_id as JobId,
                Some(utc("2025-01-01T00:00:00Z") + chrono::Duration::days(job_id as i64)),
            )],
        );
    }
    set_summary_titles(&mut state, &[("https://example.com/1", "Reachable Needle")]);

    let capped_view = state.view();
    assert_eq!(
        capped_view.desktop_job_list.scoped_count,
        DESKTOP_JOB_LIST_MAX_ROWS + 1
    );
    assert!(!capped_view
        .desktop_job_list
        .rows
        .iter()
        .any(|row| row.job_id == 1));

    state.set_jobs_search_query("reachable needle".to_string());
    let searched_view = state.view();
    assert_eq!(
        searched_view
            .desktop_job_list
            .rows
            .iter()
            .map(|row| row.job_id)
            .collect::<Vec<_>>(),
        vec![1]
    );
}

#[test]
fn desktop_rows_substring_case_insensitive() {
    let mut state = AppState::new();
    insert_done_job(&mut state, 1, "https://example.com/a");
    insert_done_job(&mut state, 2, "https://example.com/b");
    insert_done_job(&mut state, 3, "https://example.com/c");
    set_summary_titles(
        &mut state,
        &[
            ("https://example.com/a", "Kubernetes Pods"),
            ("https://example.com/b", "Rust Async"),
            ("https://example.com/c", "K-quotes"),
        ],
    );
    state.set_jobs_search_query("KUBE".to_string());

    let view = state.view();

    assert_eq!(
        view.desktop_job_list
            .rows
            .iter()
            .map(|row| row.job_id)
            .collect::<Vec<_>>(),
        vec![1]
    );
}

#[test]
fn desktop_rows_match_url_when_title_lacks_term() {
    let mut state = AppState::new();
    insert_done_job(&mut state, 1, "https://github.com/example/project");
    insert_done_job(&mut state, 2, "https://example.com/plain");
    set_summary_titles(
        &mut state,
        &[
            ("https://github.com/example/project", "Release notes"),
            ("https://example.com/plain", "Git workflow"),
        ],
    );
    state.set_jobs_search_query("github".to_string());

    let view = state.view();

    assert_eq!(
        view.desktop_job_list
            .rows
            .iter()
            .map(|row| row.job_id)
            .collect::<Vec<_>>(),
        vec![1]
    );
}

#[test]
fn desktop_job_list_changes_with_search_query() {
    let mut state = AppState::new();
    insert_done_job(&mut state, 1, "https://example.com/kube");
    insert_done_job(&mut state, 2, "https://example.com/rust");

    let unfiltered_job_count = state.view().desktop_job_list.rows.len();
    state.set_jobs_search_query("kube".to_string());
    let filtered_view = state.view();

    assert_eq!(unfiltered_job_count, 2);
    assert_eq!(
        filtered_view
            .desktop_job_list
            .rows
            .iter()
            .map(|row| row.job_id)
            .collect::<Vec<_>>(),
        vec![1]
    );
}

#[test]
fn desktop_scope_count_reflects_search_query() {
    let mut state = AppState::new();
    insert_done_job(&mut state, 1, "https://example.com/kube");
    insert_done_job(&mut state, 2, "https://example.com/rust");

    let view = state.view();
    assert_eq!(view.desktop_job_list.scoped_count, 2);

    state.set_jobs_search_query("kube".to_string());
    let view = state.view();
    assert_eq!(view.desktop_job_list.scoped_count, 1);
    assert_eq!(view.desktop_job_list.rows.len(), 1);
}
