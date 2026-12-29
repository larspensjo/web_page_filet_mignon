//! Which jobs belong to each time scope, and the counts beside the list.

use super::*;

#[test]
fn desktop_list_scopes_to_since_checkpoint_by_default() {
    let mut state = AppState::new();
    state.briefing_since_utc = Some(utc("2026-05-01T00:00:00Z"));
    insert_done_job(&mut state, 1, "https://example.com/new");
    insert_done_job(&mut state, 2, "https://example.com/old");
    set_fetched_utc(
        &mut state,
        &[
            (1, Some(utc("2026-05-02T00:00:00Z"))),
            (2, Some(utc("2026-04-30T00:00:00Z"))),
        ],
    );

    let view = state.view();

    assert_eq!(view.desktop_job_list.mode, JobListMode::SinceCheckpoint);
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
fn desktop_list_last_24_hours_includes_window_boundary_and_future_jobs() {
    let now = utc("2026-05-02T12:00:00Z");
    let mut state = AppState::new();
    for (job_id, url) in [
        (1, "https://example.com/boundary"),
        (2, "https://example.com/outside"),
        (3, "https://example.com/exactly-now"),
        (4, "https://example.com/future"),
    ] {
        insert_done_job(&mut state, job_id, url);
    }
    set_fetched_utc(
        &mut state,
        &[
            (1, Some(now - chrono::Duration::hours(24))),
            (
                2,
                Some(now - chrono::Duration::hours(24) - chrono::Duration::seconds(1)),
            ),
            (3, Some(now)),
            (4, Some(now + chrono::Duration::hours(1))),
        ],
    );
    state.job_list_mode = JobListMode::Last24Hours;
    state = update(state, Msg::tick_at(now)).0;

    assert_eq!(
        state
            .view()
            .desktop_job_list
            .rows
            .iter()
            .map(|row| row.job_id)
            .collect::<Vec<_>>(),
        vec![1, 3, 4]
    );
}

#[test]
fn desktop_list_last_24_hours_ignores_checkpoint() {
    let now = utc("2026-05-02T12:00:00Z");
    let mut state = AppState::new();
    insert_done_job(
        &mut state,
        1,
        "https://example.com/recent-before-checkpoint",
    );
    insert_done_job(&mut state, 2, "https://example.com/old-after-checkpoint");
    set_fetched_utc(
        &mut state,
        &[
            (1, Some(now - chrono::Duration::hours(2))),
            (2, Some(now - chrono::Duration::hours(25))),
        ],
    );
    state.briefing_since_utc = Some(now - chrono::Duration::hours(1));

    let since_view = state.view();
    assert_eq!(
        since_view
            .desktop_job_list
            .rows
            .iter()
            .map(|row| row.job_id)
            .collect::<Vec<_>>(),
        Vec::<JobId>::new()
    );

    state.job_list_mode = JobListMode::Last24Hours;
    state = update(state, Msg::tick_at(now)).0;
    assert_eq!(
        state
            .view()
            .desktop_job_list
            .rows
            .iter()
            .map(|row| row.job_id)
            .collect::<Vec<_>>(),
        vec![1]
    );

    let mut old_state = AppState::new();
    insert_done_job(
        &mut old_state,
        1,
        "https://example.com/old-after-checkpoint",
    );
    set_fetched_utc(
        &mut old_state,
        &[(1, Some(now - chrono::Duration::hours(25)))],
    );
    old_state.briefing_since_utc = Some(now - chrono::Duration::hours(26));
    old_state.job_list_mode = JobListMode::SinceCheckpoint;
    assert_eq!(old_state.view().desktop_job_list.rows.len(), 1);
    old_state.job_list_mode = JobListMode::Last24Hours;
    old_state = update(old_state, Msg::tick_at(now)).0;
    assert!(old_state.view().desktop_job_list.rows.is_empty());
}

#[test]
fn desktop_list_last_24_hours_excludes_and_counts_jobs_without_fetch_time() {
    let now = utc("2026-05-02T12:00:00Z");
    let mut state = AppState::new();
    insert_done_job(&mut state, 1, "https://example.com/fetched");
    insert_done_job(&mut state, 2, "https://example.com/missing");
    set_fetched_utc(&mut state, &[(1, Some(now)), (2, None)]);
    state.job_list_mode = JobListMode::Last24Hours;
    state = update(state, Msg::tick_at(now)).0;

    let view = state.view();
    assert_eq!(view.desktop_job_list.rows.len(), 1);
    assert_eq!(
        view.desktop_job_list
            .rows
            .iter()
            .map(|row| row.job_id)
            .collect::<Vec<_>>(),
        vec![1]
    );
    assert_eq!(view.desktop_job_list.hidden_without_fetch_time, 1);
}

fn recorded_downloads_and_unfinished_jobs() -> AppState {
    let mut state = AppState::new();
    state.restore_completed_jobs(
        [
            ("missing-file", None),
            ("dated", Some("2026-05-02T10:00:00Z")),
        ]
        .map(|(slug, fetched)| crate::CompletedJobSnapshot {
            url: format!("https://example.com/{slug}"),
            final_url: None,
            fetched_utc: fetched.map(str::to_owned),
            tokens: None,
            bytes: None,
            links: vec![],
        })
        .into(),
    );
    for (id, stage, outcome) in [
        (20, Stage::Queued, None),
        (21, Stage::Done, Some(JobResultKind::Cancelled)),
        (
            22,
            Stage::Done,
            Some(JobResultKind::Failed {
                reason: "failed".into(),
            }),
        ),
    ] {
        state.jobs.insert(
            id,
            JobState {
                url: format!("https://example.com/{id}"),
                stage,
                outcome,
                ..Default::default()
            },
        );
    }
    state
}

#[test]
fn downloaded_article_count_counts_recorded_successful_downloads() {
    let view = recorded_downloads_and_unfinished_jobs().view();
    assert_eq!(view.job_count, 5);
    assert_eq!(view.downloaded_article_count, 2);
}

#[test]
fn undated_note_counts_recorded_downloads_only() {
    let mut state = recorded_downloads_and_unfinished_jobs();
    assert_eq!(state.view().desktop_job_list.hidden_without_fetch_time, 0);
    state.briefing_since_utc = Some(utc("2026-05-01T00:00:00Z"));
    state = update(state, Msg::tick_at(utc("2026-05-02T12:00:00Z"))).0;
    state = update(state, Msg::JobsSearchQueryChanged("no matches".into())).0;
    for (mode, expected) in [
        (JobListMode::SinceCheckpoint, 1),
        (JobListMode::Last24Hours, 1),
        (JobListMode::Results, 0),
    ] {
        state.job_list_mode = mode;
        assert_eq!(
            state.view().desktop_job_list.hidden_without_fetch_time,
            expected,
            "{mode:?}"
        );
    }
}

#[test]
fn desktop_list_last_24_hours_is_empty_before_first_tick() {
    let mut state = AppState::new();
    insert_done_job(&mut state, 1, "https://example.com/fetched");
    insert_done_job(&mut state, 2, "https://example.com/missing");
    set_fetched_utc(
        &mut state,
        &[(1, Some(utc("2026-05-02T12:00:00Z"))), (2, None)],
    );
    state.job_list_mode = JobListMode::Last24Hours;

    let view = state.view();
    assert!(view.desktop_job_list.rows.is_empty());
    assert_eq!(view.desktop_job_list.scoped_count, 0);
    assert_eq!(view.desktop_job_list.hidden_without_fetch_time, 0);
}

#[test]
fn desktop_list_last_24_hours_slides_on_tick() {
    let first_now = utc("2026-05-02T12:00:00Z");
    let mut state = AppState::new();
    insert_done_job(&mut state, 1, "https://example.com/aging");
    set_fetched_utc(
        &mut state,
        &[(1, Some(first_now - chrono::Duration::hours(23)))],
    );
    state.job_list_mode = JobListMode::Last24Hours;
    state = update(state, Msg::tick_at(first_now)).0;
    assert_eq!(state.view().desktop_job_list.rows.len(), 1);

    state = update(state, Msg::tick_at(first_now + chrono::Duration::hours(2))).0;
    assert!(state.view().desktop_job_list.rows.is_empty());
}

#[test]
fn desktop_list_counts_jobs_hidden_for_missing_fetch_time() {
    let mut state = AppState::new();
    state.briefing_since_utc = Some(utc("2026-05-01T00:00:00Z"));
    insert_done_job(&mut state, 1, "https://example.com/new");
    insert_done_job(&mut state, 2, "https://example.com/missing");
    set_fetched_utc(
        &mut state,
        &[(1, Some(utc("2026-05-02T00:00:00Z"))), (2, None)],
    );

    let checkpoint_view = state.view();
    assert_eq!(
        checkpoint_view.desktop_job_list.hidden_without_fetch_time,
        1
    );
    assert_eq!(checkpoint_view.desktop_job_list.rows.len(), 1);

    state.briefing_since_utc = None;
    let no_checkpoint_view = state.view();
    assert_eq!(
        no_checkpoint_view
            .desktop_job_list
            .hidden_without_fetch_time,
        0
    );
    assert_eq!(no_checkpoint_view.desktop_job_list.rows.len(), 2);
}

#[test]
fn desktop_rows_match_scope_when_query_empty() {
    let mut state = AppState::new();
    state.job_list_mode = JobListMode::SinceCheckpoint;
    state.briefing_since_utc = Some(utc("2026-05-01T00:00:00Z"));
    insert_done_job(&mut state, 1, "https://example.com/new");
    insert_done_job(&mut state, 2, "https://example.com/old");
    insert_done_job(&mut state, 3, "https://example.com/undated");
    state.jobs.get_mut(&1).unwrap().fetched_utc = Some(utc("2026-05-02T00:00:00Z"));
    state.jobs.get_mut(&2).unwrap().fetched_utc = Some(utc("2026-04-30T00:00:00Z"));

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
fn restored_jobs_after_checkpoint_remain_visible_in_desktop_list() {
    let (mut state, _) = update(
        AppState::new(),
        Msg::RestoreCompletedJobs(vec![
            CompletedJobSnapshot {
                url: "https://example.com/new".to_string(),
                tokens: Some(10),
                bytes: Some(100),
                links: Vec::new(),
                final_url: None,
                fetched_utc: Some("2026-05-25T03:54:45.911305400+00:00".to_string()),
            },
            CompletedJobSnapshot {
                url: "https://example.com/old".to_string(),
                tokens: Some(20),
                bytes: Some(200),
                links: Vec::new(),
                final_url: None,
                fetched_utc: Some("2026-05-23T03:54:45.911305400+00:00".to_string()),
            },
        ]),
    );
    state.job_list_mode = JobListMode::SinceCheckpoint;
    state.briefing_since_utc = Some(utc("2026-05-24T13:07:21.788858700+00:00"));

    let view = state.view();

    assert_eq!(view.job_count, 2);
    assert_eq!(
        view.desktop_job_list
            .rows
            .iter()
            .map(|row| row.job_id)
            .collect::<Vec<_>>(),
        vec![1]
    );
    assert_eq!(view.desktop_job_list.scoped_count, 1);
}
