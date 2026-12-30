//! Reply text, refusals, finish reasons and token counts.

use super::*;

#[test]
fn response_parsing_handles_all_fields_correctly() {
    let payload = serde_json::json!({
        "model": "gpt-4.1",
        "choices": [
            {
                "message": { "content": "hello" },
                "finish_reason": "stop"
            }
        ],
        "usage": { "prompt_tokens": 5, "completion_tokens": 3 }
    });

    let bytes = serde_json::to_vec(&payload).unwrap();
    let response = OpenAiProvider::parse_response_body(&bytes).unwrap();

    assert_eq!(response.content(), "hello");
    assert_eq!(response.finish_reason(), FinishReason::Stop);
    assert_eq!(response.usage().input_tokens, 5);
    assert_eq!(response.usage().output_tokens, 3);
    assert_eq!(response.model_id().model_name(), "gpt-4.1");
}

#[test]
fn response_parsing_handles_content_part_arrays() {
    let payload = serde_json::json!({
        "model": "gpt-5.4-nano",
        "choices": [
            {
                "message": {
                    "content": [
                        { "type": "text", "text": "{\"synthesis\":\"" },
                        { "type": "text", "text": "hello\"}" }
                    ]
                },
                "finish_reason": "stop"
            }
        ],
        "usage": { "prompt_tokens": 8, "completion_tokens": 4 }
    });

    let bytes = serde_json::to_vec(&payload).unwrap();
    let response = OpenAiProvider::parse_response_body(&bytes).unwrap();

    assert_eq!(response.content(), "{\"synthesis\":\"hello\"}");
    assert_eq!(response.finish_reason(), FinishReason::Stop);
}

#[test]
fn response_parsing_surfaces_refusal_messages() {
    let payload = serde_json::json!({
        "model": "gpt-5.4-nano",
        "choices": [
            {
                "message": {
                    "content": null,
                    "refusal": "I can't help with that request."
                },
                "finish_reason": "stop"
            }
        ],
        "usage": { "prompt_tokens": 8, "completion_tokens": 0 }
    });

    let bytes = serde_json::to_vec(&payload).unwrap();
    let err = OpenAiProvider::parse_response_body(&bytes).unwrap_err();

    assert!(matches!(
        err,
        LlmError::InvalidResponse { detail }
            if detail.contains("assistant refusal")
                && detail.contains("I can't help with that request.")
                && detail.contains("finish_reason=stop")
    ));
}

#[test]
fn response_parsing_marks_empty_length_responses_as_max_tokens() {
    let payload = serde_json::json!({
        "model": "gpt-5.4-nano",
        "choices": [
            {
                "message": { "content": "" },
                "finish_reason": "length"
            }
        ],
        "usage": { "prompt_tokens": 8, "completion_tokens": 220 }
    });

    let bytes = serde_json::to_vec(&payload).unwrap();
    let err = OpenAiProvider::parse_response_body(&bytes).unwrap_err();

    assert!(matches!(
        err,
        LlmError::InvalidResponse { detail }
            if detail.contains("choice missing content")
                && detail.contains("finish_reason=length")
    ));
}

#[test]
fn unreadable_reply_body_is_distinct_from_unusable_text() {
    for bytes in [
        b"not JSON".as_slice(),
        br#"{"model":"model","choices":[],"usage":{"prompt_tokens":1,"completion_tokens":0}}"#,
    ] {
        let error = OpenAiProvider::parse_response_body(bytes).unwrap_err();
        assert!(matches!(error, LlmError::UnreadableReply { .. }));
        assert!(!error.is_retryable());
    }
    let body = br#"{
        "model":"model",
        "choices":[{"message":{"content":""},"finish_reason":"length"}],
        "usage":{"prompt_tokens":1,"completion_tokens":0}
    }"#;
    let error = OpenAiProvider::parse_response_body(body).unwrap_err();
    assert!(matches!(error, LlmError::InvalidResponse { .. }));
    assert!(!error.is_retryable());
}

#[test]
fn malformed_response_body_produces_invalid_response() {
    let err = OpenAiProvider::parse_response_body(b"not json").unwrap_err();
    assert!(
        matches!(err, LlmError::UnreadableReply { detail } if detail.contains("response parse failure"))
    );
}

#[test]
fn prompt_cache_writes_are_separate_from_reads_and_bounded_by_total_input() {
    for (writes, expected) in [(150, 150), (900, 200)] {
        let payload = serde_json::json!({
            "model": "gpt-6-luna",
            "choices": [{"message": {"content": "ok"}, "finish_reason": "stop"}],
            "usage": {
                "prompt_tokens": 1000,
                "completion_tokens": 50,
                "prompt_tokens_details": {"cached_tokens": 800, "cache_write_tokens": writes}
            }
        });
        let response =
            OpenAiProvider::parse_response_body(&serde_json::to_vec(&payload).unwrap()).unwrap();
        assert_eq!(response.usage().cached_input_tokens, 800);
        assert_eq!(response.usage().cache_write_tokens, expected);
        assert_eq!(response.usage().total(), 1050);
    }
}

#[test]
fn parse_response_with_cached_tokens() {
    let payload = serde_json::json!({
        "model": "gpt-4.1",
        "choices": [
            {
                "message": { "content": "hello" },
                "finish_reason": "stop"
            }
        ],
        "usage": {
            "prompt_tokens": 1000,
            "completion_tokens": 50,
            "prompt_tokens_details": { "cached_tokens": 800 }
        }
    });

    let bytes = serde_json::to_vec(&payload).unwrap();
    let response = OpenAiProvider::parse_response_body(&bytes).unwrap();

    assert_eq!(response.usage().cached_input_tokens, 800);
}

#[test]
fn parse_response_without_cached_tokens() {
    let payload = serde_json::json!({
        "model": "gpt-4.1",
        "choices": [
            {
                "message": { "content": "hello" },
                "finish_reason": "stop"
            }
        ],
        "usage": { "prompt_tokens": 10, "completion_tokens": 5 }
    });

    let bytes = serde_json::to_vec(&payload).unwrap();
    let response = OpenAiProvider::parse_response_body(&bytes).unwrap();

    assert_eq!(response.usage().cached_input_tokens, 0);
}

#[test]
fn parse_response_with_oversized_cached_tokens() {
    let payload = serde_json::json!({
        "model": "gpt-4.1",
        "choices": [
            {
                "message": { "content": "hello" },
                "finish_reason": "stop"
            }
        ],
        "usage": {
            "prompt_tokens": 100,
            "completion_tokens": 20,
            "prompt_tokens_details": { "cached_tokens": 9999 }
        }
    });

    let bytes = serde_json::to_vec(&payload).unwrap();
    let response = OpenAiProvider::parse_response_body(&bytes).unwrap();

    assert_eq!(response.usage().cached_input_tokens, 100);
}

#[test]
fn length_finish_reason_maps_to_max_tokens() {
    let payload = serde_json::json!({
        "model": "gpt-5.4-nano",
        "choices": [
            {
                "message": { "content": "ok" },
                "finish_reason": "length"
            }
        ],
        "usage": { "prompt_tokens": 2, "completion_tokens": 1 }
    });

    let bytes = serde_json::to_vec(&payload).unwrap();
    let response = OpenAiProvider::parse_response_body(&bytes).unwrap();

    assert_eq!(response.finish_reason(), FinishReason::MaxTokens);
}
