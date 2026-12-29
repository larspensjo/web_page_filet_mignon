//! What intake accepts, skips and stores.

use super::*;
use harvester_engine::{ExtractedLink, LinkKind};

#[test]
fn job_done_success_stores_normalized_links() {
    let mut state = AppState::new();
    state.jobs.insert(
        9,
        JobState {
            url: "https://link.example".to_string(),
            stage: Stage::Downloading,
            ..Default::default()
        },
    );

    let links = vec![
        ExtractedLink {
            url: "HTTP://EXAMPLE.com".to_string(),
            text: None,
            kind: LinkKind::Hyperlink,
        },
        ExtractedLink {
            url: "http://example.com/".to_string(),
            text: None,
            kind: LinkKind::Hyperlink,
        },
        ExtractedLink {
            url: "https://other.example:443/path".to_string(),
            text: None,
            kind: LinkKind::Hyperlink,
        },
    ];
    let (state, _) = update(
        state,
        Msg::JobDone {
            job_id: 9,
            result: JobResultKind::Success,
            extracted_links: links,
            final_url: None,
            fetched_utc: None,
        },
    );

    let job = state.jobs.get(&9).expect("job exists");
    let stored_links = job.links();
    assert_eq!(stored_links.len(), 2);
    assert_eq!(stored_links[0].url, "http://example.com/".to_string());
    assert_eq!(stored_links[0].index, 0);
    assert_eq!(
        stored_links[1].url,
        "https://other.example/path".to_string()
    );
    assert_eq!(stored_links[1].index, 2);
}

#[test]
fn ingest_urls_reports_enqueued_job_ids() {
    let mut state = AppState::new();

    let ingest = state.ingest_urls(
        vec![
            "https://example.com/one".to_string(),
            "https://example.com/two".to_string(),
        ],
        chrono::Utc::now(),
    );

    assert_eq!(ingest.enqueued, 2);
    assert_eq!(ingest.enqueued_job_ids, vec![1, 2]);
}

#[test]
fn ingest_skips_blacklisted_domain() {
    use harvester_engine::FetchOutcomeClass;
    let mut state = AppState::new();
    let now = chrono::DateTime::from_timestamp(0, 0).unwrap();
    for _ in 0..3 {
        state.blacklist.record_outcome(
            "bloomberg.com",
            FetchOutcomeClass::PermanentBlock,
            Some("http status 403"),
            now,
        );
    }
    let result = state.ingest_urls(
        vec![
            "https://www.bloomberg.com/news/a".to_string(),
            "https://example.com/ok".to_string(),
        ],
        now,
    );
    assert_eq!(result.enqueued, 1);
    assert!(result.skipped >= 1);
}

#[test]
fn ingest_blacklisted_url_not_marked_seen_and_can_be_enqueued_after_cooldown() {
    use harvester_engine::FetchOutcomeClass;
    let mut state = AppState::new();
    let t0 = chrono::DateTime::from_timestamp(0, 0).unwrap();
    let t_after_cooldown = chrono::DateTime::from_timestamp(8 * 86_400, 0).unwrap();
    for _ in 0..3 {
        state.blacklist.record_outcome(
            "bloomberg.com",
            FetchOutcomeClass::PermanentBlock,
            Some("http status 403"),
            t0,
        );
    }

    let blocked = state.ingest_urls(vec!["https://www.bloomberg.com/news/a".to_string()], t0);
    assert_eq!(blocked.enqueued, 0);
    assert_eq!(blocked.skipped, 1);

    let after_cooldown = state.ingest_urls(
        vec!["https://www.bloomberg.com/news/a".to_string()],
        t_after_cooldown,
    );
    assert_eq!(
        after_cooldown.enqueued, 1,
        "URL must be enqueueable after cooldown expires"
    );
    assert_eq!(after_cooldown.skipped, 0);
}
