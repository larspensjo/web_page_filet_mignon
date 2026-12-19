use super::*;
use harvester_core::{AiAvailability, AiUnavailableReason, Effect};
use harvester_engine::{EngineConfig, SourceId, SourceKind};
use harvester_io::{credentials::StoredKeyReads, NoOpPlatformHandler, PersistenceWorker};
use std::cell::OnceCell;
use std::rc::Rc;
use tempfile::tempdir;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

fn run_with_download_cap(output: &Path, cap: usize, discoveries: Vec<String>) -> i32 {
    engine_logging::initialize_for_tests();
    let mut args = Args::parse_from(&["harvester_batch"]);
    args.output_dir = output.to_owned();
    std::fs::write(args.sources_path(), "(sources: [])").unwrap();
    let replies = Rc::new(OnceCell::new());
    let connect = replies.clone();
    let services = HostServices::with_adapters(
        || StoredKeyReads {
            openai: KeyReadOutcome::NotRequested,
            brave: KeyReadOutcome::NotRequested,
        },
        move |paths, _, tx, _, _, writers| {
            connect.set(tx.clone()).unwrap();
            let mut config = EngineConfig::default_with_output(paths.output_dir.clone());
            config.run_quotas.max_urls_per_run = Some(cap);
            config.url_policy.block_private_ips = false;
            config.fetched_utc = Arc::new(|| Utc::now().to_rfc3339());
            let runner = EffectRunner::with_engine_config(
                paths.clone(),
                tx,
                config,
                Box::new(NoOpPlatformHandler),
                Box::new(PersistenceWorker::new(writers, paths.state_path.clone())),
            );
            Ok((
                runner,
                None,
                AiAvailability::Unavailable {
                    reason: AiUnavailableReason::MissingApiKey,
                },
            ))
        },
        |_| {},
    )
    .with_watchdog_timeout(Duration::from_secs(8))
    .with_effect_router(move |runner, effects| {
        let tx = replies.get().unwrap();
        for effect in effects {
            match effect {
                Effect::PollAllSources => {
                    tx.send(Msg::PollStarted { total: 1 }).unwrap();
                    tx.send(Msg::SourcePollCompleted {
                        source_id: SourceId::new("cap-fixture").unwrap(),
                        urls: discoveries.clone(),
                        kind: SourceKind::Rss,
                        parsed: discoveries.len(),
                        dedup_filtered: 0,
                    })
                    .unwrap();
                    tx.send(Msg::AllSourcesPollEnded).unwrap();
                }
                Effect::RequestLlmCompletion { .. } => panic!("unexpected model request"),
                other => runner.enqueue(vec![other]),
            }
        }
    });
    crate::run_main(args, services)
}

fn pending_intake(output: &Path) -> Vec<String> {
    RuntimePaths::with_defaults(output.to_owned())
        .read_runtime()
        .unwrap()
        .snapshot
        .pending_intake
}

#[tokio::test]
async fn two_full_runs_download_distinct_urls_across_restart() {
    let output = tempdir().unwrap();
    let server = MockServer::start().await;
    Mock::given(method("GET")).respond_with(
        ResponseTemplate::new(200).set_body_raw(
            format!("<html><head><title>Fixture article</title></head><body><article><p>{}</p></article></body></html>", "A substantial fixture article about the Harvester pipeline. ".repeat(120)),
            "text/html; charset=utf-8",
        ),
    ).mount(&server).await;
    let [first, held, new] =
        ["/first", "/held", "/new"].map(|suffix| format!("{}{suffix}", server.uri()));
    let output_path = output.path().to_owned();
    let first_discoveries = vec![first, held.clone()];
    let first_exit = tokio::task::spawn_blocking(move || {
        run_with_download_cap(&output_path, 1, first_discoveries)
    })
    .await
    .unwrap();
    let first_requests = server.received_requests().await.unwrap();
    assert_eq!(
        first_requests
            .iter()
            .map(|r| r.url.path())
            .collect::<Vec<_>>(),
        ["/first"]
    );
    assert_eq!(
        pending_intake(output.path()),
        [held],
        "capped URL must survive the first Full run"
    );
    assert_eq!(
        first_exit, 0,
        "a success and a deferral form a successful run"
    );

    let output_path = output.path().to_owned();
    let new_discoveries = vec![new.clone()];
    let second_exit = tokio::task::spawn_blocking(move || {
        run_with_download_cap(&output_path, 1, new_discoveries)
    })
    .await
    .unwrap();
    assert_eq!(second_exit, 0);
    let requests = server.received_requests().await.unwrap();
    assert_eq!(
        requests.iter().map(|r| r.url.path()).collect::<Vec<_>>(),
        ["/first", "/held"]
    );
    assert_eq!(
        pending_intake(output.path()),
        [new],
        "saved intake precedes new discoveries"
    );
}

#[test]
fn all_deferred_run_exits_0() {
    let output = tempdir().unwrap();
    let held = "https://example.com/held";
    assert_eq!(
        run_with_download_cap(output.path(), 0, vec![held.into()]),
        0,
        "an all-deferred batch is successful"
    );
    assert_eq!(pending_intake(output.path()), [held]);
}

#[tokio::test]
async fn real_download_failure_with_deferrals_keeps_exit_1() {
    let output = tempdir().unwrap();
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/failed"))
        .respond_with(ResponseTemplate::new(404))
        .expect(1)
        .mount(&server)
        .await;
    let held = format!("{}/held", server.uri());
    let urls = vec![format!("{}/failed", server.uri()), held.clone()];
    let output_path = output.path().to_owned();
    let exit = tokio::task::spawn_blocking(move || run_with_download_cap(&output_path, 1, urls))
        .await
        .unwrap();
    assert_eq!(exit, 1, "the only started download failed");
    assert_eq!(
        pending_intake(output.path()),
        [held],
        "only deferrals are retried"
    );
}
