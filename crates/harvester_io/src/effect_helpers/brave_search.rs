//! One request to the Brave search service, with the key kept out of every error.

use std::io::Read;

use harvester_engine::FetchSettings;
use reqwest::blocking::Client;
use reqwest::header::{HeaderValue, ACCEPT};

use crate::credentials::{scrub, ApiKey};

pub(crate) const BRAVE_NEWS_API_URL: &str = "https://api.search.brave.com/res/v1/news/search";

pub(crate) const MAX_BRAVE_RESPONSE_BYTES: usize = 2 * 1024 * 1024;

/// Brave refusals name the account action a person can take, since every
/// later source in the run fails the same way.
fn brave_http_error(status: reqwest::StatusCode) -> String {
    let hint = match status.as_u16() {
        429 => "rate-limited",
        402 => "check the Brave plan and billing",
        401 | 403 => "check the Brave API key",
        _ => "error",
    };
    format!("Brave API HTTP {status} ({hint})")
}

fn brave_refusal(mut response: reqwest::blocking::Response, key: &ApiKey) -> String {
    const MAX_ERROR_BYTES: u64 = 4096;
    const MAX_DETAIL_CHARS: usize = 200;
    let message = brave_http_error(response.status());
    let mut body = Vec::new();
    if response
        .by_ref()
        .take(MAX_ERROR_BYTES + 1)
        .read_to_end(&mut body)
        .is_err()
        || body.len() as u64 > MAX_ERROR_BYTES
    {
        return message;
    }
    let detail = String::from_utf8_lossy(&body);
    let scrubbed = scrub(&detail, key);
    let single_line = scrubbed.split_whitespace().collect::<Vec<_>>().join(" ");
    let excerpt: String = single_line.chars().take(MAX_DETAIL_CHARS).collect();
    let detail = excerpt.trim_end();
    if detail.is_empty() {
        message
    } else {
        format!("{message}: {detail}")
    }
}

pub(crate) fn fetch_brave_results_with_url(
    base_url: &str,
    query: &str,
    api_key: &ApiKey,
    count: Option<usize>,
    freshness: Option<&str>,
    fetch_settings: &FetchSettings,
) -> Result<Vec<u8>, String> {
    let client = Client::builder()
        .connect_timeout(fetch_settings.connect_timeout)
        .timeout(fetch_settings.request_timeout)
        .user_agent(fetch_settings.user_agent.clone())
        .build()
        .map_err(|err| scrub(&err.to_string(), api_key))?;

    let mut url = reqwest::Url::parse(base_url).map_err(|err| scrub(&err.to_string(), api_key))?;
    url.query_pairs_mut().append_pair("q", query);
    if let Some(c) = count {
        url.query_pairs_mut().append_pair("count", &c.to_string());
    }
    if let Some(f) = freshness {
        url.query_pairs_mut().append_pair("freshness", f);
    }

    let mut subscription_token =
        HeaderValue::from_str(api_key.expose()).map_err(|err| scrub(&err.to_string(), api_key))?;
    subscription_token.set_sensitive(true);
    let mut response = client
        .get(url)
        .header("X-Subscription-Token", subscription_token)
        .header(ACCEPT, "application/json")
        .send()
        .map_err(|err| scrub(&err.to_string(), api_key))?;

    if !response.status().is_success() {
        return Err(brave_refusal(response, api_key));
    }

    let mut buffer = Vec::new();
    let mut chunk = [0u8; 8192];
    let mut total = 0;
    loop {
        let read = response
            .read(&mut chunk)
            .map_err(|err| scrub(&err.to_string(), api_key))?;
        if read == 0 {
            break;
        }
        total += read;
        if total > MAX_BRAVE_RESPONSE_BYTES {
            return Err(format!(
                "Brave API response exceeded {} bytes",
                MAX_BRAVE_RESPONSE_BYTES
            ));
        }
        buffer.extend_from_slice(&chunk[..read]);
    }

    Ok(buffer)
}

#[cfg(test)]
mod tests {
    use super::super::test_support::{default_settings, synthetic_key};
    use super::*;
    use wiremock::matchers::{header, method, query_param};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    // wiremock 0.6 is async; reqwest blocking must run in spawn_blocking
    // to avoid nesting a blocking runtime inside a tokio runtime.
    async fn fetch(
        server: &MockServer,
        query: &'static str,
        key: &'static str,
        count: Option<usize>,
        freshness: Option<&'static str>,
    ) -> Result<Vec<u8>, String> {
        let uri = server.uri();
        tokio::task::spawn_blocking(move || {
            fetch_brave_results_with_url(
                &uri,
                query,
                &synthetic_key(key),
                count,
                freshness,
                &default_settings(),
            )
        })
        .await
        .unwrap()
    }

    #[tokio::test]
    async fn fetch_sends_auth_header_and_query_param() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(header("X-Subscription-Token", "test-key"))
            .and(header("Accept", "application/json"))
            .and(query_param("q", "AI chips"))
            .respond_with(ResponseTemplate::new(200).set_body_bytes(br#"{"results":[]}"#))
            .mount(&server)
            .await;

        let result = fetch(&server, "AI chips", "test-key", None, None).await;
        assert!(result.is_ok());
    }

    #[tokio::test]
    async fn fetch_includes_count_param_when_provided() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(query_param("count", "20"))
            .respond_with(ResponseTemplate::new(200).set_body_bytes(br#"{"results":[]}"#))
            .mount(&server)
            .await;

        let result = fetch(&server, "q", "key", Some(20), None).await;
        assert!(result.is_ok());
    }

    #[tokio::test]
    async fn fetch_includes_freshness_param_when_provided() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(query_param("freshness", "pd"))
            .respond_with(ResponseTemplate::new(200).set_body_bytes(br#"{"results":[]}"#))
            .mount(&server)
            .await;

        let result = fetch(&server, "q", "key", None, Some("pd")).await;
        assert!(result.is_ok());
    }

    #[tokio::test]
    async fn fetch_maps_429_to_rate_limit_error() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(429))
            .mount(&server)
            .await;

        let err = fetch(&server, "q", "key", None, None).await.unwrap_err();
        assert!(
            err.contains("rate-limited"),
            "expected 'rate-limited' in: {err}"
        );
    }

    #[tokio::test]
    async fn fetch_maps_401_to_error() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(401))
            .mount(&server)
            .await;

        let err = fetch(&server, "q", "key", None, None).await.unwrap_err();
        assert!(err.contains("401"), "expected 401 in: {err}");
    }

    #[tokio::test]
    async fn fetch_maps_402_to_billing_hint() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(402))
            .mount(&server)
            .await;

        let err = fetch(&server, "q", "key", None, None).await.unwrap_err();
        assert_eq!(
            err,
            "Brave API HTTP 402 Payment Required (check the Brave plan and billing)"
        );
    }
}
