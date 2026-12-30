//! How often and how long the worker retries a provider call.

use std::time::Duration;

use engine_logging::engine_warn;

use super::LlmConfig;
use crate::llm::types::{LlmError, LlmRequest, LlmResponse};

pub const MAX_RATE_LIMIT_RETRIES: u32 = 3;

const MAX_ATTEMPTS: u32 = 2; // 1 initial + 1 retry

/// Worker retry delays; injectable without changing either retry budget.
#[derive(Clone, Debug)]
pub struct LlmRetryDelays {
    pub transient: Duration,
    pub rate_limit_backoff: [Duration; 3],
    pub rate_limit_max: Duration,
}

impl Default for LlmRetryDelays {
    fn default() -> Self {
        Self {
            transient: Duration::from_secs(2),
            rate_limit_backoff: [2, 4, 8].map(Duration::from_secs),
            rate_limit_max: Duration::from_secs(20),
        }
    }
}

impl LlmRetryDelays {
    fn rate_limit_wait(&self, retry: usize, retry_after_secs: Option<u64>) -> Duration {
        match retry_after_secs {
            Some(secs) => Duration::from_secs(secs).min(self.rate_limit_max),
            None => self.rate_limit_backoff[retry]
                .mul_f64(0.75 + fastrand::f64() * 0.5)
                .min(self.rate_limit_max),
        }
    }
}

/// The provider's final answer and how many tries it took.
pub(super) struct ProviderOutcome {
    pub(super) result: Result<LlmResponse, LlmError>,
    pub(super) transient_attempt: u32,
    pub(super) rate_limit_retries: u32,
}

/// Asks the provider, retrying temporary failures and rate limits within their separate budgets.
pub(super) async fn complete_with_retries(
    config: &LlmConfig,
    request_id: u64,
    request: &LlmRequest,
) -> ProviderOutcome {
    let mut transient_attempt = 1u32;
    let mut rate_limit_retries = 0u32;
    let result = loop {
        // Transient retries retain their independent, per-request allowance.
        let result = loop {
            match config.provider.complete(request).await {
                Err(e) if e.is_retryable() && transient_attempt < MAX_ATTEMPTS => {
                    engine_warn!(
                        "[llm-retry] request_id={} attempt={} error={}",
                        request_id,
                        transient_attempt,
                        e
                    );
                    tokio::time::sleep(config.retry_delays.transient).await;
                    transient_attempt += 1;
                }
                result => break result,
            }
        };
        match result {
            Err(LlmError::RateLimited { retry_after_secs })
                if rate_limit_retries < MAX_RATE_LIMIT_RETRIES =>
            {
                let wait = config
                    .retry_delays
                    .rate_limit_wait(rate_limit_retries as usize, retry_after_secs);
                rate_limit_retries += 1;
                engine_warn!(
                    "[llm-retry] request_id={} reason=rate_limited attempt={} wait_ms={}",
                    request_id,
                    rate_limit_retries,
                    wait.as_millis()
                );
                // The request owns its permit through the wait, including during Stop drain.
                tokio::time::sleep(wait).await;
            }
            result => break result,
        }
    };
    ProviderOutcome {
        result,
        transient_attempt,
        rate_limit_retries,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rate_limit_delays_use_capped_hints_and_jittered_backoff() {
        let delays = LlmRetryDelays::default();
        for retry in 0..3 {
            assert_eq!(
                delays.rate_limit_wait(retry, Some(999)),
                Duration::from_secs(20)
            );
            assert_eq!(
                delays.rate_limit_wait(retry, Some(3)),
                Duration::from_secs(3)
            );
            assert_eq!(delays.rate_limit_wait(retry, Some(0)), Duration::ZERO);
            let base = Duration::from_secs([2, 4, 8][retry]);
            for _ in 0..100 {
                let wait = delays.rate_limit_wait(retry, None);
                assert!(wait >= base.mul_f64(0.75) && wait <= base.mul_f64(1.25));
            }
        }
    }
}
