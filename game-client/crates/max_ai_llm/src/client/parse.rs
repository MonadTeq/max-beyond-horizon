//! Parsing an OpenAI-compatible completion: tool calls, usage and error bodies.
//!
//! Split from `client` under HR-2.2; behaviour-neutral.

use super::*;

/// A parsed successful reply.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct ParsedCompletion {
    pub(super) tool_calls: Vec<ToolCall>,
    pub(super) content: Option<String>,
    pub(super) reasoning: Option<String>,
    pub(super) usage: Usage,
}

/// Parses `choices[0].message` of an OpenAI-compatible completion.
pub(super) fn parse_completion(body: &str) -> Result<ParsedCompletion, String> {
    let value: Value =
        serde_json::from_str(body).map_err(|error| format!("the reply is not JSON: {error}"))?;

    if let Some(error) = value.get("error") {
        let message = error
            .get("message")
            .and_then(Value::as_str)
            .unwrap_or("provider error");

        return Err(format!("provider error: {message}"));
    }

    let choices = value
        .get("choices")
        .and_then(Value::as_array)
        .ok_or_else(|| "the reply has no choices".to_string())?;
    let choice = choices
        .first()
        .ok_or_else(|| "the reply has an empty choices array".to_string())?;
    let message = choice
        .get("message")
        .ok_or_else(|| "the choice has no message".to_string())?;

    let mut tool_calls = Vec::new();

    if let Some(calls) = message.get("tool_calls").and_then(Value::as_array) {
        for (index, call) in calls.iter().enumerate() {
            let function = call
                .get("function")
                .ok_or_else(|| format!("tool call {index} has no function"))?;
            let name = function
                .get("name")
                .and_then(Value::as_str)
                .ok_or_else(|| format!("tool call {index} has no function name"))?;
            let arguments = match function.get("arguments") {
                Some(Value::String(text)) => text.clone(),
                Some(other) => other.to_string(),
                None => "{}".to_string(),
            };
            let id = call
                .get("id")
                .and_then(Value::as_str)
                .map(str::to_string)
                .unwrap_or_else(|| format!("call_{index}"));

            tool_calls.push(ToolCall {
                id,
                name: name.to_string(),
                arguments,
            });
        }
    }

    let content = message
        .get("content")
        .and_then(Value::as_str)
        .filter(|text| !text.trim().is_empty())
        .map(str::to_string);

    // `reasoning_content` is the thinking-mode trace of DeepSeek (and of any
    // OpenAI-compatible provider that follows it). It is DIAGNOSTICS: the commands of
    // a reply come from `tool_calls` only (owner decision 2026-12-02).
    let reasoning = message
        .get("reasoning_content")
        .and_then(Value::as_str)
        .filter(|text| !text.trim().is_empty())
        .map(str::to_string);

    let mut usage = Usage {
        prompt_tokens: usage_field(&value, "prompt_tokens"),
        completion_tokens: usage_field(&value, "completion_tokens"),
        total_tokens: usage_field(&value, "total_tokens"),
        reasoning_tokens: 0,
    };

    // DeepSeek reports the thinking tokens inside `completion_tokens`; older and
    // proxy implementations put the counter at `usage.reasoning_tokens`. When neither
    // is present but a trace arrived, a local estimate keeps the budget honest.
    usage.reasoning_tokens =
        usage_detail_field(&value, "completion_tokens_details", "reasoning_tokens")
            .max(usage_field(&value, "reasoning_tokens"))
            .max(estimate_reasoning_tokens(reasoning.as_deref()));

    Ok(ParsedCompletion {
        tool_calls,
        content,
        reasoning,
        usage,
    })
}

/// `usage.<details>.<field>` of a reply.
fn usage_detail_field(value: &Value, details: &str, field: &str) -> u32 {
    value
        .get("usage")
        .and_then(|usage| usage.get(details))
        .and_then(|details| details.get(field))
        .and_then(Value::as_u64)
        .and_then(|value| u32::try_from(value).ok())
        .unwrap_or(0)
}

/// Local token estimate of a reasoning trace, used when the provider omits the
/// counter: four characters per token, rounded up (the same heuristic as
/// [`crate::prompt::estimate_tokens`]).
fn estimate_reasoning_tokens(trace: Option<&str>) -> u32 {
    let Some(trace) = trace else {
        return 0;
    };

    let characters = trace.chars().count();

    u32::try_from(characters.div_ceil(REASONING_CHARS_PER_TOKEN)).unwrap_or(u32::MAX)
}

fn usage_field(value: &Value, field: &str) -> u32 {
    value
        .get("usage")
        .and_then(|usage| usage.get(field))
        .and_then(Value::as_u64)
        .and_then(|value| u32::try_from(value).ok())
        .unwrap_or(0)
}

/// The `{"error": {"message": …}}` document a provider may answer with, if any.
pub(super) fn provider_error(body: &str) -> Option<String> {
    let value: Value = serde_json::from_str(body).ok()?;
    let error = value.get("error")?;
    let message = error
        .get("message")
        .and_then(Value::as_str)
        .unwrap_or("the provider reported an error");

    Some(format!("provider error: {message}"))
}

/// A bounded, control-free excerpt of a provider error body (logs).
pub(super) fn snippet(body: &str) -> String {
    let text: String = body
        .chars()
        .filter(|character| !character.is_control())
        .take(160)
        .collect();

    text.trim().to_string()
}
