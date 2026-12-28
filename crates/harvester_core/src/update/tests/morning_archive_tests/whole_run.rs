//! Whole morning runs from intake to publication, across several windows.

use super::*;

#[test]
fn morning_triages_redirects_and_keeps_legacy_matches_before_the_window_out() {
    let redirect =
        "https://digitimes.com/news/a20261126VL214/huawei-ascend-chips-nvidia-atlas.html";
    let final_url =
        "https://www.digitimes.com/newsshow/article.asp?datePublish=2026/11/26&pages=vl&seq=214";
    let old_requested = "https://example.com/old-request";
    let old_url = "https://example.com/old-article";
    let old_date = "2026-10-02T09:00:00Z";
    let dir = tempfile::tempdir().unwrap();
    for (filename, url, fetched, word) in [
        ("today.md", final_url, DATE, "in-window "),
        ("old.md", old_url, old_date, "historical "),
    ] {
        std::fs::write(
            dir.path().join(filename),
            format!(
                "---\nurl: {url}\ntitle: {filename}\nfetched_utc: {fetched}\n---\n\n{}",
                word.repeat(300)
            ),
        )
        .unwrap();
    }
    let state = Fixture::new(&[]).hydrate();
    let state = update(
        state,
        Msg::RestoreCompletedJobs(vec![CompletedJobSnapshot {
            url: old_requested.into(),
            tokens: Some(1000),
            bytes: None,
            links: vec![],
            final_url: None,
            fetched_utc: Some(old_date.into()),
        }]),
    )
    .0;
    let state = update(state, Msg::InputChanged(redirect.into())).0;
    let (state, effects) = update(state, Msg::UrlsSubmitted);
    let job_id = effects
        .iter()
        .find_map(|effect| match effect {
            Effect::EnqueueUrl { job_id, .. } => Some(*job_id),
            _ => None,
        })
        .expect("requested URL is enqueued");
    let state = update(
        state,
        Msg::JobDone {
            job_id,
            result: crate::JobResultKind::Success,
            extracted_links: vec![],
            final_url: Some(final_url.into()),
            fetched_utc: Some(DATE.into()),
        },
    )
    .0;
    let (state, effects) = set_up(
        metadata_replies(state),
        persisted(A, record(START, Some(LAST), None)),
        observation(SidecarObservation::Missing, None),
        true,
    );
    assert!(effects.is_empty());
    let (state, effects) = crate::update(
        state,
        Msg::PipelineRunRequested {
            scope: crate::PipelineRunScope::Resume,
        },
    );
    let registry = harvester_engine::llm::PromptRegistry::with_defaults();
    let input_limit = 20_000;
    let budget = harvester_engine::summary_preparation_budget(input_limit, &registry).unwrap();
    let (state, effects) =
        crate::fixture_support::complete_processing_configuration(state, effects, budget);
    let Effect::LoadArticlesForTriage {
        request_id,
        ordered_entries,
        membership,
        since_utc,
        held,
    } = effects
        .into_iter()
        .find(|effect| matches!(effect, Effect::LoadArticlesForTriage { .. }))
        .expect("morning pre-triage load")
    else {
        unreachable!()
    };
    assert_eq!(since_utc, Some(date(START)));
    assert!(ordered_entries.iter().any(|entry| matches!(
        entry,
        harvester_engine::TriageLoadEntry::Job { id: Some(id), final_url: Some(url), .. }
            if *id == job_id && url == final_url
    )));
    let mut index = harvester_engine::CorpusScanIndex::default();
    let (whole_corpus, _) = index
        .load_delta(
            dir.path(),
            input_limit,
            &registry,
            &ordered_entries,
            None,
            &membership,
            &held,
            Some(request_id),
            |_| {},
        )
        .unwrap();
    assert!(whole_corpus
        .members
        .iter()
        .any(|article| article.url == old_url));
    let (delta, _) = index
        .load_delta(
            dir.path(),
            input_limit,
            &registry,
            &ordered_entries,
            since_utc,
            &membership,
            &held,
            Some(request_id),
            |_| {},
        )
        .unwrap();
    let state = crate::update(
        state,
        Msg::SavedArticlesLoaded {
            request_id,
            articles: index.article_metadata(),
        },
    )
    .0;
    let (mut state, mut effects) =
        crate::update(state, Msg::TriageArticlesLoaded { request_id, delta });
    assert_eq!(
        state
            .triage()
            .articles()
            .iter()
            .map(|article| article.url.as_str())
            .collect::<Vec<_>>(),
        [final_url]
    );

    for (prompt, model, output_json) in [
        (
            PromptId::ArticleTriage,
            "triage-model",
            r#"{"category":"news","priority":5,"tags":["ai"],"rationale":"ok"}"#,
        ),
        (
            PromptId::ArticleSummary,
            "summary-model",
            r#"{"title":"Summary","summary":"Summary","key_points":["point"]}"#,
        ),
        (
            PromptId::ArticleSignalCandidate,
            "score-model",
            r#"{"signal_score":95,"signal_key":"redirect","themes":["ai"],"draft_gist":"Publisher reports an infrastructure event.","source_tier":"Tier1","confidence":"High","reasoning":"Concrete event."}"#,
        ),
    ] {
        let request_id = effects
            .iter()
            .find_map(|effect| match effect {
                Effect::RequestLlmCompletion {
                    request_id,
                    prompt_id,
                    ..
                } if *prompt_id == prompt => Some(*request_id),
                _ => None,
            })
            .unwrap_or_else(|| panic!("{prompt:?} was not dispatched"));
        (state, effects) = crate::update(
            state,
            Msg::LlmCompleted {
                request_id,
                result: crate::LlmResultKind::Success {
                    output_json: output_json.into(),
                    input_tokens: 10,
                    output_tokens: 5,
                    prompt_version: 1,
                    resolved_model: model.into(),
                },
                metadata: None,
            },
        );
    }
    let (state, effect) = export(state, now());
    assert!(matches!(
        effect,
        Effect::ArchiveRequested { window, ordered_urls, .. }
            if window.since_utc() == Some(date(START)) && window.until_utc() == now()
                && ordered_urls == [final_url]
    ));
    let (state, effects) = completed(state);
    let (state, _) = acknowledge(state, &effects);
    assert_outcome(&state, BatchArchiveStatus::Exported, None);
    assert!(state.batch_archive_outcome().unwrap().left_out.is_empty());
}

#[test]
fn window_sequence_accounts_for_membership_export_uniqueness_and_selection() {
    let bootstrap = "2026-09-27T06:00:00.123456Z";
    let boundary = "2026-09-30T10:00:00Z";
    let skipped = "2026-09-28T08:00:00Z";
    let quota_day = "2026-09-29T08:30:00Z";
    let second = "2026-10-01T11:00:00Z";
    let quiet_day = "2026-10-02T11:15:00Z";
    let final_until = "2026-10-03T12:00:00Z";
    let future = "2026-10-03T11:30:00Z";
    let rows = [
        ("first", bootstrap, 99, "first"),
        ("boundary", boundary, 99, "boundary"),
        ("future", future, 99, "future"),
        ("folded", bootstrap, 95, "first"),
        ("excluded", bootstrap, 90, "excluded"),
        ("low", bootstrap, 1, "low"),
    ];
    let mut fixture = Fixture::new(&rows.map(|(name, _, _, _)| (name, Some(5), true, None)));
    let configured = replies(AppState::new());
    for (a, (_, fetched, value, cluster)) in fixture.articles.iter_mut().zip(rows) {
        a.fetched_utc = Some(fetched.into());
        let skey = configured
            .current_summary_cache_key(&a.content_hash)
            .unwrap();
        let key = crate::update::signal_candidate::input_key_for_current_results(
            &configured,
            a,
            &triage(5),
            &skey,
            &summary(),
        )
        .unwrap();
        fixture.scores.insert(
            key,
            SignalCandidateCacheEntry {
                result: score(cluster, value),
                created_at_utc: DATE.into(),
            },
        );
    }
    fixture.exclusions.insert(exclusion("excluded"));
    let mut incomplete = article("incomplete");
    incomplete.fetched_utc = Some(bootstrap.into());
    let mut incomplete_next = article("incomplete-next");
    incomplete_next.fetched_utc = Some(boundary.into());
    let mut incomplete_replay = article("incomplete-replay");
    incomplete_replay.fetched_utc = Some("2026-09-29T09:00:00Z".into());
    let mut incomplete_quiet = article("incomplete-quiet");
    incomplete_quiet.fetched_utc = Some("2026-10-02T09:00:00Z".into());
    let omissions = [
        incomplete,
        incomplete_replay,
        incomplete_next,
        incomplete_quiet,
    ];
    fixture.articles.extend(omissions.iter().cloned());
    let mut recovered = fixture.clone();
    let formerly_incomplete = &omissions[0];
    let triage_key = configured
        .current_triage_cache_key(&formerly_incomplete.content_hash)
        .unwrap();
    let summary_key = configured
        .current_summary_cache_key(&formerly_incomplete.content_hash)
        .unwrap();
    let signal_key = crate::update::signal_candidate::input_key_for_current_results(
        &configured,
        formerly_incomplete,
        &triage(5),
        &summary_key,
        &summary(),
    )
    .unwrap();
    recovered.triages.insert_entry(
        triage_key,
        TriageCacheEntry {
            result: triage(5),
            created_at_utc: DATE.into(),
        },
    );
    recovered.summaries.insert(
        summary_key,
        SummaryCacheEntry {
            result: summary(),
            created_at_utc: DATE.into(),
        },
    );
    recovered.scores.insert(
        signal_key,
        SignalCandidateCacheEntry {
            result: score("recovered", 99),
            created_at_utc: DATE.into(),
        },
    );
    let mut cp = BriefingCheckpoint {
        since_utc: Some(bootstrap.into()),
        ..Default::default()
    };
    let mut confirmed = Vec::new();
    let mut previous = Some(windowed("2026-09-26T00:00:00Z", bootstrap));
    let mut reported = HashSet::new();
    for (until, mark, publish, confirm) in [
        (skipped, SidecarObservation::Missing, true, false),
        (quota_day, sidecar(bootstrap), false, false),
        (boundary, SidecarObservation::Parsed(None), true, true),
        (second, sidecar(boundary), true, true),
        (quiet_day, sidecar(second), false, false),
        (final_until, SidecarObservation::Parsed(None), true, true),
    ] {
        let seen = observation(mark, previous);
        let resolved = resolve_window(&cp, &key(A), &seen, now()).unwrap();
        let active = if until == boundary {
            &recovered
        } else {
            &fixture
        };
        let (state, startup_effects) =
            set_up(metadata_replies(active.hydrate()), cp.clone(), seen, false);
        let mut state = ready_after_setup(
            state,
            &startup_effects,
            &fixture.articles,
            &resolved.since_utc.to_rfc3339(),
            |effects| apply_portfolio_writes(&mut cp, effects),
        );
        let durable = &cp.portfolio[&key(A)];
        if until == skipped {
            assert_eq!(durable.window_start_utc, Some(date(bootstrap)));
            assert_eq!(durable.consumer_confirmed_until_utc, None);
        } else if until == second {
            assert!(durable.confirmation_tracked);
            assert!(!durable.pending_under_tracking);
            assert_eq!(durable.pending_until_utc, None);
            assert_eq!(durable.last_archive_until_utc, Some(date(boundary)));
            assert_eq!(durable.consumer_confirmed_until_utc, Some(date(boundary)));
        }
        let threshold = state.signal_candidate_threshold();
        let excluded = state.signal_exclusions().excluded();
        let deliberate_omissions: HashSet<_> = state
            .saved_results_entries()
            .filter(|entry| {
                entry.signal.as_ref().is_some_and(|score| {
                    score.signal_score < threshold
                        || excluded.contains(&exclusion(&score.signal_key))
                })
            })
            .map(|entry| entry.article.url.clone())
            .collect();
        if until == quota_day {
            state.halt_model_dispatch(crate::state::ModelDispatchHalt::RunQuota("limit".into()));
        }
        let (state, effects) = request(state, date(until));
        apply_portfolio_writes(&mut cp, &effects);
        if !publish {
            if until == quota_day {
                assert!(effects.is_empty());
                assert_outcome(
                    &state,
                    BatchArchiveStatus::CycleFailed,
                    Some(BatchArchiveReason::QuotaHalted),
                );
                assert_eq!(state.batch_archive_since_utc(), Some(date(bootstrap)));
            } else {
                let (state, effects) = acknowledge(state, &effects);
                assert!(effects.is_empty());
                assert_outcome(&state, BatchArchiveStatus::NothingNew, None);
                let left_out = &state.batch_archive_outcome().unwrap().left_out;
                assert_eq!(left_out.len(), 1);
                assert_eq!(left_out[0].url, omissions[3].url);
                assert!(reported.insert(left_out[0].url.clone()));
            }
            continue;
        }
        assert_eq!(cp.portfolio[&key(A)].pending_until_utc, Some(date(until)));
        let (state, effects) = acknowledge(state, &effects);
        let (window, ordered_urls, folds, disposition) = effects
            .into_iter()
            .find_map(|effect| match effect {
                Effect::ArchiveRequested {
                    window,
                    ordered_urls,
                    folds,
                    external: Some(external),
                    ..
                } => Some((window, ordered_urls, folds, external.disposition)),
                _ => None,
            })
            .expect("durable intent releases publication");
        let replaced = matches!(disposition, PreviousArchiveDisposition::Replace { .. });
        assert_eq!(replaced, until == second || until == final_until);
        if replaced {
            let replaced_end = previous.and_then(ArchiveIndex::window_until).unwrap();
            assert!(cp.portfolio[&key(A)]
                .consumer_confirmed_until_utc
                .is_some_and(|evidence| evidence >= replaced_end));
        }
        previous = Some(windowed(&resolved.since_utc.to_rfc3339(), until));
        let (state, save) = completed(state);
        let state = if until == boundary {
            let (state, _) = update(
                state,
                Msg::PortfolioRecordSaved {
                    save_id: save_id(&save),
                    result: Err("crash before checkpoint".into()),
                },
            );
            assert_outcome(
                &state,
                BatchArchiveStatus::Exported,
                Some(BatchArchiveReason::CheckpointNotSaved),
            );
            let stored = &cp.portfolio[&key(A)];
            assert_eq!(stored.pending_until_utc, Some(date(boundary)));
            assert!(stored.pending_under_tracking);
            assert_eq!(stored.last_archive_until_utc, Some(date(skipped)));
            assert!(stored.pending_left_out.contains_key(&omissions[1].url));
            assert!(!ordered_urls.contains(&formerly_incomplete.url));
            state
        } else {
            apply_portfolio_writes(&mut cp, &save);
            let (state, _) = acknowledge(state, &save);
            assert_outcome(&state, BatchArchiveStatus::Exported, None);
            state
        };
        for omission in &state.batch_archive_outcome().unwrap().left_out {
            assert_eq!(omission.reason, "not_finished");
            assert!(fixture.articles.iter().any(|a| a.url == omission.url
                && a.source_title == omission.title
                && window.contains(a.fetched_utc.as_deref())));
            assert!(reported.insert(omission.url.clone()));
        }
        if confirm {
            confirmed.push((window, ordered_urls, folds, deliberate_omissions));
        }
        if until == boundary {
            // Set the desktop checkpoint, run B against its own seed, then clear
            // the desktop checkpoint before returning to A and reconciling P.
            cp.set_since_utc(Some(boundary.into()));
            let (other, startup_effects) = set_up_for(
                metadata_replies(fixture.hydrate()),
                B,
                cp.clone(),
                observation(SidecarObservation::Missing, None),
                true,
            );
            let other = ready_after_setup(
                other,
                &startup_effects,
                &fixture.articles,
                boundary,
                |effects| apply_portfolio_writes(&mut cp, effects),
            );
            let (other, save) = request(other, date(second));
            apply_portfolio_writes(&mut cp, &save);
            let (other, effects) = acknowledge(other, &save);
            assert!(effects
                .iter()
                .any(|effect| matches!(effect, Effect::ArchiveRequested { .. })));
            let (other, save) = completed(other);
            apply_portfolio_writes(&mut cp, &save);
            let _ = acknowledge(other, &save);
            assert_eq!(cp.portfolio[&key(B)].window_start_utc, Some(date(boundary)));
            cp.set_since_utc(None);
        }
    }
    // 1. Window membership is exhaustive and disjoint for dated corpus articles.
    for article in &fixture.articles {
        assert_eq!(
            confirmed
                .iter()
                .filter(|(w, _, _, _)| w.contains(article.fetched_utc.as_deref()))
                .count(),
            1,
            "{}",
            article.url
        );
    }
    // 2. Each exported URL belongs to that archive's half-open window.
    for (window, urls, _, _) in &confirmed {
        assert!(urls.iter().all(|url| fixture
            .articles
            .iter()
            .any(|a| a.url == *url && window.contains(a.fetched_utc.as_deref()))));
    }
    // 3. No document appears in two confirmed archives.
    let mut once = HashSet::new();
    for (_, urls, _, _) in &confirmed {
        for url in urls {
            assert!(once.insert(url));
        }
    }
    // 4. Each unexported member has a concrete selection or left-out explanation.
    assert_eq!(reported, omissions.into_iter().map(|a| a.url).collect());
    for (window, urls, folds, deliberate_omissions) in &confirmed {
        for a in fixture
            .articles
            .iter()
            .filter(|a| window.contains(a.fetched_utc.as_deref()) && !urls.contains(&a.url))
        {
            assert!(
                deliberate_omissions.contains(&a.url)
                    || reported.contains(&a.url)
                    || folds.values().flatten().any(|member| member.url == a.url),
                "unexplained omission: {}",
                a.url
            );
        }
    }
}
