//! One spelling for signal keys that name the same event.

pub fn canonical_signal_key(signal_key: &str) -> String {
    let tokens: Vec<&str> = signal_key
        .split('-')
        .filter(|token| !token.is_empty())
        .collect();

    if let Some(actor) = primary_actor_token(&tokens) {
        if is_model_access_restriction_event(&tokens) {
            return format!("{actor}-frontier-model-access-restriction");
        }
    }

    signal_key.to_string()
}

fn primary_actor_token<'a>(tokens: &'a [&str]) -> Option<&'a str> {
    tokens
        .iter()
        .copied()
        .find(|token| !crate::signal_key_merge::is_actor_noise_token(token))
}

fn is_model_access_restriction_event(tokens: &[&str]) -> bool {
    let has_model_scope = tokens.iter().any(|token| {
        matches!(
            *token,
            "claude" | "fable" | "frontier" | "model" | "models" | "mythos" | "opus"
        )
    });
    let has_access_restriction = tokens.iter().any(|token| {
        matches!(
            *token,
            "access"
                | "bar"
                | "barred"
                | "bars"
                | "block"
                | "blocked"
                | "blocks"
                | "disable"
                | "disabled"
                | "disables"
                | "restrict"
                | "restricted"
                | "restriction"
                | "shutdown"
                | "suspend"
                | "suspended"
                | "suspends"
                | "suspension"
        )
    });
    let has_strong_access_action = tokens.iter().any(|token| {
        matches!(
            *token,
            "bar"
                | "barred"
                | "bars"
                | "block"
                | "blocked"
                | "blocks"
                | "disable"
                | "disabled"
                | "disables"
                | "restrict"
                | "restricted"
                | "restriction"
                | "shutdown"
                | "suspend"
                | "suspended"
                | "suspends"
                | "suspension"
        )
    });
    let has_policy_scope = tokens.iter().any(|token| {
        matches!(
            *token,
            "control"
                | "controls"
                | "directive"
                | "export"
                | "foreign"
                | "foreigners"
                | "government"
                | "license"
                | "licensing"
                | "national"
                | "nationals"
                | "order"
                | "ordered"
                | "orders"
                | "regulation"
                | "regulatory"
                | "security"
                | "users"
        )
    });
    let has_export_controls = tokens.iter().any(|token| matches!(*token, "export"))
        && tokens
            .iter()
            .any(|token| matches!(*token, "control" | "controls"));

    has_model_scope
        && (has_policy_scope || has_strong_access_action)
        && (has_access_restriction || has_export_controls)
}
