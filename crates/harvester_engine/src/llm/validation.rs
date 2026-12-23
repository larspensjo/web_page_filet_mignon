use std::convert::TryFrom;

use serde_json::{Map, Value};
use thiserror::Error;

use crate::llm::dto::{
    ArticleSummary, Confidence, SignalCandidateResult, SourceTier, SummaryEntities, TriagePriority,
    TriageResult,
};
use crate::text_safety::truncate_to_char_boundary;

const MAX_CATEGORY_LEN: usize = 120;
const MAX_RATIONALE_LEN: usize = 1024;
const MAX_TAGS: usize = 12;
const MAX_TAG_LEN: usize = 64;
const MAX_TITLE_LEN: usize = 200;
const MAX_RESPONSE_SUMMARY_CHARS: usize = 1200;
const MAX_KEY_POINTS: usize = 8;
const MAX_KEY_POINT_LEN: usize = 256;
const MIN_SIGNAL_KEY_LEN: usize = 8;
const MAX_SIGNAL_KEY_LEN: usize = 80;
const MIN_SIGNAL_THEMES: usize = 1;
const MAX_SIGNAL_THEMES: usize = 6;
const MAX_SIGNAL_THEME_LEN: usize = 32;
const MIN_DRAFT_GIST_LEN: usize = 40;
const MAX_DRAFT_GIST_LEN: usize = 280;
const MAX_SIGNAL_REASONING_LEN: usize = 400;

const FIELD_CATEGORY: &str = "category";
const FIELD_PRIORITY: &str = "priority";
const FIELD_TAGS: &str = "tags";
const FIELD_RATIONALE: &str = "rationale";
const FIELD_TITLE: &str = "title";
const FIELD_SUMMARY: &str = "summary";
const FIELD_KEY_POINTS: &str = "key_points";
const FIELD_ENTITIES: &str = "entities";
const FIELD_ENTITIES_COMPANIES: &str = "companies";
const FIELD_ENTITIES_TECHNOLOGIES: &str = "technologies";
const FIELD_ENTITIES_PRODUCTS: &str = "products";
const FIELD_SIGNAL_SCORE: &str = "signal_score";
const FIELD_SIGNAL_KEY: &str = "signal_key";
const FIELD_THEMES: &str = "themes";
const FIELD_DRAFT_GIST: &str = "draft_gist";
const FIELD_SOURCE_TIER: &str = "source_tier";
const FIELD_CONFIDENCE: &str = "confidence";
const FIELD_SIGNAL_REASONING: &str = "reasoning";
const MAX_ENTITY_ITEMS: usize = 15;
const MAX_ENTITY_INPUT_ITEMS: usize = 100;
const MAX_ENTITY_ITEM_LEN: usize = 100;

/// Errors produced while validating parsed LLM output.
#[derive(Debug, PartialEq, Eq, Error)]
pub enum ValidationError {
    #[error("invalid JSON: {0}")]
    InvalidJson(String),
    #[error("schema violation: {0}")]
    SchemaViolation(String),
    #[error("value out of range: {0}")]
    ValueOutOfRange(&'static str),
    #[error("missing field: {0}")]
    MissingField(&'static str),
    #[error("field too long: {field} (actual_chars={actual_chars}, max_chars={max_chars})")]
    FieldTooLong {
        field: &'static str,
        max_chars: usize,
        actual_chars: usize,
    },
}

pub fn validate_triage(content: &str) -> Result<TriageResult, ValidationError> {
    let document = parse_document(content)?;
    let category = require_string(&document, FIELD_CATEGORY)?;
    ensure_max_length(category, MAX_CATEGORY_LEN, FIELD_CATEGORY)?;

    let priority_value = require_u64(&document, FIELD_PRIORITY)?;
    ensure_in_range(priority_value, FIELD_PRIORITY)?;
    let priority = TriagePriority::new(
        u8::try_from(priority_value)
            .map_err(|_| ValidationError::ValueOutOfRange(FIELD_PRIORITY))?,
    )
    .ok_or(ValidationError::ValueOutOfRange(FIELD_PRIORITY))?;

    let tags_array = require_array(&document, FIELD_TAGS)?;
    ensure_max_items(tags_array.len(), MAX_TAGS, FIELD_TAGS)?;
    let tags = tags_array
        .iter()
        .map(|value| {
            let tag = value.as_str().ok_or_else(|| {
                ValidationError::SchemaViolation("each tag must be a string".into())
            })?;
            ensure_max_length(tag, MAX_TAG_LEN, FIELD_TAGS)?;
            Ok(tag.to_string())
        })
        .collect::<Result<Vec<_>, ValidationError>>()?;

    let rationale = require_string(&document, FIELD_RATIONALE)?;
    ensure_max_length(rationale, MAX_RATIONALE_LEN, FIELD_RATIONALE)?;

    Ok(TriageResult {
        category: category.to_string(),
        priority,
        tags,
        rationale: rationale.to_string(),
    })
}

/// Trivial flaws that were dropped from a summary instead of failing it.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(crate) struct SummaryRepairs {
    pub(crate) empty_entity_names: usize,
    pub(crate) extra_key_points: usize,
}

impl SummaryRepairs {
    pub(crate) fn any(self) -> bool {
        self != Self::default()
    }
}

pub fn validate_summary(content: &str) -> Result<ArticleSummary, ValidationError> {
    validate_summary_with_repairs(content).map(|(summary, _)| summary)
}

/// Validates a summary and reports what was dropped to keep it: empty entity
/// names, and key points beyond the first `MAX_KEY_POINTS`.
pub(crate) fn validate_summary_with_repairs(
    content: &str,
) -> Result<(ArticleSummary, SummaryRepairs), ValidationError> {
    let mut repairs = SummaryRepairs::default();
    let document = parse_document(content)?;
    let title = require_string(&document, FIELD_TITLE)?;
    ensure_max_length(title, MAX_TITLE_LEN, FIELD_TITLE)?;

    let summary = require_string(&document, FIELD_SUMMARY)?;
    let summary = truncate_prose_field(summary, MAX_RESPONSE_SUMMARY_CHARS);

    let key_points_array = require_array(&document, FIELD_KEY_POINTS)?;
    // Every item is type-checked, also those beyond the limit.
    let mut key_points = key_points_array
        .iter()
        .map(|value| {
            let point = value.as_str().ok_or_else(|| {
                ValidationError::SchemaViolation("key point must be a string".into())
            })?;
            Ok(truncate_to_char_boundary(point, MAX_KEY_POINT_LEN).to_string())
        })
        .collect::<Result<Vec<_>, ValidationError>>()?;
    repairs.extra_key_points = key_points.len().saturating_sub(MAX_KEY_POINTS);
    key_points.truncate(MAX_KEY_POINTS);

    // Optional entities block — absent means V3 response; treat as empty.
    let entities = match document.get(FIELD_ENTITIES) {
        None => SummaryEntities::default(),
        Some(val) => {
            let obj = val.as_object().ok_or_else(|| {
                ValidationError::SchemaViolation("entities must be an object".into())
            })?;
            SummaryEntities {
                companies: parse_entity_list(obj, FIELD_ENTITIES_COMPANIES, &mut repairs)?,
                technologies: parse_entity_list(obj, FIELD_ENTITIES_TECHNOLOGIES, &mut repairs)?,
                products: parse_entity_list(obj, FIELD_ENTITIES_PRODUCTS, &mut repairs)?,
            }
        }
    };

    Ok((
        ArticleSummary {
            title: title.to_string(),
            summary,
            key_points,
            entities,
        },
        repairs,
    ))
}

/// Parse, validate, and deduplicate an entity list from a JSON object field.
///
/// - Accepts modest model overshoot up to `MAX_ENTITY_INPUT_ITEMS` raw items.
/// - Silently keeps at most `MAX_ENTITY_ITEMS` items after deduplication.
/// - Empty or blank items are skipped and counted in `repairs`.
/// - Each other item: string, no internal newlines, max `MAX_ENTITY_ITEM_LEN` chars.
/// - Deduplicate case-insensitively; first occurrence wins.
/// - Missing field treated as empty array (backward compatible).
fn parse_entity_list(
    obj: &Map<String, Value>,
    field: &'static str,
    repairs: &mut SummaryRepairs,
) -> Result<Vec<String>, ValidationError> {
    let array = match obj.get(field) {
        None => return Ok(Vec::new()),
        Some(v) => v.as_array().ok_or_else(|| {
            ValidationError::SchemaViolation(format!("entities.{field} must be an array"))
        })?,
    };
    ensure_max_items(array.len(), MAX_ENTITY_INPUT_ITEMS, field)?;

    let mut seen_lower: Vec<String> = Vec::new();
    let mut result: Vec<String> = Vec::new();

    for val in array {
        let item = val.as_str().ok_or_else(|| {
            ValidationError::SchemaViolation(format!("each entities.{field} item must be a string"))
        })?;
        if item.trim().is_empty() {
            repairs.empty_entity_names += 1;
            continue;
        }
        if item.contains('\n') || item.contains('\r') {
            return Err(ValidationError::SchemaViolation(format!(
                "entities.{field} items must not contain newlines"
            )));
        }
        ensure_max_length(item, MAX_ENTITY_ITEM_LEN, field)?;
        let lower = item.to_lowercase();
        if !seen_lower.contains(&lower) {
            seen_lower.push(lower);
            if result.len() < MAX_ENTITY_ITEMS {
                result.push(item.to_string());
            }
        }
    }
    Ok(result)
}

pub fn validate_signal_candidate(content: &str) -> Result<SignalCandidateResult, ValidationError> {
    let document = parse_document(content)?;

    let score_value = require_u64(&document, FIELD_SIGNAL_SCORE)?;
    if score_value > 100 {
        return Err(ValidationError::ValueOutOfRange(FIELD_SIGNAL_SCORE));
    }
    let signal_score = u8::try_from(score_value)
        .map_err(|_| ValidationError::ValueOutOfRange(FIELD_SIGNAL_SCORE))?;

    let signal_key = require_string(&document, FIELD_SIGNAL_KEY)?;
    ensure_len_range(
        signal_key,
        MIN_SIGNAL_KEY_LEN,
        MAX_SIGNAL_KEY_LEN,
        FIELD_SIGNAL_KEY,
    )?;
    ensure_kebab_lower(signal_key, FIELD_SIGNAL_KEY)?;

    let themes_array = require_array(&document, FIELD_THEMES)?;
    if themes_array.len() < MIN_SIGNAL_THEMES {
        return Err(ValidationError::ValueOutOfRange(FIELD_THEMES));
    }
    ensure_max_items(themes_array.len(), MAX_SIGNAL_THEMES, FIELD_THEMES)?;
    let themes = themes_array
        .iter()
        .map(|value| {
            let theme = value.as_str().ok_or_else(|| {
                ValidationError::SchemaViolation("each theme must be a string".into())
            })?;
            if theme.is_empty() {
                return Err(ValidationError::SchemaViolation(
                    "themes must be non-empty".into(),
                ));
            }
            ensure_max_length(theme, MAX_SIGNAL_THEME_LEN, FIELD_THEMES)?;
            Ok(theme.to_string())
        })
        .collect::<Result<Vec<_>, ValidationError>>()?;

    let draft_gist = require_string(&document, FIELD_DRAFT_GIST)?;
    if draft_gist.chars().count() < MIN_DRAFT_GIST_LEN {
        return Err(ValidationError::ValueOutOfRange(FIELD_DRAFT_GIST));
    }
    let draft_gist = truncate_prose_field(draft_gist, MAX_DRAFT_GIST_LEN);
    if draft_gist.trim() != draft_gist {
        return Err(ValidationError::SchemaViolation(
            "draft_gist must not have leading or trailing whitespace".into(),
        ));
    }
    if draft_gist
        .chars()
        .any(|c| matches!(c, '*' | '_' | '`' | '#' | '[' | ']' | '>' | '~'))
    {
        return Err(ValidationError::SchemaViolation(
            "draft_gist must not contain markdown markers".into(),
        ));
    }

    let source_tier = match require_string(&document, FIELD_SOURCE_TIER)? {
        "Tier1" => SourceTier::Tier1,
        "Tier2" => SourceTier::Tier2,
        "Tier3" => SourceTier::Tier3,
        _ => {
            return Err(ValidationError::SchemaViolation(
                "invalid source_tier".into(),
            ))
        }
    };

    let confidence = match require_string(&document, FIELD_CONFIDENCE)? {
        "High" => Confidence::High,
        "Medium" => Confidence::Medium,
        "Low" => Confidence::Low,
        _ => {
            return Err(ValidationError::SchemaViolation(
                "invalid confidence".into(),
            ))
        }
    };

    let reasoning = require_string(&document, FIELD_SIGNAL_REASONING)?;
    ensure_max_length(reasoning, MAX_SIGNAL_REASONING_LEN, FIELD_SIGNAL_REASONING)?;

    Ok(SignalCandidateResult {
        signal_score,
        signal_key: signal_key.to_string(),
        themes,
        draft_gist,
        source_tier,
        confidence,
        reasoning: reasoning.to_string(),
        input_tokens: 0,
        output_tokens: 0,
    })
}

fn parse_document(content: &str) -> Result<Map<String, Value>, ValidationError> {
    let value = serde_json::from_str::<Value>(content)
        .map_err(|err| ValidationError::InvalidJson(err.to_string()))?;
    value
        .as_object()
        .cloned()
        .ok_or_else(|| ValidationError::SchemaViolation("root document must be an object".into()))
}

fn require_field<'a>(
    document: &'a Map<String, Value>,
    key: &'static str,
) -> Result<&'a Value, ValidationError> {
    document.get(key).ok_or(ValidationError::MissingField(key))
}

fn require_string<'a>(
    document: &'a Map<String, Value>,
    key: &'static str,
) -> Result<&'a str, ValidationError> {
    let value = require_field(document, key)?;
    value
        .as_str()
        .ok_or_else(|| ValidationError::SchemaViolation(format!("{key} must be a string")))
}

fn require_array<'a>(
    document: &'a Map<String, Value>,
    key: &'static str,
) -> Result<&'a Vec<Value>, ValidationError> {
    let value = require_field(document, key)?;
    value
        .as_array()
        .ok_or_else(|| ValidationError::SchemaViolation(format!("{key} must be an array")))
}

fn require_u64(document: &Map<String, Value>, key: &'static str) -> Result<u64, ValidationError> {
    let value = require_field(document, key)?;
    value.as_u64().ok_or_else(|| {
        ValidationError::SchemaViolation(format!("{key} must be a positive integer"))
    })
}

fn ensure_max_length(value: &str, max: usize, field: &'static str) -> Result<(), ValidationError> {
    let actual_chars = value.chars().count();
    if actual_chars > max {
        Err(ValidationError::FieldTooLong {
            field,
            max_chars: max,
            actual_chars,
        })
    } else {
        Ok(())
    }
}

fn ensure_len_range(
    value: &str,
    min: usize,
    max: usize,
    field: &'static str,
) -> Result<(), ValidationError> {
    let actual_chars = value.chars().count();
    if actual_chars < min {
        Err(ValidationError::ValueOutOfRange(field))
    } else {
        ensure_max_length(value, max, field)
    }
}

fn ensure_kebab_lower(value: &str, field: &'static str) -> Result<(), ValidationError> {
    if value.starts_with('-') || value.ends_with('-') || value.contains("--") {
        return Err(ValidationError::SchemaViolation(format!(
            "{field} must be lowercase kebab-case"
        )));
    }
    let valid = value
        .bytes()
        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
    if valid {
        Ok(())
    } else {
        Err(ValidationError::SchemaViolation(format!(
            "{field} must be lowercase kebab-case"
        )))
    }
}

fn truncate_prose_field(value: &str, max_chars: usize) -> String {
    const SUFFIX: &str = "...";

    if value.chars().count() <= max_chars {
        return value.to_string();
    }

    let suffix_chars = SUFFIX.chars().count();
    if max_chars <= suffix_chars {
        return truncate_to_char_boundary(value, max_chars).to_string();
    }

    let preserved_chars = max_chars - suffix_chars;
    let prefix = truncate_to_char_boundary(value, preserved_chars).trim_end();
    format!("{prefix}{SUFFIX}")
}

fn ensure_max_items(count: usize, max: usize, field: &'static str) -> Result<(), ValidationError> {
    if count > max {
        Err(ValidationError::ValueOutOfRange(field))
    } else {
        Ok(())
    }
}

fn ensure_in_range(value: u64, field: &'static str) -> Result<(), ValidationError> {
    if value == 0 || value > 5 {
        Err(ValidationError::ValueOutOfRange(field))
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // ── validate_summary entity tests ────────────────────────────────────────

    #[test]
    fn validate_summary_v4_response_with_all_entities() {
        let json = r#"{
            "title": "AI Chip Race",
            "summary": "Nvidia leads with H100.",
            "key_points": ["Point A", "Point B"],
            "entities": {
                "companies": ["Nvidia", "TSMC"],
                "technologies": ["custom silicon", "large language models"],
                "products": ["H100"]
            }
        }"#;
        let result = validate_summary(json).expect("valid V4 response");
        assert_eq!(result.entities.companies, vec!["Nvidia", "TSMC"]);
        assert_eq!(
            result.entities.technologies,
            vec!["custom silicon", "large language models"]
        );
        assert_eq!(result.entities.products, vec!["H100"]);
    }

    #[test]
    fn validate_summary_v4_response_with_empty_entity_arrays() {
        let json = r#"{
            "title": "No Entities",
            "summary": "A generic article.",
            "key_points": ["Point A"],
            "entities": {
                "companies": [],
                "technologies": [],
                "products": []
            }
        }"#;
        let result = validate_summary(json).expect("valid V4 response with empty entities");
        assert!(result.entities.companies.is_empty());
        assert!(result.entities.technologies.is_empty());
        assert!(result.entities.products.is_empty());
    }

    #[test]
    fn validate_summary_v3_response_without_entities_gives_empty() {
        let json = r#"{
            "title": "Old Title",
            "summary": "Old summary text.",
            "key_points": ["Key point one"]
        }"#;
        let result = validate_summary(json).expect("valid V3 response");
        assert!(
            result.entities.companies.is_empty(),
            "V3 response should have empty companies"
        );
        assert!(
            result.entities.technologies.is_empty(),
            "V3 response should have empty technologies"
        );
        assert!(
            result.entities.products.is_empty(),
            "V3 response should have empty products"
        );
    }

    #[test]
    fn validate_summary_rejects_entity_string_exceeding_max_length() {
        let long_name = "A".repeat(MAX_ENTITY_ITEM_LEN + 1);
        let json = format!(
            r#"{{"title":"T","summary":"S","key_points":["P"],"entities":{{"companies":["{long_name}"],"technologies":[],"products":[]}}}}"#
        );
        let err = validate_summary(&json).expect_err("should reject oversized entity string");
        assert!(
            matches!(err, ValidationError::FieldTooLong { .. }),
            "expected FieldTooLong, got {err:?}"
        );
    }

    #[test]
    fn validate_summary_deduplicates_entity_strings_case_insensitively() {
        let json = r#"{
            "title": "Dedup Test",
            "summary": "Summary.",
            "key_points": ["P"],
            "entities": {
                "companies": ["Nvidia", "nvidia", "NVIDIA"],
                "technologies": [],
                "products": []
            }
        }"#;
        let result = validate_summary(json).expect("valid response");
        // Only the first occurrence should survive deduplication
        assert_eq!(result.entities.companies, vec!["Nvidia"]);
    }

    #[test]
    fn validate_summary_rejects_entity_with_newline() {
        let json = r#"{
            "title": "T",
            "summary": "S",
            "key_points": ["P"],
            "entities": {
                "companies": ["Bad\nEntity"],
                "technologies": [],
                "products": []
            }
        }"#;
        let err = validate_summary(json).expect_err("should reject entity with newline");
        assert!(
            matches!(err, ValidationError::SchemaViolation(_)),
            "expected SchemaViolation, got {err:?}"
        );
    }

    #[test]
    fn validate_summary_skips_empty_entity_names_and_keeps_the_rest() {
        let json = r#"{
            "title": "T",
            "summary": "S",
            "key_points": ["P"],
            "entities": {
                "companies": ["Nvidia", "  "],
                "technologies": [""],
                "products": ["", "H100", ""]
            }
        }"#;
        let result = validate_summary(json).expect("an empty name must not fail the summary");
        assert_eq!(result.entities.companies, vec!["Nvidia"]);
        assert!(result.entities.technologies.is_empty());
        assert_eq!(result.entities.products, vec!["H100"]);

        let (_, repairs) = validate_summary_with_repairs(json).unwrap();
        assert_eq!(repairs.empty_entity_names, 4);
        assert_eq!(repairs.extra_key_points, 0);
    }

    #[test]
    fn validate_summary_keeps_the_first_eight_key_points() {
        let points = (1..=10)
            .map(|idx| format!(r#""Point {idx}""#))
            .collect::<Vec<_>>()
            .join(",");
        let json = format!(r#"{{"title":"T","summary":"S","key_points":[{points}]}}"#);

        let result = validate_summary(&json).expect("extra key points must not fail the summary");
        let expected = (1..=8)
            .map(|idx| format!("Point {idx}"))
            .collect::<Vec<_>>();
        assert_eq!(result.key_points, expected);

        let (_, repairs) = validate_summary_with_repairs(&json).unwrap();
        assert_eq!(repairs.extra_key_points, 2);
        assert_eq!(repairs.empty_entity_names, 0);
    }

    #[test]
    fn validate_summary_rejects_lists_holding_a_number() {
        for json in [
            r#"{"title":"T","summary":"S","key_points":["P", 7]}"#,
            r#"{"title":"T","summary":"S","key_points":["1","2","3","4","5","6","7","8",9]}"#,
            r#"{"title":"T","summary":"S","key_points":["P"],"entities":{"products":["", 7]}}"#,
        ] {
            let err = validate_summary(json).expect_err("a number in a list must fail");
            assert!(
                matches!(err, ValidationError::SchemaViolation(_)),
                "expected SchemaViolation, got {err:?}"
            );
        }
    }

    #[test]
    fn validate_summary_rejects_a_missing_summary() {
        assert_eq!(
            validate_summary(r#"{"title":"T","key_points":["P"]}"#).unwrap_err(),
            ValidationError::MissingField(FIELD_SUMMARY)
        );
    }

    #[test]
    fn validate_summary_clamps_entity_lists_after_deduplication() {
        let companies = (0..20)
            .map(|idx| format!(r#""Company {idx}""#))
            .collect::<Vec<_>>()
            .join(",");
        let json = format!(
            r#"{{
                "title": "T",
                "summary": "S",
                "key_points": ["P"],
                "entities": {{
                    "companies": ["Company 0", "company 0", {companies}],
                    "technologies": [],
                    "products": []
                }}
            }}"#
        );

        let result = validate_summary(&json).expect("entity overflow should be clamped");
        assert_eq!(result.entities.companies.len(), MAX_ENTITY_ITEMS);
        assert_eq!(result.entities.companies[0], "Company 0");
        assert_eq!(result.entities.companies[14], "Company 14");
    }

    #[test]
    fn validate_summary_rejects_pathological_entity_list_size() {
        let companies = (0..=MAX_ENTITY_INPUT_ITEMS)
            .map(|idx| format!(r#""Company {idx}""#))
            .collect::<Vec<_>>()
            .join(",");
        let json = format!(
            r#"{{
                "title": "T",
                "summary": "S",
                "key_points": ["P"],
                "entities": {{
                    "companies": [{companies}],
                    "technologies": [],
                    "products": []
                }}
            }}"#
        );

        assert_eq!(
            validate_summary(&json).unwrap_err(),
            ValidationError::ValueOutOfRange("companies")
        );
    }

    #[test]
    fn validate_summary_rejects_entities_not_an_object() {
        let json = r#"{
            "title": "T",
            "summary": "S",
            "key_points": ["P"],
            "entities": ["not", "an", "object"]
        }"#;
        let err = validate_summary(json).expect_err("entities must be an object");
        assert!(
            matches!(err, ValidationError::SchemaViolation(_)),
            "expected SchemaViolation, got {err:?}"
        );
    }

    fn valid_signal_candidate_json() -> String {
        r#"{
            "signal_score": 81,
            "signal_key": "nvda-blackwell-volume-shipping",
            "themes": ["inference-scarcity", "ai-infrastructure"],
            "draft_gist": "Nvidia confirmed Blackwell GPUs are moving into volume shipments for major cloud customers.",
            "source_tier": "Tier1",
            "confidence": "High",
            "reasoning": "Concrete company disclosure from a high-authority source."
        }"#
        .to_string()
    }

    #[test]
    fn validate_signal_candidate_accepts_valid_output() {
        let result = validate_signal_candidate(&valid_signal_candidate_json()).unwrap();
        assert_eq!(result.signal_score, 81);
        assert_eq!(result.source_tier, SourceTier::Tier1);
        assert_eq!(result.confidence, Confidence::High);
        assert_eq!(result.input_tokens, 0);
        assert_eq!(result.output_tokens, 0);
    }

    #[test]
    fn validate_signal_candidate_retains_non_kebab_theme_values() {
        let mut value: Value = serde_json::from_str(&valid_signal_candidate_json()).unwrap();
        value[FIELD_THEMES] = serde_json::json!([
            "AI Infrastructure",
            "ai_infrastructure",
            "Inference-Scarcity"
        ]);
        let result = validate_signal_candidate(&value.to_string()).unwrap();
        assert_eq!(
            result.themes,
            vec![
                "AI Infrastructure",
                "ai_infrastructure",
                "Inference-Scarcity"
            ]
        );
    }

    #[test]
    fn validate_signal_candidate_rejects_score_over_100() {
        let json =
            valid_signal_candidate_json().replace("\"signal_score\": 81", "\"signal_score\": 101");
        assert_eq!(
            validate_signal_candidate(&json).unwrap_err(),
            ValidationError::ValueOutOfRange(FIELD_SIGNAL_SCORE)
        );
    }

    #[test]
    fn validate_signal_candidate_rejects_bad_signal_key() {
        let json = valid_signal_candidate_json()
            .replace("\"nvda-blackwell-volume-shipping\"", "\"Nvda Blackwell\"");
        assert!(matches!(
            validate_signal_candidate(&json).unwrap_err(),
            ValidationError::SchemaViolation(_)
        ));
    }

    #[test]
    fn validate_signal_candidate_rejects_signal_key_too_short() {
        let mut value: Value = serde_json::from_str(&valid_signal_candidate_json()).unwrap();
        value[FIELD_SIGNAL_KEY] = Value::String("short".into());
        assert_eq!(
            validate_signal_candidate(&value.to_string()).unwrap_err(),
            ValidationError::ValueOutOfRange(FIELD_SIGNAL_KEY)
        );
    }

    #[test]
    fn validate_signal_candidate_rejects_signal_key_too_long() {
        let mut value: Value = serde_json::from_str(&valid_signal_candidate_json()).unwrap();
        value[FIELD_SIGNAL_KEY] = Value::String("a".repeat(MAX_SIGNAL_KEY_LEN + 1));
        assert!(matches!(
            validate_signal_candidate(&value.to_string()).unwrap_err(),
            ValidationError::FieldTooLong {
                field: FIELD_SIGNAL_KEY,
                max_chars: MAX_SIGNAL_KEY_LEN,
                actual_chars
            } if actual_chars == MAX_SIGNAL_KEY_LEN + 1
        ));
    }

    #[test]
    fn validate_signal_candidate_rejects_empty_themes() {
        let json = valid_signal_candidate_json().replace(
            "\"themes\": [\"inference-scarcity\", \"ai-infrastructure\"]",
            "\"themes\": []",
        );
        assert_eq!(
            validate_signal_candidate(&json).unwrap_err(),
            ValidationError::ValueOutOfRange(FIELD_THEMES)
        );
    }

    #[test]
    fn validate_signal_candidate_rejects_too_many_themes() {
        let mut value: Value = serde_json::from_str(&valid_signal_candidate_json()).unwrap();
        value[FIELD_THEMES] = serde_json::json!([
            "theme-one",
            "theme-two",
            "theme-three",
            "theme-four",
            "theme-five",
            "theme-six",
            "theme-seven"
        ]);
        assert_eq!(
            validate_signal_candidate(&value.to_string()).unwrap_err(),
            ValidationError::ValueOutOfRange(FIELD_THEMES)
        );
    }

    #[test]
    fn validate_signal_candidate_rejects_gist_too_short() {
        let mut value: Value = serde_json::from_str(&valid_signal_candidate_json()).unwrap();
        value[FIELD_DRAFT_GIST] = Value::String("too short".into());
        assert_eq!(
            validate_signal_candidate(&value.to_string()).unwrap_err(),
            ValidationError::ValueOutOfRange(FIELD_DRAFT_GIST)
        );
    }

    #[test]
    fn validate_signal_candidate_truncates_gist_too_long() {
        let mut value: Value = serde_json::from_str(&valid_signal_candidate_json()).unwrap();
        value[FIELD_DRAFT_GIST] = Value::String("x".repeat(MAX_DRAFT_GIST_LEN + 20));

        let result = validate_signal_candidate(&value.to_string()).unwrap();
        assert_eq!(result.draft_gist.chars().count(), MAX_DRAFT_GIST_LEN);
        assert!(result.draft_gist.ends_with("..."));
    }

    #[test]
    fn validate_signal_candidate_rejects_gist_with_markdown() {
        for marker in ['*', '_', '`', '#', '[', ']', '>', '~'] {
            let mut value: Value = serde_json::from_str(&valid_signal_candidate_json()).unwrap();
            value[FIELD_DRAFT_GIST] = Value::String(format!(
                "Nvidia confirmed Blackwell volume shipments {marker}for major cloud customers."
            ));
            assert!(
                matches!(
                    validate_signal_candidate(&value.to_string()).unwrap_err(),
                    ValidationError::SchemaViolation(_)
                ),
                "marker {marker:?} should be rejected"
            );
        }
    }

    #[test]
    fn validate_signal_candidate_rejects_wrong_enum_casing() {
        let json = valid_signal_candidate_json().replace("\"Tier1\"", "\"tier1\"");
        assert!(matches!(
            validate_signal_candidate(&json).unwrap_err(),
            ValidationError::SchemaViolation(_)
        ));
    }

    #[test]
    fn validate_signal_candidate_rejects_reasoning_too_long() {
        let mut value: Value = serde_json::from_str(&valid_signal_candidate_json()).unwrap();
        value[FIELD_SIGNAL_REASONING] = Value::String("r".repeat(MAX_SIGNAL_REASONING_LEN + 1));
        assert!(matches!(
            validate_signal_candidate(&value.to_string()).unwrap_err(),
            ValidationError::FieldTooLong {
                field: FIELD_SIGNAL_REASONING,
                max_chars: MAX_SIGNAL_REASONING_LEN,
                actual_chars
            } if actual_chars == MAX_SIGNAL_REASONING_LEN + 1
        ));
    }
}
