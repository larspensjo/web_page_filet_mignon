//! Turning refused or failed calls into errors, with the key kept out of every message.

use reqwest::{header, StatusCode};
use serde::Deserialize;

use super::OpenAiProvider;
use crate::types::LlmError;

impl OpenAiProvider {
    /// The error for a reply with a failure status, with the key kept out of it.
    pub(super) async fn refused_reply(&self, response: reqwest::Response) -> LlmError {
        let status = response.status();
        let headers = response.headers().clone();
        let body_text = response
            .text()
            .await
            .unwrap_or_else(|_| "<body read failed>".to_string());
        Self::map_status_code(status, &headers, body_text, &self.api_key)
    }

    pub(crate) fn map_status_code(
        status: StatusCode,
        headers: &header::HeaderMap,
        body: String,
        api_key: &str,
    ) -> LlmError {
        match status.as_u16() {
            401 => LlmError::AuthenticationFailed,
            429 => match Self::insufficient_quota_description(&body) {
                Some(description) => LlmError::QuotaExhausted {
                    description: scrub_echo(description, api_key),
                },
                None => LlmError::RateLimited {
                    retry_after_secs: headers
                        .get(header::RETRY_AFTER)
                        .and_then(|value| value.to_str().ok())
                        .and_then(|value| value.parse::<u64>().ok()),
                },
            },
            _ => LlmError::Http {
                status: status.as_u16(),
                body: scrub_echo(body, api_key),
            },
        }
    }

    /// OpenAI returns 429 for both rate limiting and an exhausted credit
    /// balance; only the body's `error.code`/`error.type` distinguishes them.
    fn insufficient_quota_description(body: &str) -> Option<String> {
        #[derive(Deserialize)]
        struct ErrorBody {
            error: ErrorDetail,
        }
        #[derive(Deserialize)]
        struct ErrorDetail {
            #[serde(default)]
            code: Option<String>,
            #[serde(default, rename = "type")]
            kind: Option<String>,
            #[serde(default)]
            message: Option<String>,
        }

        let parsed: ErrorBody = serde_json::from_str(body).ok()?;
        let is_quota = parsed.error.code.as_deref() == Some("insufficient_quota")
            || parsed.error.kind.as_deref() == Some("insufficient_quota");
        is_quota.then(|| {
            parsed
                .error
                .message
                .unwrap_or_else(|| "insufficient quota".to_string())
        })
    }

    pub(super) fn scrub_reply_error(error: LlmError, api_key: &str) -> LlmError {
        match error {
            LlmError::UnreadableReply { detail } => LlmError::UnreadableReply {
                detail: scrub_echo(detail, api_key),
            },
            LlmError::InvalidResponse { detail } => LlmError::InvalidResponse {
                detail: scrub_echo(detail, api_key),
            },
            other => other,
        }
    }

    pub(crate) fn map_reqwest_error(err: reqwest::Error, api_key: &str) -> LlmError {
        if err.is_timeout() {
            LlmError::Timeout
        } else {
            LlmError::Network {
                detail: scrub_echo(err.to_string(), api_key),
            }
        }
    }
}

/// Redacts key echoes. Keep the behavior in sync with `harvester_io::credentials::scrub`.
pub(super) fn scrub_echo(text: String, key: &str) -> String {
    if key.is_empty() {
        return text;
    }
    let mut matches = text
        .char_indices()
        .map(|(start, _)| start)
        .filter(|&start| text[start..].starts_with(key));
    let Some(mut first) = matches.next() else {
        return text;
    };
    let mut end = first + key.len();
    let mut cursor = 0;
    let mut scrubbed = String::with_capacity(text.len());
    for start in matches {
        if start > end {
            scrubbed.push_str(&text[cursor..first]);
            scrubbed.push_str("<redacted>");
            cursor = end;
            first = start;
        }
        end = start + key.len();
    }
    scrubbed.push_str(&text[cursor..first]);
    scrubbed.push_str("<redacted>");
    scrubbed.push_str(&text[end..]);
    scrubbed
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    use reqwest::header::{HeaderMap, HeaderValue};
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    #[test]
    fn scrub_echo_redacts_repeated_adjacent_and_overlapping_occurrences() {
        const KEY: &str = "synthetic-openai-echo-sentinel";
        let text = format!("error: key {KEY} rejected; echo={KEY}{KEY}.");
        assert_eq!(
            scrub_echo(text, KEY),
            "error: key <redacted> rejected; echo=<redacted>."
        );
        assert_eq!(scrub_echo("x ababab y".into(), "abab"), "x <redacted> y");
        assert_eq!(scrub_echo("nothing to see".into(), KEY), "nothing to see");
    }

    #[test]
    fn refused_access_display_never_echoes_the_key() {
        const MARKER: &str = "synthetic-echo-marker";
        for status in [StatusCode::UNAUTHORIZED, StatusCode::FORBIDDEN] {
            let error = OpenAiProvider::map_status_code(
                status,
                &HeaderMap::new(),
                format!("denied {MARKER} {MARKER}"),
                MARKER,
            );
            assert!(!error.to_string().contains(MARKER));
            if status == StatusCode::FORBIDDEN {
                assert_eq!(
                    error.to_string(),
                    "HTTP 403 error: denied <redacted> <redacted>"
                );
            }
        }
    }

    #[test]
    fn maps_401_status_to_authentication_failed() {
        let err = OpenAiProvider::map_status_code(
            StatusCode::UNAUTHORIZED,
            &HeaderMap::new(),
            "body".into(),
            "test-key",
        );
        assert!(matches!(err, LlmError::AuthenticationFailed));
    }

    #[test]
    fn maps_429_status_to_rate_limited_with_retry_after() {
        let mut headers = HeaderMap::new();
        headers.insert(header::RETRY_AFTER, HeaderValue::from_static("7"));

        let err = OpenAiProvider::map_status_code(
            StatusCode::TOO_MANY_REQUESTS,
            &headers,
            "body".into(),
            "test-key",
        );
        assert!(matches!(
            err,
            LlmError::RateLimited {
                retry_after_secs: Some(7)
            }
        ));
    }

    #[test]
    fn maps_429_insufficient_quota_body_to_quota_exhausted() {
        let body = r#"{"error":{"message":"You exceeded your current quota, please check your plan and billing details.","type":"insufficient_quota","param":null,"code":"insufficient_quota"}}"#;
        let err = OpenAiProvider::map_status_code(
            StatusCode::TOO_MANY_REQUESTS,
            &HeaderMap::new(),
            body.into(),
            "test-key",
        );
        match err {
            LlmError::QuotaExhausted { description } => {
                assert!(description.contains("exceeded your current quota"));
            }
            other => panic!("expected QuotaExhausted, got {other:?}"),
        }
    }

    #[test]
    fn maps_429_rate_limit_body_to_rate_limited() {
        let body = r#"{"error":{"message":"Rate limit reached for gpt-5.4-mini","type":"requests","param":null,"code":"rate_limit_exceeded"}}"#;
        let err = OpenAiProvider::map_status_code(
            StatusCode::TOO_MANY_REQUESTS,
            &HeaderMap::new(),
            body.into(),
            "test-key",
        );
        assert!(matches!(
            err,
            LlmError::RateLimited {
                retry_after_secs: None
            }
        ));
    }

    #[test]
    fn maps_429_unparseable_body_to_rate_limited() {
        let err = OpenAiProvider::map_status_code(
            StatusCode::TOO_MANY_REQUESTS,
            &HeaderMap::new(),
            "<html>not json</html>".into(),
            "test-key",
        );
        assert!(matches!(
            err,
            LlmError::RateLimited {
                retry_after_secs: None
            }
        ));
    }

    #[test]
    fn maps_500_status_to_http_error() {
        let err = OpenAiProvider::map_status_code(
            StatusCode::INTERNAL_SERVER_ERROR,
            &HeaderMap::new(),
            "oops".into(),
            "test-key",
        );
        assert!(matches!(err, LlmError::Http { status: 500, body } if body == "oops"));
    }

    #[test]
    fn both_reply_errors_scrub_the_key() {
        let marker = "synthetic-echo-marker";
        for error in [
            LlmError::UnreadableReply {
                detail: marker.into(),
            },
            LlmError::InvalidResponse {
                detail: marker.into(),
            },
        ] {
            let error = OpenAiProvider::scrub_reply_error(error, marker);
            assert!(!error.to_string().contains(marker));
            assert!(error.to_string().contains("<redacted>"));
        }
    }

    #[tokio::test]
    async fn network_errors_map_to_network_variant() {
        let client = reqwest::Client::new();
        let err = client.get("http://127.0.0.1:1").send().await.unwrap_err();

        let mapped = OpenAiProvider::map_reqwest_error(err, "test-key");
        assert!(matches!(mapped, LlmError::Network { .. }));
    }

    #[tokio::test]
    async fn timeout_errors_translate_to_llm_timeout() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/v1/chat/completions"))
            .respond_with(ResponseTemplate::new(200).set_delay(Duration::from_millis(200)))
            .mount(&server)
            .await;

        let client = reqwest::Client::builder()
            .timeout(Duration::from_millis(20))
            .build()
            .unwrap();

        let err = client
            .post(format!("{}/v1/chat/completions", server.uri()))
            .send()
            .await
            .unwrap_err();
        let err = OpenAiProvider::map_reqwest_error(err, "test-key");
        assert!(matches!(err, LlmError::Timeout));
    }
}
