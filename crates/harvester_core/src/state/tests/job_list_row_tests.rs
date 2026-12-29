//! What the rows of the desktop job list carry.

use super::*;

#[test]
fn job_filter_status_reads_pre_triage_state_without_building_view() {
    use crate::briefing::LoadedArticle;
    use crate::pre_triage_filter::PreTriagePolicy;

    let prepared_text = std::iter::repeat_n("useful reporting text", 70)
        .collect::<Vec<_>>()
        .join(" ");

    let mut state = AppState::new();
    state.jobs.insert(
        12,
        JobState {
            url: "https://job.example".to_string(),
            stage: Stage::Done,
            ..Default::default()
        },
    );

    let pre_triage = PreTriageSession::load_articles(
        vec![
            LoadedArticle {
                url: "https://job.example".to_string(),
                source_title: None,
                prepared_text: prepared_text.clone(),
                content_hash: "hash".to_string(),
                fetched_utc: None,
            },
            LoadedArticle {
                url: "https://job-2.example".to_string(),
                source_title: None,
                prepared_text,
                content_hash: "hash-2".to_string(),
                fetched_utc: None,
            },
        ],
        &PreTriagePolicy::default(),
    );
    state.set_pre_triage(pre_triage);

    assert_eq!(
        state.job_filter_status(12),
        Some(JobFilterStatus::AutoIncluded)
    );
}

#[test]
fn desktop_list_rows_carry_no_links_and_the_selected_job_does() {
    let (mut state, _) = update(
        AppState::new(),
        Msg::RestoreCompletedJobs(vec![CompletedJobSnapshot {
            url: "https://example.com/selected".to_string(),
            tokens: Some(10),
            bytes: Some(100),
            links: vec![LinkSnapshotRecord {
                url: "https://example.com/link".to_string(),
                downloaded_path: None,
            }],
            final_url: None,
            fetched_utc: Some("2026-05-02T00:00:00Z".to_string()),
        }]),
    );
    state.select_job(1);

    let view = state.view();

    assert_eq!(view.desktop_job_list.rows[0].link_count, 1);
    assert_eq!(
        view.desktop_job_list
            .selected_job
            .as_ref()
            .expect("selected job")
            .links
            .len(),
        1
    );
}

#[test]
fn desktop_view_carries_rich_state_for_the_filtered_job_list() {
    use crate::briefing::LoadedArticle;
    use crate::triage::{ArticleTriageResult, TriageSession};

    let urls = [
        "https://example.com/rich-new",
        "https://example.com/rich-second",
        "https://example.com/rich-old",
    ];
    let mut state = AppState::new();
    for (index, url) in urls.iter().enumerate() {
        insert_done_job(&mut state, index as JobId + 1, url);
    }
    set_fetched_utc(
        &mut state,
        &[
            (1, Some(utc("2026-05-02T00:00:00Z"))),
            (2, Some(utc("2026-05-03T00:00:00Z"))),
            (3, Some(utc("2026-04-30T00:00:00Z"))),
        ],
    );
    state.briefing_since_utc = Some(utc("2026-05-01T00:00:00Z"));
    set_summary_titles(
        &mut state,
        &[
            (urls[0], "Needle-rich summary"),
            (urls[1], "Second summary"),
        ],
    );

    let loaded = urls
        .iter()
        .map(|url| LoadedArticle {
            url: (*url).to_string(),
            source_title: Some(format!("Source for {url}")),
            prepared_text: std::iter::repeat_n("substantial", 220)
                .collect::<Vec<_>>()
                .join(" "),
            content_hash: format!("hash-{url}"),
            fetched_utc: None,
        })
        .collect::<Vec<_>>();
    let mut triage = TriageSession::new_loading(None);
    triage.set_articles(loaded.clone());
    triage.transition_to_triaging();
    for index in 0..loaded.len() {
        triage.complete_article(
            index,
            ArticleTriageResult {
                category: format!("Category {index}"),
                priority: index as u8 + 1,
                tags: vec![format!("tag-{index}")],
                rationale: "Rich-state annotation".into(),
                input_tokens: 10,
                output_tokens: 5,
            },
        );
    }
    triage.complete();
    state.set_triage(triage);
    crate::fixture_support::save_session_results(&mut state);

    let mut pre_triage = PreTriageSession::load_articles(loaded, &PreTriagePolicy::default());
    let decision_key = pre_triage
        .entry_for_url(urls[1])
        .expect("pre-triage entry")
        .key
        .clone();
    pre_triage
        .set_manual_decision(&decision_key, ManualDecision::Exclude)
        .expect("manual decision applies");
    state.set_pre_triage(pre_triage);
    state.select_job(1);
    let (state, _) = update(state, Msg::JobsSearchQueryChanged("needle".into()));

    let desktop_view = state.view();
    assert_eq!(desktop_view.desktop_job_list.query, "needle");
    assert_eq!(desktop_view.desktop_job_list.rows.len(), 1);
    assert!(desktop_view.desktop_job_list.rows[0]
        .summary_title
        .is_some());
    assert!(desktop_view.desktop_job_list.rows[0]
        .triage_annotation
        .is_some());
    assert!(desktop_view.desktop_job_list.rows[0]
        .filter_status
        .is_some());
    assert!(desktop_view.desktop_job_list.selected_job.is_some());
    assert_eq!(desktop_view.desktop_job_list.scoped_count, 1);
}
