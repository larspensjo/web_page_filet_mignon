//! Reducer-owned startup outcomes, independent of run orchestration.
use super::AppState;
use crate::Msg;
use engine_logging::engine_warn;
use harvester_engine::llm::prompt::PromptId;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum StartupInputOutcome {
    #[default]
    Pending,
    Loaded,
    Failed,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum InitialArticleWindowOutcome {
    #[default]
    Pending,
    LoadedAndResolved,
    /// No history was read. Settled like Empty for startup gating.
    Withheld,
    Empty,
    Failed,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartupReadinessStatus {
    Pending,
    Ready,
    Unavailable,
}

#[derive(Debug, Clone, Copy)]
enum ResultStore {
    Summary,
    Triage,
    SignalCandidate,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
struct HydratedStores {
    summary: bool,
    triage: bool,
    signal_candidate: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct StartupReadiness {
    pub checkpoint: StartupInputOutcome,
    pub prompt_metadata: StartupInputOutcome,
    pub prompt_contexts: StartupInputOutcome,
    pub result_stores: StartupInputOutcome,
    hydrated_stores: HydratedStores,
    pub initial_article_window: InitialArticleWindowOutcome,
}
impl StartupReadiness {
    fn record_store_hydrated(&mut self, store: ResultStore) {
        match store {
            ResultStore::Summary => self.hydrated_stores.summary = true,
            ResultStore::Triage => self.hydrated_stores.triage = true,
            ResultStore::SignalCandidate => self.hydrated_stores.signal_candidate = true,
        }
        if self.result_stores != StartupInputOutcome::Failed
            && self.hydrated_stores.summary
            && self.hydrated_stores.triage
            && self.hydrated_stores.signal_candidate
        {
            self.result_stores = StartupInputOutcome::Loaded;
        }
    }
    fn inputs(&self) -> [StartupInputOutcome; 4] {
        [
            self.checkpoint,
            self.prompt_metadata,
            self.prompt_contexts,
            self.result_stores,
        ]
    }

    /// Restoration tolerates failed inputs, but needs resolved articles to select from.
    pub fn settled_with_articles(&self) -> bool {
        !self.inputs().contains(&StartupInputOutcome::Pending)
            && self.initial_article_window == InitialArticleWindowOutcome::LoadedAndResolved
    }

    pub fn status(&self) -> StartupReadinessStatus {
        use InitialArticleWindowOutcome as W;
        use StartupInputOutcome as I;
        let inputs = self.inputs();
        if inputs.contains(&I::Failed) || self.initial_article_window == W::Failed {
            StartupReadinessStatus::Unavailable
        } else if inputs.contains(&I::Pending) || self.initial_article_window == W::Pending {
            StartupReadinessStatus::Pending
        } else {
            StartupReadinessStatus::Ready
        }
    }
}
impl AppState {
    pub fn runtime_state_notice(&self) -> Option<&str> {
        self.runtime_state_unavailable_notice()
            .or(self.runtime_state_notice.as_deref())
    }

    pub fn runtime_state_unavailable_notice(&self) -> Option<&str> {
        match &self.runtime_saving {
            super::RuntimeSaving::Withheld { notice } => Some(notice),
            super::RuntimeSaving::Enabled => None,
        }
    }

    pub(crate) fn runtime_state_actions_blocked(&self) -> bool {
        self.morning_archive.is_none() && self.runtime_state_unavailable_notice().is_some()
    }

    pub(crate) fn withhold_runtime_saving(
        &mut self,
        file: String,
        cause: crate::RuntimeStateFailure,
    ) {
        let cost = "Articles fetched now are kept on disk but are not added to the saved list; \
                    queued URLs and view settings are lost when you close.";
        let notice = match cause {
            crate::RuntimeStateFailure::Unreadable { reason } => format!(
                "Saved history could not be read: {file} ({reason}). This session does not save \
                 its history. {cost} The file was not changed. Restart the Harvester; if this \
                 repeats, check whether another program (backup, antivirus, editor) has the file open."
            ),
            crate::RuntimeStateFailure::RecoveryFailed { backup_error, .. } => format!(
                "Saved history is damaged and could not be backed up: {file} ({backup_error}). \
                 This session does not save its history, so the damaged file is not replaced. \
                 {cost} Free disk space or fix folder permissions, then restart the Harvester."
            ),
        };
        self.set_runtime_saving_withheld(notice);
        self.startup_inputs.initial_article_window = InitialArticleWindowOutcome::Withheld;
    }

    pub(crate) fn set_runtime_saving_withheld(&mut self, notice: String) {
        self.runtime_saving = super::RuntimeSaving::Withheld { notice };
        self.dirty = true;
    }

    pub fn startup_inputs(&self) -> &StartupReadiness {
        &self.startup_inputs
    }
    pub fn startup_readiness(&self) -> StartupReadinessStatus {
        self.startup_inputs.status()
    }
    pub fn startup_settled_with_articles(&self) -> bool {
        self.startup_inputs.settled_with_articles()
    }
    // Startup outcomes still arrive if a run has already frozen its configuration.
    // Record the reply itself, independently of whether that run applies its payload.
    pub(crate) fn record_startup_reply(&mut self, msg: &Msg) {
        use StartupInputOutcome as I;
        match msg {
            Msg::BriefingCheckpointLoaded { .. }
            | Msg::BriefingCheckpointMissing
            | Msg::BriefingCheckpointMalformed { .. }
            | Msg::BriefingCheckpointLoadFailed { .. }
                if self.morning_archive.is_none() =>
            {
                self.startup_inputs.checkpoint = I::Loaded;
            }
            Msg::PromptContextsLoaded { .. } => self.startup_inputs.prompt_contexts = I::Loaded,
            Msg::PromptContextsLoadFailed { .. } => self.startup_inputs.prompt_contexts = I::Failed,
            Msg::LlmMetadataLoaded {
                active_versions,
                effective_models,
            } => {
                let mut valid = true;
                for id in [
                    PromptId::ArticleTriage,
                    PromptId::ArticleSummary,
                    PromptId::ArticleSignalCandidate,
                ] {
                    let missing_version = !active_versions.contains_key(&id);
                    let missing_or_blank_model = effective_models
                        .get(&id)
                        .is_none_or(|model| model.trim().is_empty());
                    if missing_version || missing_or_blank_model {
                        valid = false;
                        engine_warn!(
                            "[startup-readiness] invalid prompt metadata prompt_id={} missing_version={} missing_or_blank_model={}",
                            id,
                            missing_version,
                            missing_or_blank_model
                        );
                    }
                }
                self.startup_inputs.prompt_metadata = if valid { I::Loaded } else { I::Failed };
            }
            Msg::SummaryCacheHydrated { .. } => self
                .startup_inputs
                .record_store_hydrated(ResultStore::Summary),
            Msg::TriageCacheHydrated { .. } => self
                .startup_inputs
                .record_store_hydrated(ResultStore::Triage),
            Msg::SignalCandidateCacheLoaded { .. } => self
                .startup_inputs
                .record_store_hydrated(ResultStore::SignalCandidate),
            Msg::ResultStoreUnavailable { .. }
                if self.startup_inputs.result_stores == I::Pending =>
            {
                // This message also reports later writes; only hydration sets readiness.
                self.startup_inputs.result_stores = I::Failed;
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{update, Effect};

    const UNREADABLE:&str="Saved history could not be read: .harvester_state.ron (locked). This session does not save its history. Articles fetched now are kept on disk but are not added to the saved list; queued URLs and view settings are lost when you close. The file was not changed. Restart the Harvester; if this repeats, check whether another program (backup, antivirus, editor) has the file open.";
    const DAMAGED:&str="Saved history is damaged and could not be backed up: .harvester_state.ron (disk full). This session does not save its history, so the damaged file is not replaced. Articles fetched now are kept on disk but are not added to the saved list; queued URLs and view settings are lost when you close. Free disk space or fix folder permissions, then restart the Harvester.";

    fn unavailable(damaged: bool) -> (AppState, Vec<Effect>) {
        let (state, _) = update(AppState::new(), Msg::StartupHydrationRequested);
        let cause = if damaged {
            crate::RuntimeStateFailure::RecoveryFailed {
                parse_error: "broken".into(),
                backup_error: "disk full".into(),
            }
        } else {
            crate::RuntimeStateFailure::Unreadable {
                reason: "locked".into(),
            }
        };
        update(
            state,
            Msg::RuntimeStateUnavailable {
                file: ".harvester_state.ron".into(),
                cause,
            },
        )
    }

    const DISABLED: &str = "Run, Resume, Add URLs and Archive are off, because without the saved list the Harvester could fetch articles again.";

    #[test]
    fn no_save_session_refuses_run_resume_add_urls_and_archive() {
        use crate::PipelineRunScope::{Full, Resume};

        let (state, _) = unavailable(false);
        let (state, _) = update(state, Msg::InputChanged("https://example.com/new".into()));
        let view = state.view();
        assert_eq!(view.job_count, 0);
        assert!(view.desktop_job_list.rows.is_empty());
        assert_eq!(state.archive_corpus().count(), 0);
        assert_eq!(state.pre_triage().window_articles().count(), 0);

        // A submit with an otherwise valid request ID and pinned selection must
        // also be refused if the dialog was opened before saving was withheld.
        let (mut dialog_state, _) = update(AppState::new(), Msg::ArchiveClicked);
        assert!(dialog_state.pinned_archive_corpus().is_some());
        let request_id = dialog_state.archive_request_id();
        dialog_state.runtime_saving = state.runtime_saving.clone();

        for (intent, base) in [
            (Msg::PipelineRunRequested { scope: Full }, state.clone()),
            (Msg::PipelineRunRequested { scope: Resume }, state.clone()),
            (Msg::UrlsSubmitted, state.clone()),
            (Msg::ArchiveClicked, state),
            (
                Msg::ArchiveDialogSubmitted {
                    request_id,
                    basename: "archive.md".into(),
                    set_checkpoint: true,
                    submitted_at: chrono::Utc::now(),
                    use_summaries: false,
                    use_signal_candidates: false,
                },
                dialog_state,
            ),
        ] {
            let (after, effects) = update(base, intent);
            assert!(
                !effects
                    .iter()
                    .any(|effect| matches!(effect, Effect::PollAllSources)),
                "no-save session started a fetch"
            );
            assert!(effects.is_empty(), "no-save intent emitted {effects:?}");
            assert!(after.pending_intake_urls().is_empty());
        }
        assert!(!view.run_enabled);
        assert!(!view.resume_enabled);
        assert!(!view.archive_enabled);
        assert_eq!(view.resume_disabled_reason.as_deref(), Some(DISABLED));
        assert!(!view.add_urls_enabled);
        assert_eq!(view.run_disabled_reason.as_deref(), Some(DISABLED));
        assert_eq!(view.archive_disabled_reason.as_deref(), Some(DISABLED));
        assert_eq!(
            view.runtime_state_unavailable_message,
            Some(format!("{UNREADABLE} {DISABLED}"))
        );
    }

    #[test]
    fn reappeared_state_refusal_switches_to_no_save_session() {
        let run = Msg::PipelineRunRequested {
            scope: crate::PipelineRunScope::Full,
        };
        let (state, _) = update(
            AppState::new(),
            Msg::InputChanged("https://example.com/new".into()),
        );
        let (state, _) = update(
            state,
            Msg::RuntimeStateNotice {
                message: "History migration refused. Each save retries.".into(),
            },
        );
        let view = state.view();
        assert!(view.run_enabled);
        assert!(view.archive_enabled);
        assert!(view.add_urls_enabled);
        assert!(view.runtime_state_unavailable_message.is_none());
        let (running, effects) = update(state.clone(), run.clone());
        assert!(effects.contains(&Effect::PollAllSources));
        assert!(update(state.clone(), Msg::UrlsSubmitted)
            .1
            .iter()
            .any(|effect| matches!(effect, Effect::EnqueueUrl { .. })));
        assert!(update(state.clone(), Msg::ArchiveClicked)
            .1
            .iter()
            .any(|effect| matches!(effect, Effect::OpenArchiveDialog { .. })));

        let notice =
            ".harvester_state.ron appeared after startup. Restart the Harvester to load it.";
        let refusal = Msg::RuntimeStateReappeared {
            message: notice.into(),
        };
        let run_progress = running.run_progress().unwrap().run_id;
        let (running, effects) = update(running, refusal.clone());
        assert!(effects.is_empty());
        assert_eq!(running.view().run_state, crate::RunState::Active);
        assert_eq!(running.run_progress().unwrap().run_id, run_progress);

        let startup_window = state.startup_inputs.initial_article_window;
        let (state, effects) = update(state, refusal);
        assert!(effects.is_empty());
        assert_eq!(state.startup_inputs.initial_article_window, startup_window);
        for intent in [run, Msg::UrlsSubmitted, Msg::ArchiveClicked] {
            let (_, effects) = update(state.clone(), intent);
            assert!(effects.is_empty(), "reappeared state allowed {effects:?}");
        }
        let view = state.view();
        assert!(!view.run_enabled);
        assert!(!view.resume_enabled);
        assert!(!view.archive_enabled);
        assert_eq!(view.resume_disabled_reason.as_deref(), Some(DISABLED));
        assert!(!view.add_urls_enabled);
        assert_eq!(view.run_disabled_reason.as_deref(), Some(DISABLED));
        assert_eq!(view.archive_disabled_reason.as_deref(), Some(DISABLED));
        assert_eq!(state.runtime_state_notice(), Some(notice));
        assert_eq!(
            view.runtime_state_unavailable_message,
            Some(format!("{notice} {DISABLED}"))
        );
    }

    #[test]
    fn runtime_state_unavailable_sets_notice() {
        for (damaged, expected) in [(false, UNREADABLE), (true, DAMAGED)] {
            let (state, _) = unavailable(damaged);
            assert_eq!(state.runtime_state_notice(), Some(expected));
            assert_eq!(
                state.view().runtime_state_unavailable_message,
                Some(format!("{expected} {DISABLED}")),
                "missing runtime state notice"
            );
        }
    }

    #[test]
    fn runtime_state_withheld_notice_outranks_checkpoint_status() {
        let (mut normal, _) = update(
            AppState::new(),
            Msg::RuntimeStateNotice {
                message: "backup".into(),
            },
        );
        normal.set_briefing_checkpoint_notice("lasting".into());
        normal.set_briefing_checkpoint_status_message(Some("transient".into()));
        assert_eq!(
            normal.view().checkpoint_status_message.as_deref(),
            Some("transient")
        );
        normal.set_briefing_checkpoint_status_message(None);
        assert_eq!(
            normal.view().checkpoint_status_message.as_deref(),
            Some("lasting")
        );
        let (mut state, _) = unavailable(false);
        state.set_briefing_checkpoint_notice("lasting".into());
        state.set_briefing_checkpoint_status_message(Some("transient".into()));
        for (status, expected) in [(Some("transient"), "transient"), (None, "lasting")] {
            state.set_briefing_checkpoint_status_message(status.map(str::to_owned));
            let view = state.view();
            assert_eq!(view.checkpoint_status_message.as_deref(), Some(expected));
            assert_eq!(
                view.runtime_state_unavailable_message,
                Some(format!("{UNREADABLE} {DISABLED}")),
                "checkpoint status hid the no-save notice"
            );
        }
    }

    #[test]
    fn unavailable_start_reduces_no_restore_and_no_recovery_persist() {
        let (mut state, effects) = unavailable(false);
        assert!(
            !effects
                .iter()
                .any(|e| matches!(e, Effect::PersistRuntimeState { .. })),
            "unavailable history requested recovery persistence"
        );
        assert!(!state.fetch_time_recovery_done);
        assert!(state.take_pre_triage_refresh_evaluation_request().is_none());
    }

    #[test]
    fn withheld_article_window_counts_as_settled_for_readiness() {
        let (state, _) = unavailable(false);
        let mut inputs = state.startup_inputs().clone();
        assert_eq!(
            inputs.initial_article_window,
            InitialArticleWindowOutcome::Withheld,
            "missing withheld window outcome"
        );
        inputs.checkpoint = StartupInputOutcome::Loaded;
        inputs.prompt_metadata = StartupInputOutcome::Loaded;
        inputs.prompt_contexts = StartupInputOutcome::Loaded;
        inputs.result_stores = StartupInputOutcome::Loaded;
        assert_eq!(inputs.status(), StartupReadinessStatus::Ready);
        assert!(!inputs.settled_with_articles());
    }
}
