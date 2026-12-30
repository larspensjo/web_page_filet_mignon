//! Keys, search limits, refusals and paid answers when a Brave source is polled.

use super::super::test_support::{default_settings, synthetic_key};
use super::*;
use wiremock::matchers::{header, method};
use wiremock::{Mock, MockServer, ResponseTemplate};

fn brave_test_id() -> harvester_engine::SourceId {
    harvester_engine::SourceId::new("brave-test").unwrap()
}

fn poll_brave(
    search_log: &mut BraveSearchLog,
    force_search: bool,
    api_key: Option<&crate::credentials::ApiKey>,
    url: &str,
) -> Msg {
    poll_brave_recorded(search_log, force_search, api_key, url, None)
}

fn poll_brave_recorded(
    search_log: &mut BraveSearchLog,
    force_search: bool,
    api_key: Option<&crate::credentials::ApiKey>,
    url: &str,
    source_log: Option<&PollLog>,
) -> Msg {
    let (tx, rx) = mpsc::channel();
    let cfg = harvester_engine::BraveNewsSourceConfig {
        query: "test".to_string(),
        api_key_env: Default::default(),
        count: None,
        freshness: None,
    };
    let temp = tempfile::TempDir::new().unwrap();
    let mut seen_set = harvester_engine::BraveSeenSet::new();
    let mut context = BravePollContext {
        api_key,
        brave_seen_set: &mut seen_set,
        brave_seen_set_path: &temp.path().join(".brave_seen_set.ron"),
        brave_metadata_path: &temp.path().join(".brave_metadata.ron"),
        search_log,
        search_log_path: &temp.path().join(".brave_search_log.ron"),
        force_search,
        msg_tx: &tx,
        source_log,
    };
    handle_brave_source_poll_with_url(
        url,
        &brave_test_id(),
        &cfg,
        None,
        &default_settings(),
        &mut context,
    );
    rx.try_recv().unwrap()
}

#[tokio::test]
async fn a_paid_search_with_an_unreadable_answer_is_recorded_as_accepted() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(200).set_body_string("not json"))
        .mount(&server)
        .await;
    let uri = server.uri();
    let line: serde_json::Value = tokio::task::spawn_blocking(move || {
        let dir = tempfile::TempDir::new().unwrap();
        let paths = crate::RuntimePaths::with_defaults(dir.path().to_path_buf());
        let log = crate::SourceLog::start(&paths, crate::RunKind::Plain, None);
        let message = poll_brave_recorded(
            &mut BraveSearchLog::new(),
            false,
            Some(&synthetic_key("key")),
            &uri,
            Some(&PollLog::new(log.clone())),
        );
        assert!(matches!(message, Msg::SourcePollFailed { .. }));
        log.flush().unwrap();
        let file = std::fs::read_dir(dir.path())
            .unwrap()
            .next()
            .unwrap()
            .unwrap();
        serde_json::from_str(&std::fs::read_to_string(file.path()).unwrap()).unwrap()
    })
    .await
    .unwrap();
    assert_eq!(line["request"], "accepted");
    assert_eq!(line["answer"], "unreadable");
}

fn poll_without_key(search_log: &mut BraveSearchLog, force_search: bool) -> Msg {
    poll_brave(search_log, force_search, None, "http://127.0.0.1:1")
}

#[tokio::test]
async fn poll_sends_the_supplied_brave_key_in_the_request() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(header("X-Subscription-Token", "synthetic-brave-poll-key"))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(br#"{"results":[]}"#))
        .expect(1)
        .mount(&server)
        .await;
    let url = server.uri();
    let message = tokio::task::spawn_blocking(move || {
        let key = synthetic_key("synthetic-brave-poll-key");
        poll_brave(&mut BraveSearchLog::new(), false, Some(&key), &url)
    })
    .await
    .unwrap();
    assert!(matches!(message, Msg::SourcePollCompleted { .. }));
}

#[tokio::test]
async fn brave_poll_failure_and_log_use_a_short_scrubbed_single_line() {
    const KEY: &str = "synthetic-brave-echo-sentinel";
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(header("X-Subscription-Token", KEY))
        .respond_with(
            ResponseTemplate::new(401)
                .set_body_string(format!("invalid\r\n\ttoken {KEY}\n{}", "é".repeat(220))),
        )
        .expect(1)
        .mount(&server)
        .await;
    let url = server.uri();
    let (message, logs) = tokio::task::spawn_blocking(move || {
        let key = synthetic_key(KEY);
        crate::test_logs::capture(|| {
            poll_brave(&mut BraveSearchLog::new(), false, Some(&key), &url)
        })
    })
    .await
    .unwrap();
    let Msg::SourcePollFailed { source_id, error } = message else {
        panic!("expected SourcePollFailed");
    };
    assert_eq!(source_id, brave_test_id());
    let start = "invalid token <redacted> ";
    let expected = format!("{start}{}", "é".repeat(200 - start.len()));
    assert_eq!(
        error,
        format!("Brave API HTTP 401 Unauthorized (check the Brave API key): {expected}")
    );
    assert!(!error.contains(KEY));
    assert!(logs
        .iter()
        .any(|line| line.ends_with(&format!("fetch failed for brave-test: {error}"))));
    assert!(logs.iter().all(|line| !line.contains(KEY)));
}

#[test]
fn handle_brave_poll_fails_with_missing_stored_key() {
    let mut search_log = BraveSearchLog::new();
    match poll_without_key(&mut search_log, false) {
        harvester_core::Msg::SourcePollFailed { source_id, error } => {
            assert_eq!(source_id, brave_test_id());
            assert_eq!(
                error,
                "Brave Search key not found in Credential Manager (Harvester/BraveSearch)"
            );
        }
        other => panic!("expected SourcePollFailed, got {other:?}"),
    }
    assert_eq!(
        search_log,
        BraveSearchLog::new(),
        "a failed search must not delay the next attempt"
    );
}

#[test]
fn handle_brave_poll_skips_source_searched_recently_even_without_key() {
    let mut search_log = BraveSearchLog::new();
    let searched = chrono::Utc::now() - chrono::Duration::hours(3);
    search_log.record_success(&brave_test_id(), searched);

    match poll_without_key(&mut search_log, false) {
        harvester_core::Msg::SourcePollSkipped {
            source_id,
            kind,
            reason,
        } => {
            assert_eq!(source_id, brave_test_id());
            assert_eq!(kind, SourceKind::Brave);
            assert!(reason.starts_with("searched 3 hours ago"), "{reason}");
        }
        other => panic!("expected SourcePollSkipped, got {other:?}"),
    }
}

#[test]
fn handle_brave_poll_searches_again_after_the_interval() {
    let mut search_log = BraveSearchLog::new();
    let searched = chrono::Utc::now()
        - chrono::Duration::hours(harvester_engine::BRAVE_MIN_SEARCH_INTERVAL_HOURS + 1);
    search_log.record_success(&brave_test_id(), searched);

    let msg = poll_brave(
        &mut search_log,
        false,
        Some(&synthetic_key("key")),
        "invalid URL",
    );
    assert!(
        matches!(&msg, Msg::SourcePollFailed { error, .. } if error.contains("relative URL")),
        "expected a search attempt, got {msg:?}"
    );
}

#[test]
fn forced_brave_poll_ignores_a_recent_search() {
    let mut search_log = BraveSearchLog::new();
    search_log.record_success(&brave_test_id(), chrono::Utc::now());

    let msg = poll_brave(
        &mut search_log,
        true,
        Some(&synthetic_key("key")),
        "invalid URL",
    );
    assert!(
        matches!(&msg, Msg::SourcePollFailed { error, .. } if error.contains("relative URL")),
        "expected a search attempt, got {msg:?}"
    );
}

#[test]
fn the_monthly_ceiling_skips_even_a_forced_search() {
    let mut search_log = BraveSearchLog::new();
    for _ in 0..harvester_engine::BRAVE_MONTHLY_LIMIT {
        search_log.record_success(&brave_test_id(), chrono::Utc::now());
    }

    let msg = poll_brave(
        &mut search_log,
        true,
        Some(&synthetic_key("key")),
        "invalid URL",
    );
    assert!(
        matches!(&msg, Msg::SourcePollSkipped { reason, .. } if reason.contains("1000 searches this month")),
        "expected a skipped source, got {msg:?}"
    );
}

#[tokio::test]
async fn a_paid_search_with_an_unreadable_answer_counts_towards_the_month() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(200).set_body_string("not json"))
        .mount(&server)
        .await;
    let uri = server.uri();
    tokio::task::spawn_blocking(move || {
        let mut search_log = BraveSearchLog::new();
        for _ in 1..harvester_engine::BRAVE_MONTHLY_LIMIT {
            search_log.record_success(&brave_test_id(), chrono::Utc::now());
        }
        let key = synthetic_key("key");
        let paid = poll_brave(&mut search_log, true, Some(&key), &uri);
        assert!(matches!(paid, Msg::SourcePollFailed { .. }), "{paid:?}");
        let next = poll_brave(&mut search_log, true, Some(&key), &uri);
        assert!(matches!(next, Msg::SourcePollSkipped { .. }), "{next:?}");
    })
    .await
    .unwrap();
}
