//! Downloading a URL: refusals, message order and failure severity.

use super::super::is_actionable_job_failure;
use super::*;
use harvester_engine::{FailureKind, Stage};

#[test]
fn enqueue_url_effect_is_rejected_by_url_policy() {
    let temp = tempdir().expect("tempdir");
    let (runner, rx) = runner_with_receiver(temp.path());
    let job_id = 42;
    runner.enqueue(vec![Effect::EnqueueUrl {
        job_id,
        url: "file:///etc/passwd".to_string(),
    }]);

    let msg = rx
        .recv_timeout(Duration::from_secs(1))
        .expect("expected job done msg");

    match msg {
        Msg::JobDone {
            job_id: received,
            result: JobResultKind::Failed { reason },
            ..
        } => {
            assert_eq!(received, job_id);
            assert!(reason.contains("url policy"));
        }
        other => panic!("unexpected message: {:?}", other),
    }
}

/// Verifies the boundary contract: the effect runner always emits
/// `FetchOutcomeClassified` before `JobDone` for the same `job_id`.
#[tokio::test]
async fn job_completed_emits_fetch_outcome_classified_before_job_done() {
    use std::time::Instant;

    use harvester_engine::{EngineConfig, UrlPolicy};
    use wiremock::matchers::method as http_method;
    use wiremock::{Mock, MockServer, ResponseTemplate};

    let server = MockServer::start().await;
    Mock::given(http_method("GET"))
        .respond_with(ResponseTemplate::new(200).set_body_raw(
            b"<html><body>test</body></html>",
            "text/html; charset=utf-8",
        ))
        .mount(&server)
        .await;
    let url = format!("{}/test", server.uri());

    tokio::task::spawn_blocking(move || {
        let temp = tempdir().expect("tempdir");
        let (tx, rx) = mpsc::channel();
        let paths = make_test_runtime_paths(temp.path());

        let mut config = EngineConfig::default_with_output(temp.path().to_path_buf());
        config.url_policy = UrlPolicy {
            block_private_ips: false,
            ..Default::default()
        };

        let runner = EffectRunner::with_engine_config(
            paths,
            tx,
            config,
            Box::new(NoOpPlatformHandler),
            Box::new(NoOpRuntimePersistenceSink),
        );
        runner.enqueue(vec![Effect::EnqueueUrl { job_id: 1, url }]);

        let mut msgs = Vec::new();
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            match rx.recv_timeout(Duration::from_millis(50)) {
                Ok(msg) => {
                    let done = matches!(msg, Msg::JobDone { .. });
                    msgs.push(msg);
                    if done {
                        break;
                    }
                }
                Err(_) if Instant::now() >= deadline => {
                    panic!("timed out waiting for JobDone");
                }
                Err(_) => {}
            }
        }

        let classified_idx = msgs
            .iter()
            .position(|m| matches!(m, Msg::FetchOutcomeClassified { job_id: 1, .. }));
        let done_idx = msgs
            .iter()
            .position(|m| matches!(m, Msg::JobDone { job_id: 1, .. }));
        assert!(
            classified_idx.is_some(),
            "FetchOutcomeClassified not received"
        );
        assert!(done_idx.is_some(), "JobDone not received");
        assert!(
            classified_idx.unwrap() < done_idx.unwrap(),
            "FetchOutcomeClassified must precede JobDone in the message stream"
        );
    })
    .await
    .expect("spawn_blocking panicked");
}

#[test]
fn job_failure_warning_classification_keeps_expected_fetch_failures_in_info() {
    assert!(!is_actionable_job_failure(&FailureKind::HttpStatus(403)));
    assert!(!is_actionable_job_failure(&FailureKind::Timeout));
    assert!(!is_actionable_job_failure(&FailureKind::BlockedContent {
        description: "consent interstitial".to_string(),
    }));

    assert!(is_actionable_job_failure(&FailureKind::InvalidUrl));
    assert!(is_actionable_job_failure(
        &FailureKind::UrlPolicyViolation {
            description: "blocked host".to_string(),
        }
    ));
    assert!(is_actionable_job_failure(&FailureKind::ProcessingTimeout {
        stage: Stage::Converting,
    }));
}

#[tokio::test]
async fn second_download_at_run_cap_emits_job_deferred_without_a_fetch_signal() {
    use std::time::Instant;

    use wiremock::matchers::path;
    use wiremock::{Mock, MockServer, ResponseTemplate};

    let server = MockServer::start().await;
    Mock::given(path("/first"))
        .respond_with(ResponseTemplate::new(404))
        .expect(1)
        .mount(&server)
        .await;
    let base_url = server.uri();
    tokio::task::spawn_blocking(move || {
        let dir = tempdir().unwrap();
        let (tx, rx) = mpsc::channel();
        let mut config = harvester_engine::EngineConfig::default_with_output(dir.path().to_owned());
        config.run_quotas.max_urls_per_run = Some(1);
        config.url_policy.block_private_ips = false;
        let runner = EffectRunner::with_engine_config(
            make_test_runtime_paths(dir.path()),
            tx,
            config,
            Box::new(NoOpPlatformHandler),
            Box::new(NoOpRuntimePersistenceSink),
        );
        runner.enqueue(vec![
            Effect::EnqueueUrl {
                job_id: 1,
                url: format!("{base_url}/first"),
            },
            Effect::EnqueueUrl {
                job_id: 2,
                url: format!("{base_url}/second"),
            },
        ]);

        let deadline = Instant::now() + Duration::from_secs(5);
        let mut second_fetch_signal = false;
        loop {
            let message = rx
                .recv_timeout(deadline.saturating_duration_since(Instant::now()))
                .expect("engine completion");
            match message {
                Msg::JobDeferred { job_id: 2 } => break,
                Msg::JobDone { job_id: 2, .. } => {
                    panic!("second job sent JobDone instead of JobDeferred")
                }
                Msg::JobProgress { job_id: 2, .. }
                | Msg::FetchOutcomeClassified { job_id: 2, .. } => {
                    second_fetch_signal = true;
                }
                _ => {}
            }
        }
        assert!(!second_fetch_signal, "a refused job has no fetch activity");
    })
    .await
    .unwrap();
    let requests = server.received_requests().await.unwrap();
    assert_eq!(
        requests
            .iter()
            .map(|request| request.url.path())
            .collect::<Vec<_>>(),
        ["/first"]
    );
}
