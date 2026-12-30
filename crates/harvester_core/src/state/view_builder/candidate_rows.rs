//! The scored articles: what happened to each one, and their order.

use std::collections::{HashMap, HashSet};

use harvester_engine::llm::dto::SourceTier;

use super::super::signal_candidate_access::SignalCandidateDisplayState as SignalCandidateState;
use super::super::AppState;
use crate::signal_candidate::{
    is_signal_key_excluded, ScoredCandidate, SelectionPolicy, SignalCandidateSelection,
};
use crate::view_model::{
    ScoreBand, SignalCandidateOutcome, SignalCandidateRow, SignalCandidateRowState,
};

impl AppState {
    pub fn build_signal_candidate_rows(&self) -> Vec<SignalCandidateRow> {
        let states = self.display_signal_states();
        let completed_candidates: Vec<ScoredCandidate> = states
            .iter()
            .filter_map(|(url, state)| match state {
                SignalCandidateState::Completed { result } => Some(ScoredCandidate {
                    url: (*url).to_string(),
                    content_hash: self
                        .content_hash_for_url(url)
                        .and_then(crate::signal_candidate::foldable_content_hash)
                        .map(str::to_owned),
                    result: (*result).clone(),
                }),
                _ => None,
            })
            .collect();
        let active_prompt_version = self
            .active_version_for(harvester_engine::llm::prompt::PromptId::ArticleSignalCandidate)
            .unwrap_or_default();
        let threshold = self.signal_candidate_threshold();
        let selection = SignalCandidateSelection::compute(
            &completed_candidates,
            SelectionPolicy {
                threshold,
                active_prompt_version,
                excluded: self.signal_exclusions().excluded().clone(),
            },
        );

        let selected_urls: HashSet<&str> =
            selection.selected_urls.iter().map(String::as_str).collect();
        let gist_by_url: HashMap<_, _> = states
            .iter()
            .filter(|(url, _)| selected_urls.contains(url))
            .filter_map(|(url, state)| match state {
                SignalCandidateState::Completed { result } => {
                    Some((*url, truncate_signal_candidate_gist(&result.draft_gist)))
                }
                _ => None,
            })
            .collect();
        let job_id_by_url: HashMap<&str, crate::JobId> = self
            .jobs
            .iter()
            .map(|(job_id, job)| (job.url.as_str(), *job_id))
            .collect();
        let mut rows = Vec::new();
        for (url, state) in states {
            let Some(job_id) = job_id_by_url.get(url).copied() else {
                continue;
            };
            match state {
                SignalCandidateState::Pending => continue,
                SignalCandidateState::Scoring => {
                    rows.push(SignalCandidateRow {
                        job_id,
                        url: url.to_string(),
                        score: 0,
                        score_band: ScoreBand::Low,
                        source_tier: SourceTier::Tier3,
                        themes: Vec::new(),
                        gist_truncated: String::new(),
                        dupes_count: 0,
                        state_label: SignalCandidateRowState::Scoring,
                        signal_key: String::new(),
                        outcome: None,
                    });
                }
                SignalCandidateState::Failed { class, reason } => {
                    rows.push(SignalCandidateRow {
                        job_id,
                        url: url.to_string(),
                        score: 0,
                        score_band: ScoreBand::Low,
                        source_tier: SourceTier::Tier3,
                        themes: Vec::new(),
                        gist_truncated: String::new(),
                        dupes_count: 0,
                        state_label: match class {
                            crate::ScoringFailureClass::Wait => SignalCandidateRowState::Waiting {
                                reason: reason.to_owned(),
                                retries_next_run: self.waiting_score_can_retry(job_id, url),
                            },
                            crate::ScoringFailureClass::Content => {
                                SignalCandidateRowState::Failed {
                                    reason: reason.to_owned(),
                                }
                            }
                        },
                        signal_key: String::new(),
                        outcome: None,
                    });
                }
                SignalCandidateState::Completed { result } => {
                    let score_band = match result.signal_score {
                        80..=u8::MAX => ScoreBand::High,
                        60..=79 => ScoreBand::Mid,
                        _ => ScoreBand::Low,
                    };
                    let dupes_count = selection
                        .membership_for_signal_key(&result.signal_key)
                        .map_or(0, |membership| membership.urls.len())
                        .saturating_sub(1);
                    let is_excluded = is_signal_key_excluded(
                        self.signal_exclusions().excluded(),
                        &result.signal_key,
                        active_prompt_version,
                    );
                    let outcome = if is_excluded {
                        SignalCandidateOutcome::Excluded
                    } else if result.signal_score < threshold {
                        SignalCandidateOutcome::BelowThreshold
                    } else if selected_urls.contains(url) {
                        SignalCandidateOutcome::Selected
                    } else {
                        SignalCandidateOutcome::Deduplicated {
                            kept_gist: selection
                                .membership_for_url(url)
                                .and_then(|membership| membership.representative.as_deref())
                                .and_then(|kept| gist_by_url.get(kept))
                                .cloned()
                                .unwrap_or_default(),
                        }
                    };
                    rows.push(SignalCandidateRow {
                        job_id,
                        url: url.to_string(),
                        score: result.signal_score,
                        score_band,
                        source_tier: result.source_tier,
                        themes: result.themes.clone(),
                        gist_truncated: truncate_signal_candidate_gist(&result.draft_gist),
                        dupes_count,
                        state_label: SignalCandidateRowState::Scored,
                        signal_key: result.signal_key.clone(),
                        outcome: Some(outcome),
                    });
                }
            }
        }

        rows.sort_by(|a, b| {
            signal_candidate_sort_rank(a)
                .cmp(&signal_candidate_sort_rank(b))
                .then(b.score.cmp(&a.score))
                .then(a.url.cmp(&b.url))
        });
        rows
    }

    fn waiting_score_can_retry(&self, job_id: crate::JobId, url: &str) -> bool {
        let job = &self.jobs[&job_id];
        // The next load takes completed downloads and filters their corpus dates
        // with the same window membership used by the saved-results projection.
        job.stage == crate::Stage::Done
            && job.outcome == Some(crate::JobResultKind::Success)
            && self.saved_results_for_url(url).is_some_and(|entry| {
                entry.in_window
                    && entry.actionable
                    && entry.signal.is_none()
                    && entry.signal_key.is_some()
                    && entry.triage.as_ref().is_some_and(|(_, triage)| {
                        triage.priority > self.briefing_triage_policy().cutoff_exclusive
                    })
            })
    }
}

fn signal_candidate_sort_rank(row: &SignalCandidateRow) -> u8 {
    match &row.outcome {
        Some(SignalCandidateOutcome::Selected) => 0,
        Some(SignalCandidateOutcome::Deduplicated { .. }) => 1,
        Some(SignalCandidateOutcome::BelowThreshold) => 2,
        Some(SignalCandidateOutcome::Excluded) => 3,
        None => match row.state_label {
            SignalCandidateRowState::Failed { .. } => 6,
            SignalCandidateRowState::Waiting { .. } => 5,
            _ => 4,
        },
    }
}

fn truncate_signal_candidate_gist(text: &str) -> String {
    const MAX_CHARS: usize = 180;
    let total_chars = text.chars().count();
    if total_chars <= MAX_CHARS {
        return text.to_string();
    }
    let mut out: String = text.chars().take(MAX_CHARS).collect();
    out.push('…');
    out
}
