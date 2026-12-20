use crate::types::FailureKind;
use serde::{Deserialize, Serialize};

/// First metered limit exceeded by completed calls in this run.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum RunBudgetExceeded {
    InputTokens,
    OutputTokens,
    Cost,
}

impl From<RunBudgetExceeded> for FailureKind {
    fn from(limit: RunBudgetExceeded) -> Self {
        let description = match limit {
            RunBudgetExceeded::InputTokens => "too many LLM input tokens this run",
            RunBudgetExceeded::OutputTokens => "too many LLM output tokens this run",
            RunBudgetExceeded::Cost => "LLM cost limit exceeded this run",
        };
        Self::QuotaExceeded {
            description: description.into(),
        }
    }
}

/// Per-run caps for LLM usage. The host resets usage when a pipeline run starts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LlmQuotas {
    pub max_calls_per_run: Option<u32>,
    pub max_input_tokens_per_run: Option<u64>,
    pub max_output_tokens_per_run: Option<u64>,
    pub max_cost_microdollars_per_run: Option<u64>,
}

impl Default for LlmQuotas {
    fn default() -> Self {
        Self {
            max_calls_per_run: Some(1_000),
            max_input_tokens_per_run: Some(2_000_000),
            max_output_tokens_per_run: Some(500_000),
            max_cost_microdollars_per_run: Some(5_000_000),
        }
    }
}

/// Tracks cumulative LLM usage since the last run reset.
pub struct LlmQuotaTracker {
    quotas: LlmQuotas,
    pub(super) reset_generation: u64,
    budget_exceeded: Option<RunBudgetExceeded>,
    total_calls: u64,
    total_input_tokens: u64,
    total_output_tokens: u64,
    total_cost_microdollars: u64,
}

impl LlmQuotaTracker {
    pub fn new(quotas: LlmQuotas) -> Self {
        Self {
            quotas,
            reset_generation: 0,
            budget_exceeded: None,
            total_calls: 0,
            total_input_tokens: 0,
            total_output_tokens: 0,
            total_cost_microdollars: 0,
        }
    }

    /// Start a new run's allowance. Calls still in flight from the previous
    /// run record their usage against the new run.
    pub fn reset_usage(&mut self) {
        self.reset_generation += 1;
        self.budget_exceeded = None;
        self.total_calls = 0;
        self.total_input_tokens = 0;
        self.total_output_tokens = 0;
        self.total_cost_microdollars = 0;
    }

    /// Pre-call reservation: atomically check and reserve a call slot.
    /// Returns `Ok(())` if the call is allowed and increments the call counter.
    /// Returns `Err` if the call count is exhausted or a metered limit was crossed.
    pub fn reserve_call(&mut self) -> Result<(), FailureKind> {
        if let Some(limit) = self.budget_exceeded {
            return Err(limit.into());
        }
        if let Some(max_calls) = self.quotas.max_calls_per_run {
            if self.total_calls >= max_calls as u64 {
                return Err(FailureKind::QuotaExceeded {
                    description: "too many LLM calls this run".into(),
                });
            }
        }
        self.total_calls = self.total_calls.saturating_add(1);
        Ok(())
    }

    /// Release a previously reserved call slot. Used when a call fails after pre-reservation.
    pub fn release_call(&mut self) {
        self.total_calls = self.total_calls.saturating_sub(1);
    }

    /// Charge every completed response. An error stops future reservations only.
    pub fn record_call_usage(
        &mut self,
        input_tokens: u64,
        output_tokens: u64,
        cost_microdollars: u64,
    ) -> Result<(), FailureKind> {
        self.total_input_tokens = self.total_input_tokens.saturating_add(input_tokens);
        self.total_output_tokens = self.total_output_tokens.saturating_add(output_tokens);
        self.total_cost_microdollars = self
            .total_cost_microdollars
            .saturating_add(cost_microdollars);
        self.budget_exceeded = self.exceeded_by(
            self.total_input_tokens,
            self.total_output_tokens,
            self.total_cost_microdollars,
        );
        self.budget_exceeded
            .map_or(Ok(()), |limit| Err(limit.into()))
    }

    pub(super) fn budget_exceeded(&self) -> Option<RunBudgetExceeded> {
        self.budget_exceeded
    }

    fn exceeded_by(&self, input: u64, output: u64, cost: u64) -> Option<RunBudgetExceeded> {
        if self.budget_exceeded.is_some() {
            return self.budget_exceeded;
        }
        if self
            .quotas
            .max_input_tokens_per_run
            .is_some_and(|max| input > max)
        {
            Some(RunBudgetExceeded::InputTokens)
        } else if self
            .quotas
            .max_output_tokens_per_run
            .is_some_and(|max| output > max)
        {
            Some(RunBudgetExceeded::OutputTokens)
        } else if self
            .quotas
            .max_cost_microdollars_per_run
            .is_some_and(|max| cost > max)
        {
            Some(RunBudgetExceeded::Cost)
        } else {
            None
        }
    }

    /// Legacy combined check (without reservation). Useful for testing and inspection.
    pub fn check_call(
        &self,
        input_tokens: u64,
        output_tokens: u64,
        cost_microdollars: u64,
    ) -> Result<(), FailureKind> {
        if let Some(max_calls) = self.quotas.max_calls_per_run {
            if self.total_calls >= max_calls as u64 {
                return Err(FailureKind::QuotaExceeded {
                    description: "too many LLM calls this run".into(),
                });
            }
        }
        self.exceeded_by(
            self.total_input_tokens.saturating_add(input_tokens),
            self.total_output_tokens.saturating_add(output_tokens),
            self.total_cost_microdollars
                .saturating_add(cost_microdollars),
        )
        .map_or(Ok(()), |limit| Err(limit.into()))
    }

    pub fn record_call(&mut self, input_tokens: u64, output_tokens: u64, cost_microdollars: u64) {
        self.total_calls = self.total_calls.saturating_add(1);
        let _ = self.record_call_usage(input_tokens, output_tokens, cost_microdollars);
    }

    pub fn totals(&self) -> LlmUsageTotals {
        LlmUsageTotals {
            calls: self.total_calls,
            input_tokens: self.total_input_tokens,
            output_tokens: self.total_output_tokens,
            cost_microdollars: self.total_cost_microdollars,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LlmUsageTotals {
    pub calls: u64,
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub cost_microdollars: u64,
}
