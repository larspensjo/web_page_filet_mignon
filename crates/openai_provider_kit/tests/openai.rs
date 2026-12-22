use openai_provider_kit::{
    ChatMessage, ChatRole, FinishReason, LlmError, LlmProvider, LlmRequest, ModelId,
    OpenAiProvider, ProviderKind,
};
use wiremock::matchers::{header as header_matcher, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

async fn response_with_headers(headers: &[(&str, &str)]) -> openai_provider_kit::LlmResponse {
    let server = MockServer::start().await;
    let mut template = ResponseTemplate::new(200).set_body_json(serde_json::json!({
        "model": "gpt-4.1", "choices": [{"message":{"content":"ok"},"finish_reason":"stop"}],
        "usage": {"prompt_tokens":2,"completion_tokens":1}
    }));
    for (name, value) in headers {
        template = template.insert_header(*name, *value);
    }
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .respond_with(template)
        .mount(&server)
        .await;
    OpenAiProvider::new("test-key".into())
        .with_base_url(format!("{}/v1", server.uri()))
        .complete(&sample_request())
        .await
        .unwrap()
}

#[tokio::test]
async fn rate_limit_headroom_parses_all_headers() {
    let response = response_with_headers(&[
        ("x-ratelimit-limit-requests", "100"),
        ("x-ratelimit-remaining-requests", "90"),
        ("x-ratelimit-limit-tokens", "50000"),
        ("x-ratelimit-remaining-tokens", "49000"),
        ("x-ratelimit-reset-requests", "1m30s"),
        ("x-ratelimit-reset-tokens", "250ms"),
    ])
    .await;
    assert_eq!(
        response.rate_limit_headroom(),
        Some(&openai_provider_kit::RateLimitHeadroom {
            limit_requests: Some(100),
            remaining_requests: Some(90),
            limit_tokens: Some(50000),
            remaining_tokens: Some(49000),
            reset_requests: Some("1m30s".into()),
            reset_tokens: Some("250ms".into()),
        })
    );
}

#[tokio::test]
async fn rate_limit_headroom_parses_partial_headers() {
    let response = response_with_headers(&[
        ("x-ratelimit-remaining-requests", "0"),
        ("x-ratelimit-reset-tokens", "1.5s"),
    ])
    .await;
    assert_eq!(
        response.rate_limit_headroom(),
        Some(&openai_provider_kit::RateLimitHeadroom {
            remaining_requests: Some(0),
            reset_tokens: Some("1.5s".into()),
            ..Default::default()
        })
    );
}

#[tokio::test]
async fn rate_limit_headroom_is_absent_without_headers() {
    assert_eq!(response_with_headers(&[]).await.rate_limit_headroom(), None);
}

#[tokio::test]
async fn rate_limit_headroom_ignores_malformed_values_individually() {
    let response = response_with_headers(&[
        ("x-ratelimit-limit-requests", "-1"),
        ("x-ratelimit-remaining-requests", "n/a"),
        ("x-ratelimit-limit-tokens", "18446744073709551616"),
        ("x-ratelimit-remaining-tokens", "120"),
        ("x-ratelimit-reset-requests", "soon"),
        ("x-ratelimit-reset-tokens", "-3s"),
    ])
    .await;
    assert_eq!(
        response.rate_limit_headroom(),
        Some(&openai_provider_kit::RateLimitHeadroom {
            remaining_tokens: Some(120),
            ..Default::default()
        })
    );
    assert_eq!(
        response_with_headers(&[
            ("x-ratelimit-remaining-requests", "NaN"),
            ("x-ratelimit-reset-tokens", "1msjunk")
        ])
        .await
        .rate_limit_headroom(),
        None
    );
}

#[test]
fn response_constructor_and_old_serialized_response_remain_compatible() {
    let response = openai_provider_kit::LlmResponse::new(
        "ok",
        openai_provider_kit::TokenUsage::new(1, 2),
        ModelId::new(ProviderKind::OpenAi, "test"),
        FinishReason::Stop,
    );
    assert_eq!(response.rate_limit_headroom(), None);
    let json = serde_json::to_value(&response).unwrap();
    assert!(json.get("rate_limit_headroom").is_none());
    assert_eq!(
        serde_json::from_value::<openai_provider_kit::LlmResponse>(json).unwrap(),
        response
    );
    let enriched =
        response.with_rate_limit_headroom(Some(openai_provider_kit::RateLimitHeadroom {
            remaining_requests: Some(3),
            ..Default::default()
        }));
    assert_eq!(
        serde_json::from_str::<openai_provider_kit::LlmResponse>(
            &serde_json::to_string(&enriched).unwrap()
        )
        .unwrap(),
        enriched
    );
}

fn sample_request() -> LlmRequest {
    LlmRequest::new(
        ModelId::new(ProviderKind::OpenAi, "gpt-4.1"),
        vec![
            ChatMessage::new(ChatRole::System, "system prompt"),
            ChatMessage::new(ChatRole::User, "user prompt"),
        ],
    )
}

#[tokio::test]
async fn integration_round_trip_with_wiremock() {
    let server = MockServer::start().await;

    let response_body = serde_json::json!({
        "model": "gpt-4.1",
        "choices": [
            {
                "message": { "content": "ok" },
                "finish_reason": "stop"
            }
        ],
        "usage": { "prompt_tokens": 2, "completion_tokens": 1 }
    });

    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .and(header_matcher("authorization", "Bearer test-key"))
        .respond_with(ResponseTemplate::new(200).set_body_json(&response_body))
        .mount(&server)
        .await;

    let provider =
        OpenAiProvider::new("test-key".into()).with_base_url(format!("{}/v1", server.uri()));
    let response = provider.complete(&sample_request()).await.unwrap();

    assert_eq!(response.content(), "ok");
    assert_eq!(response.finish_reason(), FinishReason::Stop);
    assert_eq!(response.usage().input_tokens, 2);
    assert_eq!(response.usage().output_tokens, 1);
}

#[tokio::test]
async fn completion_status_errors_map_to_public_error_variants() {
    let cases = [
        (401, ResponseTemplate::new(401), "auth"),
        (
            429,
            ResponseTemplate::new(429).insert_header("Retry-After", "7"),
            "rate",
        ),
        (
            500,
            ResponseTemplate::new(500).set_body_string("oops"),
            "http",
        ),
    ];

    for (status, template, expected) in cases {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/v1/chat/completions"))
            .respond_with(template)
            .mount(&server)
            .await;

        let provider =
            OpenAiProvider::new("test-key".into()).with_base_url(format!("{}/v1", server.uri()));
        let err = provider.complete(&sample_request()).await.unwrap_err();
        match (status, expected, err) {
            (401, "auth", LlmError::AuthenticationFailed) => {}
            (
                429,
                "rate",
                LlmError::RateLimited {
                    retry_after_secs: Some(7),
                },
            ) => {}
            (500, "http", LlmError::Http { status: 500, body }) if body == "oops" => {}
            (_, _, other) => panic!("unexpected error for HTTP {status}: {other:?}"),
        }
    }
}

#[tokio::test]
async fn network_error_from_completion_maps_to_network_variant() {
    let provider =
        OpenAiProvider::new("test-key".into()).with_base_url("http://127.0.0.1:1/v1".to_string());

    let err = provider.complete(&sample_request()).await.unwrap_err();
    assert!(matches!(err, LlmError::Network { .. }));
}

#[tokio::test]
async fn list_models_filters_supported_rolling_chat_categories() {
    let server = MockServer::start().await;

    let models_response = serde_json::json!({
        "data": [
            { "id": "gpt-synthetic-chat" },
            { "id": "o1-synthetic-preview" },
            { "id": "o3-synthetic-mini" },
            { "id": "o4-synthetic-general" },
            { "id": "gpt-synthetic-chat-0613" },
            { "id": "gpt-synthetic-chat-2024-08-06" },
            { "id": "whisper-synthetic" },
            { "id": "gpt-synthetic-audio-preview" },
            { "id": "gpt-synthetic-realtime-preview" },
            { "id": "dall-e-synthetic" },
            { "id": "tts-synthetic" },
            { "id": "text-embedding-synthetic" },
            { "id": "gpt-synthetic-transcribe" },
            { "id": "gpt-synthetic-search-preview" },
            { "id": "gpt-synthetic-instruct" },
            { "id": "text-davinci-synthetic" }
        ]
    });

    Mock::given(method("GET"))
        .and(path("/v1/models"))
        .and(header_matcher("authorization", "Bearer test-key"))
        .respond_with(ResponseTemplate::new(200).set_body_json(&models_response))
        .mount(&server)
        .await;

    let provider =
        OpenAiProvider::new("test-key".into()).with_base_url(format!("{}/v1", server.uri()));
    let models = provider.list_models().await.unwrap();

    assert_eq!(
        models,
        vec![
            "gpt-synthetic-chat".to_string(),
            "o1-synthetic-preview".to_string(),
            "o3-synthetic-mini".to_string(),
            "o4-synthetic-general".to_string(),
        ]
    );
}

#[tokio::test]
async fn unreadable_reply_never_exposes_the_key() {
    const KEY: &str = "synthetic-openai-echo-sentinel";
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "model": "m", "choices": KEY
        })))
        .mount(&server)
        .await;

    let error = OpenAiProvider::new(KEY.into())
        .with_base_url(format!("{}/v1", server.uri()))
        .complete(&sample_request())
        .await
        .unwrap_err();
    assert!(matches!(error, LlmError::UnreadableReply { .. }));
    assert!(!error.to_string().contains(KEY));
    assert!(error.to_string().contains("<redacted>"));
}

#[tokio::test]
async fn echoed_authentication_and_http_errors_never_expose_the_key() {
    const KEY: &str = "synthetic-openai-echo-sentinel";
    let server = MockServer::start().await;
    let echo = format!("upstream echoed {KEY} twice: {KEY}");
    Mock::given(method("POST"))
        .and(path("/unauthorized/chat/completions"))
        .respond_with(ResponseTemplate::new(401).set_body_string(&echo))
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/bad-request/chat/completions"))
        .respond_with(ResponseTemplate::new(400).set_body_string(&echo))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/bad-request/models"))
        .respond_with(ResponseTemplate::new(400).set_body_string(&echo))
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/quota/chat/completions"))
        .respond_with(ResponseTemplate::new(429).set_body_json(serde_json::json!({
            "error": { "code": "insufficient_quota", "message": echo }
        })))
        .mount(&server)
        .await;

    let auth_error = OpenAiProvider::new(KEY.into())
        .with_base_url(format!("{}/unauthorized", server.uri()))
        .complete(&sample_request())
        .await
        .unwrap_err();
    assert!(matches!(auth_error, LlmError::AuthenticationFailed));
    let provider =
        OpenAiProvider::new(KEY.into()).with_base_url(format!("{}/bad-request", server.uri()));
    let chat_error = provider.complete(&sample_request()).await.unwrap_err();
    let models_error = provider.list_models().await.unwrap_err();
    let quota_error = OpenAiProvider::new(KEY.into())
        .with_base_url(format!("{}/quota", server.uri()))
        .complete(&sample_request())
        .await
        .unwrap_err();
    for error in [&auth_error, &chat_error, &models_error, &quota_error] {
        assert!(!format!("{error:?}").contains(KEY));
        assert!(!error.to_string().contains(KEY));
    }
    for error in [chat_error, models_error] {
        assert!(matches!(error, LlmError::Http { status: 400, body }
            if body == "upstream echoed <redacted> twice: <redacted>"));
    }
    assert!(
        matches!(quota_error, LlmError::QuotaExhausted { description }
        if description == "upstream echoed <redacted> twice: <redacted>")
    );
}
