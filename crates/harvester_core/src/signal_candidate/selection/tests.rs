//! Threshold, exclusions, folding and order of the picked articles.

use super::super::exclusions::ACTIVE_PROMPT_ID;
use super::super::test_support::sample_result;
use super::*;
use harvester_engine::llm::dto::SourceTier;

fn cand(url: &str, score: u8, key: &str, tier: SourceTier) -> ScoredCandidate {
    ScoredCandidate {
        url: url.into(),
        content_hash: None,
        result: sample_result(score, key, tier),
    }
}

fn policy(threshold: u8, excluded: HashSet<OverrideKey>) -> SelectionPolicy {
    SelectionPolicy {
        threshold,
        active_prompt_version: 1,
        excluded,
    }
}

fn hashed(mut candidate: ScoredCandidate, hash: &str) -> ScoredCandidate {
    candidate.content_hash = Some(hash.into());
    candidate
}

#[test]
fn identical_content_elects_by_tier_score_url_before_same_event_grouping() {
    let input = vec![
        hashed(cand("tier2", 99, "other-slug", SourceTier::Tier2), "shared"),
        hashed(cand("z", 90, "unrelated-slug", SourceTier::Tier1), "shared"),
        hashed(cand("a", 90, "chosen-slug", SourceTier::Tier1), "shared"),
        hashed(
            cand("lower", 80, "fourth-slug", SourceTier::Tier1),
            "shared",
        ),
        hashed(cand("below", 40, "fifth-slug", SourceTier::Tier1), "shared"),
    ];
    let selection = SignalCandidateSelection::compute(&input, policy(60, Default::default()));
    assert_eq!(selection.selected_urls, vec!["a"]);
    let members = &selection.folds[&archive_url_key("a")];
    assert_eq!(
        members.iter().map(|m| m.url.as_str()).collect::<Vec<_>>(),
        vec!["z", "lower", "tier2"]
    );
    assert!(members
        .iter()
        .all(|m| m.reason == ArchiveFoldReason::IdenticalContent));
    assert_eq!(members[0].signal_key.as_deref(), Some("unrelated-slug"));
    for url in ["a", "z", "lower", "tier2"] {
        let membership = selection.membership_for_url(url).unwrap();
        assert_eq!(membership.representative.as_deref(), Some("a"));
        assert_eq!(membership.urls.len(), 4);
    }
    assert!(selection.membership_for_url("below").is_none());
    for shift in 0..input.len() {
        let mut permuted = input.clone();
        permuted.rotate_left(shift);
        assert_eq!(
            selection,
            SignalCandidateSelection::compute(&permuted, policy(60, Default::default()))
        );
        permuted.reverse();
        assert_eq!(
            selection,
            SignalCandidateSelection::compute(&permuted, policy(60, Default::default()))
        );
    }
}

#[test]
fn unknown_content_hashes_never_fold() {
    let input = vec![
        cand("a", 90, "first", SourceTier::Tier1),
        cand("b", 80, "second", SourceTier::Tier1),
        hashed(cand("c", 70, "third", SourceTier::Tier1), ""),
        hashed(cand("d", 60, "fourth", SourceTier::Tier1), ""),
    ];
    let selection = SignalCandidateSelection::compute(&input, policy(60, Default::default()));
    assert_eq!(selection.selected_urls, vec!["a", "b", "c", "d"]);
    assert!(selection.folds.is_empty());
}

#[test]
fn content_fold_does_not_pull_the_twins_other_same_event_members_into_its_group() {
    let input = vec![
        hashed(cand("a", 90, "first", SourceTier::Tier1), "shared"),
        hashed(cand("b", 85, "second", SourceTier::Tier2), "shared"),
        hashed(cand("c", 80, "second", SourceTier::Tier2), "unique"),
    ];
    let selection = SignalCandidateSelection::compute(&input, policy(60, Default::default()));
    assert_eq!(selection.selected_urls, vec!["a", "c"]);
    assert_eq!(selection.folds.len(), 1);
    assert_eq!(selection.folds[&archive_url_key("a")][0].url, "b");
    assert_eq!(
        selection.folds[&archive_url_key("a")][0].reason,
        ArchiveFoldReason::IdenticalContent
    );
    assert_eq!(
        selection
            .membership_for_url("b")
            .unwrap()
            .representative
            .as_deref(),
        Some("a")
    );
    assert_eq!(selection.membership_for_url("c").unwrap().urls, vec!["c"]);
    let key_membership = selection.membership_for_signal_key("second").unwrap();
    assert_eq!(key_membership.urls, vec!["b", "c"]);
    assert_eq!(key_membership.representative.as_deref(), Some("c"));
    let mut permuted = input.clone();
    permuted.reverse();
    assert_eq!(
        selection,
        SignalCandidateSelection::compute(&permuted, policy(60, Default::default()))
    );
}

#[test]
fn empty_clean_text_hash_never_folds() {
    let empty_hash = harvester_engine::llm::replay::content_hash("");
    let input = vec![
        hashed(cand("a", 90, "first", SourceTier::Tier1), &empty_hash),
        hashed(cand("b", 80, "second", SourceTier::Tier1), &empty_hash),
    ];
    let selection = SignalCandidateSelection::compute(&input, policy(60, Default::default()));
    assert_eq!(selection.selected_urls, vec!["a", "b"]);
    assert!(selection.folds.is_empty());
}

#[test]
fn excluded_identical_twin_does_not_remove_surviving_copy() {
    let input = vec![
        hashed(cand("a", 90, "excluded", SourceTier::Tier1), "shared"),
        hashed(cand("b", 80, "survivor", SourceTier::Tier2), "shared"),
    ];
    let excluded = HashSet::from([OverrideKey {
        signal_key: "excluded".into(),
        prompt_id: ACTIVE_PROMPT_ID.into(),
        prompt_version: 1,
    }]);
    let selection = SignalCandidateSelection::compute(&input, policy(60, excluded));
    assert_eq!(selection.selected_urls, vec!["b"]);
    assert!(selection.folds.is_empty());
}

#[test]
fn identical_followers_follow_same_event_member_with_original_reason_and_election_order() {
    let input = vec![
        cand("rep", 80, "vistra-loan-nuclear-uprates", SourceTier::Tier1),
        hashed(
            cand(
                "member",
                95,
                "doe-loan-vistra-nuclear-fleet-uprates",
                SourceTier::Tier2,
            ),
            "shared",
        ),
        hashed(
            cand("twin", 90, "completely-different-slug", SourceTier::Tier2),
            "shared",
        ),
        cand(
            "event",
            85,
            "vistra-financing-nuclear-uprates",
            SourceTier::Tier2,
        ),
    ];
    let selection = SignalCandidateSelection::compute(&input, policy(60, Default::default()));
    assert_eq!(selection.selected_urls, vec!["rep"]);
    let members = &selection.folds[&archive_url_key("rep")];
    assert_eq!(
        members
            .iter()
            .map(|m| (m.url.as_str(), m.reason))
            .collect::<Vec<_>>(),
        vec![
            ("member", ArchiveFoldReason::SameEvent),
            ("twin", ArchiveFoldReason::IdenticalContent),
            ("event", ArchiveFoldReason::SameEvent),
        ]
    );
    assert_eq!(
        selection
            .membership_for_url("twin")
            .unwrap()
            .representative
            .as_deref(),
        Some("rep")
    );
    for shift in 0..input.len() {
        let mut permuted = input.clone();
        permuted.rotate_left(shift);
        permuted.reverse();
        assert_eq!(
            selection,
            SignalCandidateSelection::compute(&permuted, policy(60, Default::default()))
        );
    }
}

#[test]
fn threshold_filters_low_scores() {
    let input = vec![
        cand("a", 80, "k1", SourceTier::Tier1),
        cand("b", 40, "k2", SourceTier::Tier1),
    ];
    let sel = SignalCandidateSelection::compute(&input, policy(60, Default::default()));
    assert_eq!(sel.selected_urls, vec!["a"]);
}

#[test]
fn merged_keys_elect_by_tier_score_url_and_exclusions_promote_only_named_articles() {
    let keys = [
        "vistra-4b-loan-nuclear-plant-upgrades",
        "doe-loan-vistra-nuclear-fleet-uprates",
        "us-lend-vistra-nuclear-output",
    ];
    let input = vec![
        cand("tier2", 99, keys[0], SourceTier::Tier2),
        cand("z", 90, keys[1], SourceTier::Tier1),
        cand("a", 90, keys[2], SourceTier::Tier1),
        cand("lower", 80, keys[1], SourceTier::Tier1),
        cand("below", 40, keys[0], SourceTier::Tier1),
    ];
    let original = SignalCandidateSelection::compute(&input, policy(60, HashSet::new()));
    assert_eq!(original.selected_urls, vec!["a"]);
    let members = &original.folds[&archive_url_key("a")];
    assert_eq!(
        members
            .iter()
            .map(|member| member.url.as_str())
            .collect::<Vec<_>>(),
        vec!["z", "lower", "tier2"]
    );
    assert_eq!(members[2].signal_key.as_deref(), Some(keys[0]));
    assert!(members
        .iter()
        .all(|member| member.reason == ArchiveFoldReason::SameEvent));
    assert!(original.membership_for_url("below").is_none());
    let mut excluded = HashSet::new();
    for (key, expected) in [
        (keys[2], vec!["z"]),
        (keys[1], vec!["tier2"]),
        (keys[0], vec![]),
    ] {
        excluded.insert(OverrideKey {
            signal_key: key.into(),
            prompt_id: ACTIVE_PROMPT_ID.into(),
            prompt_version: 1,
        });
        let selection = SignalCandidateSelection::compute(&input, policy(60, excluded.clone()));
        assert_eq!(selection.selected_urls, expected);
        assert_eq!(
            selection.membership_for_signal_key(key).unwrap().group_id,
            original.membership_for_signal_key(key).unwrap().group_id
        );
        assert_eq!(
            selection.membership_for_signal_key(key).unwrap().urls.len(),
            4
        );
        let reversed: Vec<_> = input.iter().rev().cloned().collect();
        assert_eq!(
            selection,
            SignalCandidateSelection::compute(&reversed, policy(60, excluded.clone()))
        );
        assert!(selection.folds.values().flatten().all(|member| !excluded
            .iter()
            .any(|key| Some(&key.signal_key) == member.signal_key.as_ref())));
        if expected.is_empty() {
            assert!(selection.folds.is_empty());
            assert!(selection
                .membership_for_signal_key(key)
                .unwrap()
                .representative
                .is_none());
        }
    }
}

#[test]
fn dedup_by_signal_key_keeps_best_tier_then_score() {
    let input = vec![
        cand("a", 80, "same-key", SourceTier::Tier2),
        cand("b", 70, "same-key", SourceTier::Tier1),
        cand("c", 90, "same-key", SourceTier::Tier3),
    ];
    let sel = SignalCandidateSelection::compute(&input, policy(60, Default::default()));
    assert_eq!(
        sel.selected_urls,
        vec!["b"],
        "Tier1 representative wins over Tier2/Tier3"
    );
}

#[test]
fn dedup_by_canonical_model_access_restriction_key() {
    let input = vec![
        cand(
            "a",
            92,
            "anthropic-model-access-suspension-foreign-national-order",
            SourceTier::Tier2,
        ),
        cand(
            "b",
            86,
            "anthropic-disables-fable-mythos-export-controls",
            SourceTier::Tier2,
        ),
        cand(
            "c",
            84,
            "anthropic-disable-advanced-models-foreign-access",
            SourceTier::Tier1,
        ),
        cand(
            "d",
            73,
            "anthropic-blocks-claude-fable-mythos-access",
            SourceTier::Tier3,
        ),
    ];

    let sel = SignalCandidateSelection::compute(&input, policy(60, Default::default()));

    assert_eq!(sel.selected_urls, vec!["c"]);
    assert_eq!(
        sel.membership_for_signal_key("anthropic-export-controls-mythos-fable")
            .unwrap()
            .urls
            .len(),
        4
    );
}

#[test]
fn canonical_model_access_restriction_exclusion_removes_cluster() {
    let input = vec![
        cand(
            "a",
            92,
            "anthropic-model-access-suspension-foreign-national-order",
            SourceTier::Tier2,
        ),
        cand(
            "b",
            86,
            "anthropic-disables-fable-mythos-export-controls",
            SourceTier::Tier2,
        ),
    ];
    let mut excluded = HashSet::new();
    excluded.insert(OverrideKey {
        signal_key: "anthropic-export-controls-mythos-fable".into(),
        prompt_id: "ArticleSignalCandidate".into(),
        prompt_version: 1,
    });

    let sel = SignalCandidateSelection::compute(&input, policy(60, excluded));

    assert!(sel.selected_urls.is_empty());
}

#[test]
fn model_release_key_does_not_cluster_with_access_restriction() {
    let input = vec![
        cand(
            "a",
            86,
            "anthropic-disables-fable-mythos-export-controls",
            SourceTier::Tier2,
        ),
        cand(
            "b",
            85,
            "anthropic-claude-fable-5-launch-pricing",
            SourceTier::Tier2,
        ),
    ];

    let sel = SignalCandidateSelection::compute(&input, policy(60, Default::default()));

    assert_eq!(sel.selected_urls.len(), 2);
}

#[test]
fn dedup_tie_breaks_within_same_tier_by_score_then_url() {
    let input = vec![
        cand("z", 80, "same-key", SourceTier::Tier1),
        cand("a", 80, "same-key", SourceTier::Tier1),
        cand("m", 70, "same-key", SourceTier::Tier1),
    ];
    let sel = SignalCandidateSelection::compute(&input, policy(60, Default::default()));
    assert_eq!(sel.selected_urls, vec!["a"]);
}

#[test]
fn manual_exclusion_removes_cluster() {
    let input = vec![
        cand("a", 90, "drop-this-cluster", SourceTier::Tier1),
        cand("b", 80, "keep-this-cluster", SourceTier::Tier2),
    ];
    let mut excluded = HashSet::new();
    excluded.insert(OverrideKey {
        signal_key: "drop-this-cluster".into(),
        prompt_id: "ArticleSignalCandidate".into(),
        prompt_version: 1,
    });
    let sel = SignalCandidateSelection::compute(&input, policy(60, excluded));
    assert_eq!(sel.selected_urls, vec!["b"]);
}

#[test]
fn stale_manual_exclusion_version_does_not_remove_current_cluster() {
    let input = vec![cand("a", 90, "same-cluster", SourceTier::Tier1)];
    let mut excluded = HashSet::new();
    excluded.insert(OverrideKey {
        signal_key: "same-cluster".into(),
        prompt_id: "ArticleSignalCandidate".into(),
        prompt_version: 1,
    });
    let sel = SignalCandidateSelection::compute(
        &input,
        SelectionPolicy {
            threshold: 60,
            active_prompt_version: 2,
            excluded,
        },
    );
    assert_eq!(sel.selected_urls, vec!["a"]);
}

#[test]
fn final_sort_is_score_desc_tier_asc_url() {
    let input = vec![
        cand("z", 80, "k1", SourceTier::Tier2),
        cand("a", 80, "k2", SourceTier::Tier1),
        cand("m", 90, "k3", SourceTier::Tier3),
    ];
    let sel = SignalCandidateSelection::compute(&input, policy(60, Default::default()));
    assert_eq!(sel.selected_urls, vec!["m", "a", "z"]);
}

#[test]
fn cluster_counts_reported_for_dupes_column() {
    let input = vec![
        cand("a", 90, "shared", SourceTier::Tier1),
        cand("b", 80, "shared", SourceTier::Tier2),
        cand("c", 70, "shared", SourceTier::Tier3),
        cand("d", 60, "solo", SourceTier::Tier1),
    ];
    let sel = SignalCandidateSelection::compute(&input, policy(60, Default::default()));
    assert_eq!(sel.membership_for_url("a").unwrap().urls.len(), 3);
    assert_eq!(sel.membership_for_url("d").unwrap().urls.len(), 1);
    assert_eq!(
        sel.membership_for_url("b")
            .unwrap()
            .representative
            .as_deref(),
        Some("a")
    );
    assert_eq!(
        sel.membership_for_signal_key("shared"),
        sel.membership_for_url("c")
    );
    assert_eq!(sel.membership_for_url("a").unwrap().group_id, "shared");
    assert!(sel.membership_for_signal_key("unknown").is_none());
    assert!(sel.membership_for_url("unknown").is_none());
}

#[test]
fn fold_membership_keeps_raw_keys_in_election_order_under_input_permutation() {
    let input = vec![
        cand(
            "z",
            90,
            "anthropic-model-access-suspension-foreign-national-order",
            SourceTier::Tier2,
        ),
        cand(
            "b",
            80,
            "anthropic-disables-fable-mythos-export-controls",
            SourceTier::Tier1,
        ),
        cand(
            "a",
            80,
            "anthropic-disables-fable-mythos-export-controls",
            SourceTier::Tier1,
        ),
        cand(
            "c",
            70,
            "anthropic-disable-advanced-models-foreign-access",
            SourceTier::Tier1,
        ),
        cand("below", 30, "another-key", SourceTier::Tier1),
    ];
    let expected = SignalCandidateSelection::compute(&input, policy(60, Default::default()));
    assert_eq!(expected.selected_urls, vec!["a"]);
    let members = &expected.folds[&archive_url_key("a")];
    assert_eq!(
        members
            .iter()
            .map(|member| member.url.as_str())
            .collect::<Vec<_>>(),
        vec!["b", "c", "z"]
    );
    assert_eq!(
        members[1].signal_key.as_deref(),
        Some("anthropic-disable-advanced-models-foreign-access")
    );
    assert!(members
        .iter()
        .all(|member| member.reason == ArchiveFoldReason::SameEvent));
    assert!(expected.membership_for_url("below").is_none());
    for shift in 0..input.len() {
        let mut permuted = input.clone();
        permuted.rotate_left(shift);
        assert_eq!(
            expected,
            SignalCandidateSelection::compute(&permuted, policy(60, Default::default()))
        );
        permuted.reverse();
        assert_eq!(
            expected,
            SignalCandidateSelection::compute(&permuted, policy(60, Default::default()))
        );
    }
}

#[test]
fn excluded_exact_key_group_has_membership_but_no_representative_or_folds() {
    let input = vec![
        cand("a", 90, "shared", SourceTier::Tier1),
        cand("b", 80, "shared", SourceTier::Tier2),
    ];
    let excluded = [OverrideKey {
        signal_key: "shared".into(),
        prompt_id: ACTIVE_PROMPT_ID.into(),
        prompt_version: 1,
    }]
    .into_iter()
    .collect();
    let selection = SignalCandidateSelection::compute(&input, policy(60, excluded));
    assert!(selection.selected_urls.is_empty());
    assert!(selection.folds.is_empty());
    let membership = selection.membership_for_signal_key("shared").unwrap();
    assert_eq!(membership.urls, vec!["a", "b"]);
    assert_eq!(membership.representative, None);
}

#[test]
fn selection_keeps_all_clusters_without_cap() {
    // 30 distinct above-threshold clusters — more than the old cap of 25.
    let input: Vec<ScoredCandidate> = (0..30)
        .map(|i| {
            cand(
                &format!("https://example.com/{i}"),
                90,
                &format!("key-{i}"),
                SourceTier::Tier1,
            )
        })
        .collect();
    let sel = SignalCandidateSelection::compute(&input, policy(60, Default::default()));
    assert_eq!(
        sel.selected_urls.len(),
        30,
        "no cap: every distinct above-threshold cluster is selected"
    );
}
