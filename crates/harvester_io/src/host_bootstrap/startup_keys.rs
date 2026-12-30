//! The keys read at startup, and what the host can do with or without them.

use engine_logging::{engine_info, engine_warn};
use harvester_core::AiAvailability;

use crate::credentials::{
    ApiKey, CredentialEntry, KeyReadOutcome, StoredKeyAccess, StoredKeyReads,
    STORED_KEYS_NOT_REQUESTED,
};

#[derive(Debug)]
pub struct HostAiEnvironment {
    pub api_key: Option<ApiKey>,
    pub availability: AiAvailability,
}

/// Startup keys passed by the host to its effect runner.
pub struct HostKeys {
    pub openai: KeyReadOutcome,
    pub brave: Option<ApiKey>,
}

impl From<StoredKeyReads> for HostKeys {
    fn from(reads: StoredKeyReads) -> Self {
        if let Some(reason) = reads.brave.failure_text() {
            engine_warn!("{reason}");
        }
        Self {
            openai: reads.openai,
            brave: match reads.brave {
                KeyReadOutcome::Found { key, .. } => Some(key),
                _ => None,
            },
        }
    }
}

/// Runs the host's credential reader only when main supplied a launch proof.
pub fn read_startup_key_outcomes(
    access: Option<&StoredKeyAccess>,
    reader: impl FnOnce(&StoredKeyAccess) -> StoredKeyReads,
) -> StoredKeyReads {
    match access {
        Some(proof) => reader(proof),
        None => {
            engine_info!("[credentials] stored keys not requested");
            StoredKeyReads {
                openai: KeyReadOutcome::NotRequested,
                brave: KeyReadOutcome::NotRequested,
            }
        }
    }
}

/// Resolve model availability and report the credential failure in the host log.
pub fn host_ai_environment_from_key(
    outcome: KeyReadOutcome,
    disabled_warning: &'static str,
) -> HostAiEnvironment {
    let entry = CredentialEntry::OpenAi.target_name();
    match outcome {
        KeyReadOutcome::Found { key, .. } => {
            return HostAiEnvironment {
                api_key: Some(key),
                availability: AiAvailability::Available,
            };
        }
        KeyReadOutcome::NotRequested => {
            engine_warn!("stored keys {STORED_KEYS_NOT_REQUESTED}; AI features disabled");
        }
        KeyReadOutcome::NotFound => {
            engine_warn!(
                "OpenAI key not found in Credential Manager ({entry}); {disabled_warning}"
            );
        }
        KeyReadOutcome::Empty => {
            engine_warn!("OpenAI key is empty in Credential Manager ({entry}); {disabled_warning}");
        }
        KeyReadOutcome::Unreadable { .. } => {
            if let Some(reason) = outcome.failure_text() {
                engine_warn!("{reason}; {disabled_warning}");
            }
        }
    }
    HostAiEnvironment {
        api_key: None,
        availability: AiAvailability::Unavailable {
            reason: harvester_core::AiUnavailableReason::MissingApiKey,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use harvester_core::AppState;

    use super::super::hydration::prepare_desktop_startup_state;
    use super::super::runner_build::DEFAULT_LLM_MAX_CONCURRENT_REQUESTS;
    use crate::RuntimePaths;

    #[test]
    fn desktop_bootstrap_marks_missing_and_blank_keys_unavailable() {
        use crate::credentials::{ApiKey, CredentialEntry, KeyEncoding, KeyReadOutcome};
        for (outcome, warning) in [
            (
                KeyReadOutcome::NotFound,
                "OpenAI key not found in Credential Manager (Harvester/OpenAI)",
            ),
            (
                KeyReadOutcome::Empty,
                "OpenAI key is empty in Credential Manager (Harvester/OpenAI)",
            ),
            (
                KeyReadOutcome::Unreadable {
                    entry: CredentialEntry::OpenAi,
                },
                "Credential Manager entry Harvester/OpenAI could not be read",
            ),
        ] {
            let (environment, logs) = crate::test_logs::capture(|| {
                host_ai_environment_from_key(outcome, "LLM features disabled")
            });
            assert_eq!(logs.len(), 1);
            assert!(logs[0].contains(warning), "{logs:?}");
            assert!(logs[0].contains("LLM features disabled"), "{logs:?}");
            assert!(environment.api_key.is_none());
            assert_eq!(
                environment.availability,
                AiAvailability::Unavailable {
                    reason: harvester_core::AiUnavailableReason::MissingApiKey,
                }
            );

            let temp = tempfile::tempdir().expect("tempdir");
            let paths = RuntimePaths::with_defaults(temp.path().to_path_buf());
            let (state, _) = prepare_desktop_startup_state(
                AppState::new(),
                &paths,
                paths.read_startup(),
                DEFAULT_LLM_MAX_CONCURRENT_REQUESTS,
                Some(environment.availability),
                None,
            );
            assert_eq!(
                state.ai_availability(),
                &AiAvailability::Unavailable {
                    reason: harvester_core::AiUnavailableReason::MissingApiKey,
                }
            );
        }

        let key = KeyReadOutcome::Found {
            key: ApiKey::from_trusted("test-key".into()),
            chars: 8,
            encoding: KeyEncoding::Utf8,
        };
        let (available, logs) = crate::test_logs::capture(|| {
            host_ai_environment_from_key(key, "LLM features disabled")
        });
        assert!(logs.is_empty());
        assert!(available.api_key.is_some());
        assert_eq!(available.availability, AiAvailability::Available);
    }
}
