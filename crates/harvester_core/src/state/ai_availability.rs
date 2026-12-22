use super::{AiAvailability, AiUnavailableReason, AppState};
use harvester_engine::llm::prompt::PromptId;

pub(crate) const WORKER_STOPPED: &str =
    "AI features unavailable: the AI worker stopped unexpectedly. Restart the Harvester.";

impl AppState {
    pub(crate) fn worker_stopped(&self) -> bool {
        self.ai_unavailable_reason() == Some(AiUnavailableReason::ModelWorkerStopped)
    }

    pub fn result_store_failure(&self) -> Option<&str> {
        self.result_store_failure.as_deref()
    }

    pub(crate) fn refuse_result_store(&mut self, reason: String) {
        self.result_store_failure = Some(match self.result_store_failure.take() {
            Some(previous) if !previous.contains(&reason) => format!("{previous}; {reason}"),
            Some(previous) => previous,
            _ => reason,
        });
        if !self.worker_stopped() {
            self.ai_availability = AiAvailability::Unavailable {
                reason: AiUnavailableReason::ResultStoreUnavailable,
            };
        }
        self.llm_quota.ai_available = false;
        self.mark_dirty();
    }

    pub fn ai_availability(&self) -> &AiAvailability {
        &self.ai_availability
    }

    pub fn triage_ai_available(&self) -> bool {
        self.result_store_failure.is_none()
            && matches!(self.ai_availability, AiAvailability::Available)
    }

    pub fn briefing_ai_available(&self) -> bool {
        self.result_store_failure.is_none()
            && matches!(self.ai_availability, AiAvailability::Available)
    }

    pub(crate) fn set_ai_availability(&mut self, availability: AiAvailability) {
        if self.worker_stopped()
            || (self.result_store_failure.is_some()
                && !matches!(
                    availability,
                    AiAvailability::Unavailable {
                        reason: AiUnavailableReason::ModelWorkerStopped
                    }
                ))
        {
            return;
        }
        self.llm_quota.ai_available = self.result_store_failure.is_none()
            && matches!(availability, AiAvailability::Available);
        self.ai_availability = availability;
    }

    pub(crate) fn reconcile_ai_availability_from_metadata(&mut self) {
        if self.result_store_failure.is_some() {
            self.llm_quota.ai_available = false;
            return;
        }
        let triage_model_available = self.effective_models.contains_key(&PromptId::ArticleTriage);
        match (&self.ai_availability, triage_model_available) {
            (
                AiAvailability::Unavailable {
                    reason:
                        AiUnavailableReason::MissingApiKey | AiUnavailableReason::ModelWorkerStopped,
                },
                _,
            ) => {}
            (_, true) => {
                self.ai_availability = AiAvailability::Available;
                self.llm_quota.ai_available = true;
            }
            (_, false) => {
                self.ai_availability = AiAvailability::Unavailable {
                    reason: AiUnavailableReason::NoTriageModel,
                };
                self.llm_quota.ai_available = false;
            }
        }
    }

    pub(super) fn ai_unavailable_reason(&self) -> Option<AiUnavailableReason> {
        match self.ai_availability {
            AiAvailability::Available => None,
            AiAvailability::Unavailable { reason } => Some(reason),
        }
    }

    pub(super) fn ai_unavailable_message(&self) -> Option<String> {
        let reason = match self.ai_unavailable_reason()? {
            AiUnavailableReason::ResultStoreUnavailable => {
                if let Some(reason) = self.result_store_failure() {
                    return Some(format!("AI features unavailable: saved results could not be opened: {reason}. Restore the file from backup or move it aside, then restart."));
                }
                "saved results store unavailable"
            }
            AiUnavailableReason::MissingApiKey => "OpenAI key is unavailable (Harvester/OpenAI)",
            AiUnavailableReason::NoTriageModel => "no triage model is available",
            AiUnavailableReason::ModelWorkerStopped => return Some(WORKER_STOPPED.into()),
        };
        Some(format!("AI features unavailable: {reason}"))
    }
}
