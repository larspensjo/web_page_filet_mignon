//! What the effect runner needs to poll news sources and to report results.

mod brave_poll;
mod brave_search;
mod llm_result;
mod rss_poll;
#[cfg(test)]
mod test_support;

use std::sync::mpsc;

use harvester_core::{Msg, Stage};
use harvester_engine::llm::prompt::PromptId;

pub use brave_poll::{
    force_brave_search_from_env, handle_brave_source_poll, BravePollContext, FORCE_BRAVE_SEARCH_ENV,
};
pub use llm_result::map_llm_event;
pub use rss_poll::{handle_rss_source_poll, RssPollContext};

pub fn prompt_context_filename(prompt_id: PromptId) -> &'static str {
    match prompt_id {
        PromptId::ArticleTriage => "article_triage.toml",
        PromptId::ArticleSummary => "article_summary.toml",
        PromptId::ArticleSignalCandidate => "article_signal_candidate.toml",
    }
}

pub struct PollGuard {
    msg_tx: mpsc::Sender<Msg>,
    timeline: Option<std::sync::Arc<std::sync::Mutex<crate::run_timeline::RunTimeline>>>,
}

impl PollGuard {
    pub fn with_timeline(
        msg_tx: mpsc::Sender<Msg>,
        timeline: std::sync::Arc<std::sync::Mutex<crate::run_timeline::RunTimeline>>,
    ) -> Self {
        Self {
            msg_tx,
            timeline: Some(timeline),
        }
    }
}

impl Drop for PollGuard {
    fn drop(&mut self) {
        let _ = self.msg_tx.send(Msg::AllSourcesPollEnded);
        if let Some(timeline) = &self.timeline {
            timeline
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .poll_ended(std::time::Instant::now());
        }
    }
}

pub fn map_stage(stage: harvester_engine::Stage) -> Stage {
    match stage {
        harvester_engine::Stage::Queued => Stage::Queued,
        harvester_engine::Stage::Downloading => Stage::Downloading,
        harvester_engine::Stage::Sanitizing => Stage::Sanitizing,
        harvester_engine::Stage::Converting => Stage::Converting,
        harvester_engine::Stage::Tokenizing => Stage::Tokenizing,
        harvester_engine::Stage::Writing => Stage::Writing,
        harvester_engine::Stage::Done => Stage::Done,
    }
}

#[cfg(test)]
mod prompt_context_filename_tests {
    use super::*;

    #[test]
    fn every_prompt_id_has_a_context_filename() {
        for id in [
            PromptId::ArticleTriage,
            PromptId::ArticleSummary,
            PromptId::ArticleSignalCandidate,
        ] {
            let fname = prompt_context_filename(id);
            assert!(!fname.is_empty(), "missing filename for {id:?}");
        }
    }
}
