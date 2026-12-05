//! Unit tests of the OpenAI-compatible client: framing, parsing, retries, budgets.

use std::sync::Arc;
use std::time::Duration;

use serde_json::{json, Value};

use crate::client::{ChatClient, ChatRequest, LlmStatus, Message};
use crate::config::{ProviderConfig, ReasoningEffort, TokenBudgetConfig};
use crate::http::{MockResponse, MockTransport, TransportError};

fn provider() -> ProviderConfig {
    ProviderConfig {
        base_url: "http://127.0.0.1:9/v1".to_string(),
        model: "test-model".to_string(),
        api_key: "test-key".to_string(),
        request_timeout_ms: 100,
        max_attempts: 3,
        retry_backoff_ms: 1,
        ..ProviderConfig::default()
    }
}

fn request() -> ChatRequest {
    ChatRequest::tool_calls(
        vec![Message::system("system"), Message::user("observation")],
        0.0,
        128,
    )
}

fn completion(calls: &[(&str, &str)]) -> String {
    let tool_calls: Vec<Value> = calls
        .iter()
        .map(|(name, arguments)| {
            json!({
                "id": format!("call_{name}"),
                "type": "function",
                "function": {"name": name, "arguments": arguments}
            })
        })
        .collect();

    json!({
        "choices": [{"message": {"role": "assistant", "content": null, "tool_calls": tool_calls}}],
        "usage": {"prompt_tokens": 120, "completion_tokens": 30, "total_tokens": 150}
    })
    .to_string()
}

#[test]
fn a_reply_is_parsed_into_tool_calls_and_usage() {
    let transport = Arc::new(MockTransport::new(vec![MockResponse::json(completion(&[
        ("move", r#"{"unit":1,"to":[20,21]}"#),
        ("end_turn", "{}"),
    ]))]));
    let mut client = ChatClient::new(provider(), transport.clone());
    let outcome = client.complete(&request(), 400);

    assert_eq!(outcome.status, LlmStatus::Ok);
    assert_eq!(outcome.attempts, 1);
    assert_eq!(outcome.tool_calls.len(), 2);
    assert_eq!(outcome.tool_calls[0].name, "move");
    assert_eq!(
        outcome.tool_calls[0].arguments,
        r#"{"unit":1,"to":[20,21]}"#
    );
    assert_eq!(outcome.usage.prompt_tokens, 120);
    assert_eq!(client.stats().reported_input_tokens, 120);
    assert_eq!(client.stats().reported_output_tokens, 30);
    assert_eq!(client.stats().estimated_input_tokens, 400);

    let sent = &transport.requests()[0];
    let body: Value = serde_json::from_str(&sent.body).expect("the request body is JSON");

    assert_eq!(body["model"], "test-model");
    assert_eq!(body["temperature"], 0.0);
    assert_eq!(body["max_tokens"], 128);
    assert_eq!(body["messages"][0]["role"], "system");
    assert_eq!(body["messages"][1]["content"], "observation");
    assert!(body["tools"]
        .as_array()
        .is_some_and(|tools| !tools.is_empty()));
    assert_eq!(body["tool_choice"], "auto");
    assert_eq!(body["stream"], false);
    assert!(sent
        .headers
        .iter()
        .any(|(name, value)| name == "Authorization" && value == "Bearer test-key"));
}

#[test]
fn plain_text_content_is_kept_for_the_chat_path() {
    let body = json!({
        "choices": [{"message": {"role": "assistant", "content": "nice weather today"}}]
    })
    .to_string();
    let transport = Arc::new(MockTransport::new(vec![MockResponse::json(body)]));
    let mut client = ChatClient::new(provider(), transport);
    let outcome = client.complete(&request(), 10);

    assert_eq!(outcome.status, LlmStatus::Ok);
    assert_eq!(outcome.content.as_deref(), Some("nice weather today"));
    assert!(outcome.tool_calls.is_empty());
}

/// A thinking-mode request: `thinking` + `reasoning_effort`, no `temperature`.
#[test]
fn thinking_is_requested_and_reasoning_content_is_parsed() {
    let body = json!({
        "choices": [{"message": {
            "role": "assistant",
            "content": null,
            "reasoning_content": "the tank should move east",
            "tool_calls": [{
                "id": "call_end",
                "type": "function",
                "function": {"name": "end_turn", "arguments": "{}"}
            }]
        }}],
        "usage": {
            "prompt_tokens": 120,
            "completion_tokens": 60,
            "total_tokens": 180,
            "completion_tokens_details": {"reasoning_tokens": 45}
        }
    })
    .to_string();
    let transport = Arc::new(MockTransport::new(vec![MockResponse::json(body)]));
    let mut client = ChatClient::new(provider(), transport.clone());
    let outcome = client.complete(&request().with_thinking(ReasoningEffort::High), 400);

    assert_eq!(outcome.status, LlmStatus::Ok);
    assert_eq!(
        outcome.reasoning.as_deref(),
        Some("the tank should move east")
    );
    assert!(!outcome.reasoning_truncated);
    assert!(!outcome.reasoning_over_budget);
    assert_eq!(outcome.usage.reasoning_tokens, 45);
    assert_eq!(client.stats().reported_reasoning_tokens, 45);

    let sent: Value =
        serde_json::from_str(&transport.requests()[0].body).expect("the request body is JSON");

    assert_eq!(sent["thinking"]["type"], "enabled");
    assert_eq!(sent["reasoning_effort"], "high");
    assert!(
        sent.get("temperature").is_none(),
        "thinking mode ignores the sampler, so it is not sent"
    );
    assert_eq!(sent["max_tokens"], 128);
}

/// Without `show_reasoning` the wire carries no thinking directive and a trace the
/// provider returns anyway is dropped (owner decision 2026-12-02).
#[test]
fn a_plain_request_sends_no_thinking_and_ignores_the_trace() {
    let body = json!({
        "choices": [{"message": {
            "role": "assistant",
            "content": null,
            "reasoning_content": "a reasoner model always answers with a trace",
            "tool_calls": [{
                "id": "call_end",
                "type": "function",
                "function": {"name": "end_turn", "arguments": "{}"}
            }]
        }}]
    })
    .to_string();
    let transport = Arc::new(MockTransport::new(vec![MockResponse::json(body)]));
    let mut client = ChatClient::new(provider(), transport.clone());
    let outcome = client.complete(&request(), 10);

    assert_eq!(outcome.status, LlmStatus::Ok);
    assert!(
        outcome.reasoning.is_none(),
        "the trace is not diagnostics of a slot that did not ask for it"
    );

    let sent: Value =
        serde_json::from_str(&transport.requests()[0].body).expect("the request body is JSON");

    assert!(sent.get("thinking").is_none());
    assert!(sent.get("reasoning_effort").is_none());
    assert_eq!(sent["temperature"], 0.0, "§5.3 keeps temperature");
}

/// A provider that sends a trace but no reasoning-token detail still gets a usable
/// counter: the adapter estimates it (4 characters per token).
#[test]
fn the_reasoning_token_estimate_covers_a_provider_without_the_detail() {
    let body = json!({
        "choices": [{"message": {
            "role": "assistant",
            "content": null,
            "reasoning_content": "12345678"
        }}]
    })
    .to_string();
    let transport = Arc::new(MockTransport::new(vec![MockResponse::json(body)]));
    let mut client = ChatClient::new(provider(), transport);
    let outcome = client.complete(&request().with_thinking(ReasoningEffort::Low), 10);

    assert_eq!(outcome.usage.reasoning_tokens, 2);
}

/// The per-turn reasoning budget refuses the next call of the turn (no request).
#[test]
fn the_reasoning_budget_refuses_the_next_call_of_the_turn() {
    let body = json!({
        "choices": [{"message": {
            "role": "assistant",
            "content": null,
            "reasoning_content": "a long chain of thought",
            "tool_calls": [{
                "id": "call_end",
                "type": "function",
                "function": {"name": "end_turn", "arguments": "{}"}
            }]
        }}],
        "usage": {
            "prompt_tokens": 10,
            "completion_tokens": 20,
            "total_tokens": 30,
            "completion_tokens_details": {"reasoning_tokens": 12}
        }
    })
    .to_string();
    let transport = Arc::new(MockTransport::new(vec![MockResponse::json(body)]));
    let mut client =
        ChatClient::new(provider(), transport.clone()).with_budget(TokenBudgetConfig {
            max_input_tokens_per_turn: 1_000,
            max_input_tokens_match: 10_000,
            max_calls_per_match: 10,
            max_reasoning_tokens_per_turn: 10,
        });
    let request = request().with_thinking(ReasoningEffort::High);

    let first = client.complete(&request, 100);

    assert_eq!(first.status, LlmStatus::Ok);
    assert!(
        first.reasoning_over_budget,
        "12 reasoning tokens overrun the 10-token turn budget"
    );
    assert_eq!(client.budget_state().turn_reasoning_tokens, 12);

    let second = client.complete(&request, 100);

    assert_eq!(second.status, LlmStatus::BudgetExhausted);
    assert_eq!(second.attempts, 0);
    assert_eq!(
        transport.request_count(),
        1,
        "the turn's reasoning budget is spent: no second request"
    );
}

#[test]
fn reasoning_truncation_respects_the_limit_and_marks_the_cut() {
    let (short, cut) = crate::client::truncate_reasoning("short trace", 16);

    assert_eq!(short, "short trace");
    assert!(!cut);

    let (long, cut) = crate::client::truncate_reasoning(&"x".repeat(400), 16);

    assert!(cut);
    assert_eq!(
        long.chars().count(),
        16 * crate::client::REASONING_CHARS_PER_TOKEN
    );
    assert!(long.ends_with('…'));

    let (unlimited, cut) = crate::client::truncate_reasoning(&"y".repeat(10), 0);

    assert_eq!(unlimited, "y".repeat(10));
    assert!(!cut, "0 means no separate reasoning limit");
}

#[test]
fn a_rate_limited_provider_is_retried_then_succeeds() {
    let transport = Arc::new(MockTransport::new(vec![
        MockResponse::status(429, "{\"error\":{\"message\":\"slow down\"}}"),
        MockResponse::status(429, "{}"),
        MockResponse::json(completion(&[("end_turn", "{}")])),
    ]));
    let mut client = ChatClient::new(provider(), transport.clone());
    let outcome = client.complete(&request(), 100);

    assert_eq!(outcome.status, LlmStatus::Ok);
    assert_eq!(outcome.attempts, 3);
    assert_eq!(client.stats().retries, 2);
    assert_eq!(transport.request_count(), 3);
}

#[test]
fn a_permanent_rate_limit_ends_as_rate_limited() {
    let transport = Arc::new(MockTransport::new(vec![
        MockResponse::status(429, "{}"),
        MockResponse::status(429, "{}"),
        MockResponse::status(429, "{}"),
    ]));
    let mut client = ChatClient::new(provider(), transport.clone());
    let outcome = client.complete(&request(), 100);

    assert_eq!(outcome.status, LlmStatus::RateLimited);
    assert_eq!(outcome.attempts, 3);
    assert!(outcome.status.triggers_fallback());
    assert_eq!(client.stats().failures, 1);
}

#[test]
fn a_server_error_is_retried() {
    let transport = Arc::new(MockTransport::new(vec![
        MockResponse::status(503, "busy"),
        MockResponse::json(completion(&[("end_turn", "{}")])),
    ]));
    let mut client = ChatClient::new(provider(), transport.clone());
    let outcome = client.complete(&request(), 100);

    assert_eq!(outcome.status, LlmStatus::Ok);
    assert_eq!(outcome.attempts, 2);
}

#[test]
fn an_authentication_error_is_not_retried() {
    let transport = Arc::new(MockTransport::new(vec![MockResponse::status(
        401, "denied",
    )]));
    let mut client = ChatClient::new(provider(), transport.clone());
    let outcome = client.complete(&request(), 100);

    assert_eq!(outcome.status, LlmStatus::Error);
    assert_eq!(outcome.attempts, 1, "a retry cannot fix the key");
    assert_eq!(transport.request_count(), 1);
}

#[test]
fn a_transport_timeout_ends_as_timeout() {
    let transport = MockTransport::default();

    for _ in 0..3 {
        transport.push_error(TransportError::Timeout);
    }

    let transport = Arc::new(transport);
    let mut client = ChatClient::new(provider(), transport.clone());
    let outcome = client.complete(&request(), 100);

    assert_eq!(outcome.status, LlmStatus::Timeout);
    assert_eq!(outcome.attempts, 3);
    assert!(outcome.status.triggers_fallback());
}

#[test]
fn an_unparsable_body_is_retried_then_reported() {
    let transport = Arc::new(MockTransport::new(vec![
        MockResponse::json("not json at all"),
        MockResponse::json("{\"choices\":[]}"),
        MockResponse::json("{}"),
    ]));
    let mut client = ChatClient::new(provider(), transport.clone());
    let outcome = client.complete(&request(), 100);

    assert_eq!(outcome.status, LlmStatus::MalformedResponse);
    assert_eq!(outcome.attempts, 3);
    assert_eq!(client.stats().retries, 2);
    assert!(!outcome.detail.is_empty());
}

#[test]
fn a_provider_error_object_is_an_error() {
    let transport = Arc::new(MockTransport::new(vec![MockResponse::json(
        json!({"error": {"message": "model not found"}}).to_string(),
    )]));
    let mut client = ChatClient::new(provider(), transport.clone());
    let outcome = client.complete(&request(), 100);

    assert_eq!(outcome.status, LlmStatus::Error);
    assert_eq!(
        outcome.attempts, 1,
        "a provider error is not malformed JSON"
    );
    assert!(
        outcome.detail.contains("model not found"),
        "{}",
        outcome.detail
    );
    assert_eq!(transport.request_count(), 1);
}

#[test]
fn the_turn_budget_refuses_an_oversized_prompt_without_a_request() {
    let transport = Arc::new(MockTransport::new(vec![MockResponse::json(
        completion(&[]),
    )]));
    let mut client =
        ChatClient::new(provider(), transport.clone()).with_budget(TokenBudgetConfig {
            max_input_tokens_per_turn: 100,
            max_input_tokens_match: 1_000,
            max_calls_per_match: 10,
            max_reasoning_tokens_per_turn: 0,
        });
    let outcome = client.complete(&request(), 101);

    assert_eq!(outcome.status, LlmStatus::BudgetExhausted);
    assert_eq!(outcome.attempts, 0);
    assert_eq!(transport.request_count(), 0, "no tokens may be spent");
}

#[test]
fn the_match_budget_stops_the_calls() {
    let transport = Arc::new(MockTransport::new(vec![
        MockResponse::json(completion(&[("end_turn", "{}")])),
        MockResponse::json(completion(&[("end_turn", "{}")])),
    ]));
    let mut client =
        ChatClient::new(provider(), transport.clone()).with_budget(TokenBudgetConfig {
            max_input_tokens_per_turn: 100,
            max_input_tokens_match: 150,
            max_calls_per_match: 10,
            max_reasoning_tokens_per_turn: 0,
        });

    let first = client.complete(&request(), 100);

    assert_eq!(first.status, LlmStatus::Ok);
    assert_eq!(client.budget_state().match_input_tokens, 100);

    client.begin_turn();
    let second = client.complete(&request(), 100);

    assert_eq!(second.status, LlmStatus::BudgetExhausted);
    assert_eq!(transport.request_count(), 1);

    // A new turn replenishes only the per-turn budget, never the match one.
    client.begin_turn();
    assert_eq!(client.budget_state().turn_input_tokens, 0);
    assert_eq!(client.budget_state().match_input_tokens, 100);
}

#[test]
fn the_backoff_grows_exponentially_and_is_capped() {
    let provider = ProviderConfig {
        retry_backoff_ms: 10,
        request_timeout_ms: 25,
        ..ProviderConfig::default()
    };
    let policy = crate::client::RetryPolicy::of(&provider);

    assert_eq!(policy.max_attempts, 3);
    assert_eq!(policy.backoff_for(1), Duration::from_millis(10));
    assert_eq!(policy.backoff_for(2), Duration::from_millis(20));
    assert_eq!(
        policy.backoff_for(3),
        Duration::from_millis(25),
        "capped by the request timeout"
    );
    assert_eq!(
        crate::client::RetryPolicy::of(&ProviderConfig {
            max_attempts: 0,
            ..ProviderConfig::default()
        })
        .max_attempts,
        1,
        "at least one attempt"
    );
}

#[test]
fn every_status_has_a_log_word_and_the_ladder_bit() {
    for status in [
        LlmStatus::Ok,
        LlmStatus::Timeout,
        LlmStatus::RateLimited,
        LlmStatus::Error,
        LlmStatus::MalformedResponse,
        LlmStatus::BudgetExhausted,
    ] {
        assert!(!status.as_str().is_empty());
    }

    assert!(!LlmStatus::Ok.triggers_fallback());
    assert!(!LlmStatus::MalformedResponse.triggers_fallback());
    assert!(LlmStatus::Timeout.triggers_fallback());
    assert!(LlmStatus::RateLimited.triggers_fallback());
    assert!(LlmStatus::Error.triggers_fallback());
    assert!(LlmStatus::BudgetExhausted.triggers_fallback());
}
