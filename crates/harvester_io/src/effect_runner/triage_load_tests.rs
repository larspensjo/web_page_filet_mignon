//! Loading saved articles for triage.

use super::*;

fn receive_delta(rx: &mpsc::Receiver<Msg>) -> harvester_engine::TriageArticleDelta {
    loop {
        match rx.recv_timeout(Duration::from_secs(5)).unwrap() {
            Msg::TriageArticlesLoadProgress { .. } => {}
            Msg::SavedArticlesLoaded { .. } => {}
            Msg::TriageArticlesLoaded { delta, .. } => return delta,
            other => panic!("unexpected load response: {other:?}"),
        }
    }
}

#[test]
fn incremental_load_prepares_only_arrivals_then_rebudgets_all_held_articles() {
    let temp = tempdir().unwrap();
    write_markdown(temp.path(), "a.md", "https://example.com/a");
    let a_path = temp.path().join("a.md");
    fs::write(
        &a_path,
        format!(
            "{}\n{}",
            fs::read_to_string(&a_path).unwrap(),
            "long content ".repeat(2000)
        ),
    )
    .unwrap();
    let (mut runner, rx) = runner_with_receiver(temp.path());
    runner.llm_max_input_bytes = Some(10_000);
    let urls = [
        "https://example.com/a".to_string(),
        "https://example.com/b".to_string(),
    ];
    let load = |id, held| Effect::LoadArticlesForTriage {
        membership: Default::default(),
        request_id: id,
        ordered_entries: urls
            .iter()
            .cloned()
            .map(harvester_engine::TriageLoadEntry::Url)
            .collect(),
        since_utc: None,
        held,
    };
    runner.enqueue(vec![load(1, vec![])]);
    let first = receive_delta(&rx);
    let held = |delta: &harvester_engine::TriageArticleDelta| {
        delta
            .members
            .iter()
            .map(|a| harvester_engine::HeldArticle {
                url: a.url.clone(),
                content_hash: a.content_hash.clone(),
                preparation_budget: delta.preparation_budget,
            })
            .collect()
    };
    write_markdown(temp.path(), "b.md", "https://example.com/b");
    let b_path = temp.path().join("b.md");
    fs::write(
        &b_path,
        format!(
            "{}\n{}",
            fs::read_to_string(&b_path).unwrap(),
            "long content ".repeat(2000)
        ),
    )
    .unwrap();
    runner.enqueue(vec![load(2, held(&first))]);
    let second = receive_delta(&rx);
    assert_eq!(second.members.len(), 2);
    assert_eq!(second.articles.len(), 1);
    assert_eq!(second.articles[0].url, urls[1]);
    {
        let mut registry = runner.prompt_registry.write().unwrap();
        let mut template = harvester_engine::llm::prompt::PromptTemplateOwned::from(
            registry.active(PromptId::ArticleSummary).unwrap(),
        );
        template
            .system_template
            .push_str(&" extra instructions".repeat(50));
        registry.register_overlay(template);
    }
    runner.enqueue(vec![load(3, held(&second))]);
    let third = receive_delta(&rx);
    assert!(third.preparation_budget < second.preparation_budget);
    assert_eq!(third.members, second.members);
    assert_eq!(third.articles.len(), 2);
    assert!(third.articles[0].prepared_text.len() < first.articles[0].prepared_text.len());
    assert!(third
        .articles
        .iter()
        .all(|a| a.prepared_text.len() <= third.preparation_budget));
    for a in &third.articles {
        assert_eq!(
            a.content_hash,
            second
                .members
                .iter()
                .find(|m| m.url == a.url)
                .unwrap()
                .content_hash
        );
    }
    runner.enqueue(vec![Effect::ResetCorpusScanIndex]);
    assert!(runner
        .corpus_scan_reset_requested
        .load(std::sync::atomic::Ordering::Acquire));
    runner.enqueue(vec![load(4, held(&third))]);
    let fourth = receive_delta(&rx);
    assert_eq!(fourth.members, third.members);
    assert!(!runner
        .corpus_scan_reset_requested
        .load(std::sync::atomic::Ordering::Acquire));
}

fn write_markdown(dir: &Path, filename: &str, url: &str) {
    use harvester_engine::{build_markdown_document, WhitespaceTokenCounter};
    let counter = WhitespaceTokenCounter;
    let (_, markdown) = build_markdown_document(
        url,
        Some("Title"),
        "utf-8",
        "2026-02-14T00:00:00Z",
        "body",
        &counter,
    );
    fs::write(dir.join(filename), markdown).expect("write markdown");
}

#[test]
fn load_articles_for_triage_respects_since_utc_filter() {
    let temp = tempdir().expect("tempdir");
    write_markdown_with_fetched_utc(
        temp.path(),
        "old.md",
        "https://example.com/old",
        "2026-03-20T00:00:00Z",
    );
    write_markdown_with_fetched_utc(
        temp.path(),
        "new.md",
        "https://example.com/new",
        "2026-03-22T00:00:00Z",
    );
    let (runner, rx) = runner_with_receiver(temp.path());
    let since = chrono::DateTime::parse_from_rfc3339("2026-03-21T18:17:00Z")
        .unwrap()
        .with_timezone(&chrono::Utc);

    runner.enqueue(vec![Effect::LoadArticlesForTriage {
        membership: Default::default(),
        held: Vec::new(),
        request_id: 1,
        ordered_entries: ["https://example.com/old", "https://example.com/new"]
            .map(|url| harvester_engine::TriageLoadEntry::Url(url.into()))
            .into(),
        since_utc: Some(since),
    }]);

    let mut saw_progress = false;
    loop {
        let msg = rx
            .recv_timeout(Duration::from_secs(1))
            .expect("expected triage load message");
        match msg {
            Msg::TriageArticlesLoadProgress {
                request_id,
                files_scanned,
                files_total,
                ..
            } => {
                assert_eq!(request_id, 1);
                assert_eq!(files_total, 2);
                assert!(files_scanned >= 1);
                saw_progress = true;
            }
            Msg::SavedArticlesLoaded {
                request_id,
                articles,
            } => {
                assert_eq!(request_id, 1);
                assert_eq!(
                    articles.len(),
                    2,
                    "display metadata also includes pre-checkpoint articles"
                );
                assert!(articles
                    .iter()
                    .all(|article| !article.content_hash.is_empty()));
            }
            Msg::TriageArticlesLoaded { request_id, delta } => {
                assert_eq!(request_id, 1);
                assert_eq!(delta.articles.len(), 1);
                assert_eq!(delta.articles[0].url, "https://example.com/new");
                assert!(
                    saw_progress,
                    "triage loads should emit progress before completion"
                );
                break;
            }
            other => panic!("unexpected message: {:?}", other),
        }
    }
}
