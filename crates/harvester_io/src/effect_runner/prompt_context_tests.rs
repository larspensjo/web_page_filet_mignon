//! Loading the prompt contexts a run requires.

use super::*;

fn write_prompt_context(dir: &Path, filename: &str, prompt_id: PromptId) {
    fs::create_dir_all(dir).expect("create contexts dir");
    fs::write(
        dir.join(filename),
        format!(
            "[meta]\nprompt_id = \"{}\"\nschema_version = 1\nversion = 1\nupdated = \"2026-04-24\"\n\n[variables]\npolicy = \"test policy\"\n",
            prompt_id
        ),
    )
    .expect("write context");
}

#[test]
fn load_prompt_contexts_fails_when_required_triage_context_is_missing() {
    let temp = tempdir().expect("tempdir");
    let contexts_dir = temp.path().join("contexts");
    fs::create_dir_all(&contexts_dir).expect("create contexts dir");
    write_prompt_context(
        &contexts_dir,
        "article_summary.toml",
        PromptId::ArticleSummary,
    );

    let (runner, rx) = runner_with_receiver(temp.path());
    runner.enqueue(vec![Effect::LoadPromptContexts]);

    let msg = rx
        .recv_timeout(Duration::from_secs(1))
        .expect("expected contexts loaded msg");
    match msg {
        Msg::PromptContextsLoaded { contexts } => {
            assert!(contexts.contains_key(&PromptId::ArticleSummary));
            assert!(!contexts.contains_key(&PromptId::ArticleTriage));
        }
        other => panic!("unexpected message: {:?}", other),
    }

    let msg = rx
        .recv_timeout(Duration::from_secs(1))
        .expect("expected context load failed msg");

    match msg {
        Msg::PromptContextsLoadFailed { reason } => {
            assert!(reason.contains("required ArticleTriage context file missing"));
            assert!(reason.contains("article_triage.toml"));
        }
        other => panic!("unexpected message: {:?}", other),
    }
}

#[test]
fn standalone_summary_configuration_accepts_missing_triage_context() {
    let temp = tempdir().expect("tempdir");
    let contexts_dir = temp.path().join("contexts");
    fs::create_dir_all(&contexts_dir).unwrap();
    write_prompt_context(
        &contexts_dir,
        "article_summary.toml",
        PromptId::ArticleSummary,
    );
    let (runner, rx) = runner_with_receiver(temp.path());
    runner.enqueue(vec![Effect::LoadProcessingConfiguration {
        request_id: 44,
        require_triage_context: false,
    }]);
    match rx.recv_timeout(Duration::from_secs(1)).unwrap() {
        Msg::ProcessingConfigurationLoaded {
            request_id,
            contexts,
            ..
        } => {
            assert_eq!(request_id, 44);
            assert!(contexts.contains_key(&PromptId::ArticleSummary));
            assert!(!contexts.contains_key(&PromptId::ArticleTriage));
        }
        other => panic!("unexpected message: {other:?}"),
    }
}

#[test]
fn load_prompt_contexts_fails_when_required_triage_context_is_invalid() {
    let temp = tempdir().expect("tempdir");
    let contexts_dir = temp.path().join("contexts");
    fs::create_dir_all(&contexts_dir).expect("create contexts dir");
    fs::write(contexts_dir.join("article_triage.toml"), "bad toml").expect("write invalid file");
    write_prompt_context(
        &contexts_dir,
        "article_summary.toml",
        PromptId::ArticleSummary,
    );

    let (runner, rx) = runner_with_receiver(temp.path());
    runner.enqueue(vec![Effect::LoadPromptContexts]);

    let msg = rx
        .recv_timeout(Duration::from_secs(1))
        .expect("expected contexts loaded msg");
    match msg {
        Msg::PromptContextsLoaded { contexts } => {
            assert!(contexts.contains_key(&PromptId::ArticleSummary));
            assert!(!contexts.contains_key(&PromptId::ArticleTriage));
        }
        other => panic!("unexpected message: {:?}", other),
    }

    let msg = rx
        .recv_timeout(Duration::from_secs(1))
        .expect("expected context load failed msg");

    match msg {
        Msg::PromptContextsLoadFailed { reason } => {
            assert!(reason.contains("required ArticleTriage context failed to load"));
            assert!(reason.contains("article_triage.toml"));
        }
        other => panic!("unexpected message: {:?}", other),
    }
}
