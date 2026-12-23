//! Real polls and downloads against a local server, read back from the record.

use super::*;
use harvester_core::{AiAvailability, AiUnavailableReason};
use harvester_engine::EngineConfig;
use harvester_io::{credentials::StoredKeyReads, NoOpPlatformHandler};
use serde_json::Value;
use tempfile::tempdir;
use wiremock::matchers::path;
use wiremock::{Mock, MockServer, ResponseTemplate};

fn run_plain(output: &Path, downloads: usize) -> i32 {
    engine_logging::initialize_for_tests();
    let mut args = Args::parse_from(&["harvester_batch"]);
    args.output_dir = output.to_owned();
    let services = HostServices::with_adapters(
        || StoredKeyReads {
            openai: KeyReadOutcome::NotRequested,
            brave: KeyReadOutcome::NotRequested,
        },
        move |paths, args, tx, _, _, writers| {
            let mut config = EngineConfig::default_with_output(paths.output_dir.clone());
            config.run_quotas.max_urls_per_run = Some(downloads);
            config.url_policy.block_private_ips = false;
            config.fetched_utc = Arc::new(|| Utc::now().to_rfc3339());
            Ok((
                EffectRunner::with_engine_config(
                    paths.clone(),
                    tx,
                    config,
                    Box::new(NoOpPlatformHandler),
                    Box::new(crate::persistence_sink(paths, args, writers)),
                ),
                None,
                AiAvailability::Unavailable {
                    reason: AiUnavailableReason::MissingApiKey,
                },
            ))
        },
        |_| {},
    )
    .with_watchdog_timeout(Duration::from_secs(8));
    crate::run_main(args, services)
}

async fn serve(server: &MockServer, route: &str, response: ResponseTemplate) {
    Mock::given(path(route))
        .respond_with(response)
        .mount(server)
        .await;
}

fn feed(server: &MockServer, routes: &[&str]) -> ResponseTemplate {
    let items: String = routes
        .iter()
        .map(|route| {
            let url = format!("{}{route}", server.uri());
            let date = chrono::Utc::now().to_rfc2822();
            format!("<item><guid>{url}</guid><pubDate>{date}</pubDate><title>{route}</title><link>{url}</link></item>")
        })
        .collect();
    ResponseTemplate::new(200).set_body_raw(
        format!(r#"<?xml version="1.0"?><rss version="2.0"><channel><title>t</title>{items}</channel></rss>"#),
        "application/rss+xml",
    )
}

fn read_record(output: &Path) -> Vec<Value> {
    let mut files: Vec<_> = std::fs::read_dir(output)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.to_string_lossy().contains(".source_log-"))
        .collect();
    files.sort();
    files
        .iter()
        .flat_map(|path| {
            let text = std::fs::read_to_string(path).unwrap();
            text.lines()
                .map(|line| serde_json::from_str(line).unwrap())
                .collect::<Vec<Value>>()
        })
        .collect()
}

#[tokio::test]
async fn every_link_has_a_complete_path_across_two_runs() {
    let server = MockServer::start().await;
    let article = ResponseTemplate::new(200).set_body_raw(
        format!(
            "<html><head><title>Fixture</title></head><body><article><p>{}</p></article></body></html>",
            "A substantial fixture article about the Harvester pipeline. ".repeat(120)
        ),
        "text/html; charset=utf-8",
    );
    serve(
        &server,
        "/feed-a",
        feed(&server, &["/shared", "/moved", "/held"]),
    )
    .await;
    serve(&server, "/feed-b", feed(&server, &["/shared", "/missing"])).await;
    for route in ["/shared", "/final", "/held"] {
        serve(&server, route, article.clone()).await;
    }
    let final_url = format!("{}/final", server.uri());
    serve(
        &server,
        "/moved",
        ResponseTemplate::new(302).insert_header("location", final_url.as_str()),
    )
    .await;
    serve(&server, "/missing", ResponseTemplate::new(404)).await;
    let output = tempdir().unwrap();
    std::fs::write(
        output.path().join(".sources.ron"),
        format!(
            r#"(sources: [
                (id: "a", source_type: Rss(feed_url: "{0}/feed-a"), enabled: true, max_urls_per_poll: None),
                (id: "b", source_type: Rss(feed_url: "{0}/feed-b"), enabled: true, max_urls_per_poll: None)])"#,
            server.uri()
        ),
    )
    .unwrap();

    for _ in 0..2 {
        let output = output.path().to_owned();
        let code = tokio::task::spawn_blocking(move || run_plain(&output, 2))
            .await
            .unwrap();
        assert_eq!(code, 0);
    }

    let record = read_record(output.path());
    let runs: Vec<_> = record
        .iter()
        .filter(|line| line["line"] == "run_start")
        .map(|line| line["run"].clone())
        .collect();
    assert_eq!(runs.len(), 2);
    assert_ne!(runs[0], runs[1], "two runs on one day have different names");
    let path_of = |run: &Value, route: &str| -> Vec<String> {
        let key = format!("{}{route}", server.uri());
        record
            .iter()
            .filter(|line| line["run"] == *run && line["key"] == key.as_str())
            .map(|line| {
                let source = line["source"].as_str().map(|id| format!("{id}:"));
                format!(
                    "{}{} {}",
                    source.unwrap_or_default(),
                    line["line"].as_str().unwrap(),
                    line["outcome"].as_str().unwrap()
                )
            })
            .collect()
    };
    let sorted = |mut lines: Vec<String>| {
        lines.sort();
        lines
    };
    assert_eq!(
        sorted(path_of(&runs[0], "/shared")),
        [
            "a:intake queued",
            "a:link passed_on",
            "b:intake already_known",
            "b:link passed_on",
            "download saved",
            "text usable",
        ]
    );
    assert_eq!(
        sorted(path_of(&runs[0], "/moved")),
        ["a:intake queued", "a:link passed_on", "download saved"]
    );
    assert_eq!(path_of(&runs[0], "/final"), ["text usable"]);
    let moved = record
        .iter()
        .find(|line| line["final_url"] == final_url.as_str())
        .unwrap();
    assert_eq!(moved["archive_key"], final_url.as_str());
    for (route, source) in [("/held", "a"), ("/missing", "b")] {
        assert_eq!(
            sorted(path_of(&runs[0], route)),
            [
                "download deferred".to_string(),
                format!("{source}:intake queued"),
                format!("{source}:link passed_on"),
            ]
            .into_iter()
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .collect::<Vec<_>>()
        );
    }
    assert_eq!(
        path_of(&runs[1], "/held"),
        ["intake queued", "download saved", "text usable"]
    );
    assert_eq!(
        path_of(&runs[1], "/missing"),
        ["intake queued", "download failed"]
    );
    let ends: Vec<_> = record
        .iter()
        .filter(|line| line["line"] == "run_end")
        .map(|line| line["outcome"].as_str().unwrap())
        .collect();
    assert_eq!(ends, ["finished", "finished"]);
}

#[tokio::test]
async fn an_unwritable_record_does_not_affect_the_articles() {
    let server = MockServer::start().await;
    serve(&server, "/feed", feed(&server, &["/a"])).await;
    let body = "Readable words about chips and power. ".repeat(100);
    serve(
        &server,
        "/a",
        ResponseTemplate::new(200).set_body_raw(
            format!("<html><title>A</title><body><article><p>{body}</p></article></body></html>"),
            "text/html",
        ),
    )
    .await;
    let output = tempdir().unwrap();
    std::fs::write(
        output.path().join(".sources.ron"),
        format!(
            r#"(sources: [(id: "a", source_type: Rss(feed_url: "{}/feed"), enabled: true, max_urls_per_poll: None)])"#,
            server.uri()
        ),
    )
    .unwrap();
    let blocked = format!(".source_log-{}.jsonl", Utc::now().format("%Y-%m"));
    std::fs::create_dir(output.path().join(blocked)).unwrap();

    let folder = output.path().to_owned();
    let code = tokio::task::spawn_blocking(move || run_plain(&folder, 5))
        .await
        .unwrap();

    assert_eq!(code, 0);
    let articles = std::fs::read_dir(output.path())
        .unwrap()
        .filter(|entry| {
            let name = entry.as_ref().unwrap().file_name();
            name.to_string_lossy().ends_with(".md")
        })
        .count();
    assert_eq!(articles, 1);
}
