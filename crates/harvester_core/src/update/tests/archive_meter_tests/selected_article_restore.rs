//! Restoring the selected article once startup has settled.

use super::*;
use crate::JobListMode;

#[test]
fn selection_restore_waits_for_initial_pre_triage_resolution() {
    let f = Fixture::selected();
    let state = update(
        replies(f.hydrate()),
        Msg::RestoreDesktopView {
            mode: Some(JobListMode::Results),
            selected_article_url: Some(f.articles[0].url.clone()),
            now: now(),
        },
    )
    .0;
    let (state, id) = request_load(state, &f.articles);
    let state = scan(state, id, &f.articles);
    assert!(state.selected_job_id().is_none());
    assert_eq!(
        state.remembered_article_url(),
        Some(f.articles[0].url.clone())
    );
    let state = resolve(state, id, &f.articles);
    assert_eq!(state.selected_job_id(), Some(1));
}

#[test]
fn selection_restores_after_refused_startup_result_store() {
    let f = Fixture::selected();
    let state = update(
        f.hydrate_with_store_failure(Some("refused")),
        Msg::RestoreDesktopView {
            mode: Some(JobListMode::SinceCheckpoint),
            selected_article_url: Some(f.articles[0].url.clone()),
            now: now(),
        },
    )
    .0;
    let state = load(replies(state), &f.articles);
    assert_eq!(state.startup_readiness(), Readiness::Unavailable);
    assert!(state.startup_settled_with_articles());
    assert_eq!(state.selected_job_id(), Some(1));
}

#[test]
fn selection_restores_after_missing_or_blank_startup_model() {
    for blank in [false, true] {
        let f = Fixture::selected();
        let Msg::LlmMetadataLoaded {
            active_versions,
            mut effective_models,
        } = metadata()
        else {
            unreachable!()
        };
        if blank {
            effective_models.insert(PromptId::ArticleTriage, "  ".into());
        } else {
            effective_models.remove(&PromptId::ArticleTriage);
        }
        let mut state = f.hydrate();
        for msg in [
            Msg::RestoreDesktopView {
                mode: Some(JobListMode::SinceCheckpoint),
                selected_article_url: Some(f.articles[0].url.clone()),
                now: now(),
            },
            Msg::LlmMetadataLoaded {
                active_versions,
                effective_models,
            },
            Msg::BriefingCheckpointLoaded {
                invalid_date: false,
                since_utc: None,
                portfolio: Default::default(),
            },
            Msg::PromptTemplateFilesLoaded,
            Msg::PromptContextsLoaded {
                contexts: HashMap::new(),
            },
        ] {
            state = update(state, msg).0;
        }
        let state = load(state, &f.articles);
        assert_eq!(state.startup_readiness(), Readiness::Unavailable);
        assert!(state.startup_settled_with_articles());
        assert_eq!(state.selected_job_id(), Some(1));
    }
}

#[test]
fn selection_restores_after_startup_prompt_context_failure() {
    let f = Fixture::selected();
    let mut state = f.hydrate();
    for msg in [
        Msg::RestoreDesktopView {
            mode: Some(JobListMode::SinceCheckpoint),
            selected_article_url: Some(f.articles[0].url.clone()),
            now: now(),
        },
        Msg::PromptContextsLoadFailed {
            reason: "required context missing".into(),
        },
        Msg::BriefingCheckpointLoaded {
            invalid_date: false,
            since_utc: None,
            portfolio: Default::default(),
        },
        Msg::PromptTemplateFilesLoaded,
        metadata(),
    ] {
        state = update(state, msg).0;
    }
    let state = load(state, &f.articles);
    assert_eq!(state.startup_readiness(), Readiness::Unavailable);
    assert!(state.startup_settled_with_articles());
    assert_eq!(state.selected_job_id(), Some(1));
}

#[test]
fn selection_restore_waits_for_every_pending_startup_input_even_after_failure() {
    let f = Fixture::selected();
    for pending in 0..4 {
        let mut state = update(AppState::new(), Msg::StartupHydrationRequested).0;
        state = update(
            state,
            Msg::RestoreCompletedJobs(vec![CompletedJobSnapshot {
                url: f.articles[0].url.clone(),
                final_url: None,
                fetched_utc: f.articles[0].fetched_utc.clone(),
                tokens: Some(1000),
                bytes: Some(10000),
                links: vec![],
            }]),
        )
        .0;
        state = update(
            state,
            Msg::RestoreDesktopView {
                mode: Some(JobListMode::SinceCheckpoint),
                selected_article_url: Some(f.articles[0].url.clone()),
                now: now(),
            },
        )
        .0;
        let mut delayed = None;
        for (index, msg) in [
            Msg::BriefingCheckpointLoaded {
                invalid_date: false,
                since_utc: None,
                portfolio: Default::default(),
            },
            metadata(),
            Msg::PromptContextsLoaded {
                contexts: HashMap::new(),
            },
            Msg::ResultStoreUnavailable {
                reason: "refused".into(),
            },
        ]
        .into_iter()
        .enumerate()
        {
            if index == pending {
                delayed = Some(msg);
            } else {
                state = update(state, msg).0;
            }
        }
        state = update(state, Msg::PromptTemplateFilesLoaded).0;
        state = load(state, &f.articles);
        assert!(!state.startup_settled_with_articles());
        assert!(state.selected_job_id().is_none());
        assert_eq!(
            state.remembered_article_url(),
            Some(f.articles[0].url.clone())
        );
        let state = update(state, delayed.unwrap()).0;
        assert!(state.startup_settled_with_articles());
        assert_eq!(state.selected_job_id(), Some(1));
    }
}
