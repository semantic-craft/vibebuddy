use sonori_contract::SummaryProvider;

use super::types::SummaryCompletionEnvelope;

fn build_chat_messages(
    system_role: &str,
    system_prompt: Option<&str>,
    user_prompt: &str,
) -> Vec<serde_json::Value> {
    let mut messages = Vec::with_capacity(2);
    if let Some(sys) = system_prompt {
        messages.push(serde_json::json!({ "role": system_role, "content": sys }));
    }
    messages.push(serde_json::json!({ "role": "user", "content": user_prompt }));
    messages
}

pub fn build_summary_http_request(
    provider: SummaryProvider,
    api_key: &str,
    prompt: &str,
) -> (String, Vec<(String, String)>, Vec<u8>) {
    build_summary_http_request_with_model(provider, api_key, prompt, None)
}

pub fn build_summary_http_request_with_model(
    provider: SummaryProvider,
    api_key: &str,
    prompt: &str,
    model_override: Option<&str>,
) -> (String, Vec<(String, String)>, Vec<u8>) {
    let (system_prompt, user_prompt) = crate::briefing::split_editorial_prompt(prompt);
    let custom_model = model_override.map(str::trim).filter(|v| !v.is_empty());
    match provider {
        SummaryProvider::Gemini => {
            let url = "https://generativelanguage.googleapis.com/v1/interactions".to_string();
            let headers = vec![
                ("x-goog-api-key".to_string(), api_key.to_string()),
                ("Api-Revision".to_string(), "2026-05-20".to_string()),
                ("Content-Type".to_string(), "application/json".to_string()),
            ];
            let mut body = serde_json::json!({
                "model": custom_model.unwrap_or("gemini-3.5-flash-lite"),
                "store": false,
                "stream": false,
                "generation_config": {
                    "thinking_level": "low",
                    "max_output_tokens": 1024
                },
                "input": user_prompt
            });
            if let Some(sys) = system_prompt {
                body["system_instruction"] = serde_json::Value::String(sys.to_string());
            }
            (url, headers, serde_json::to_vec(&body).unwrap_or_default())
        }
        other => {
            let (url, default_model) = match other {
                SummaryProvider::Qwen => (
                    "https://dashscope.aliyuncs.com/compatible-mode/v1/chat/completions",
                    "qwen-turbo",
                ),
                SummaryProvider::Openai => (
                    "https://api.openai.com/v1/chat/completions",
                    "gpt-5.6-luna",
                ),
                SummaryProvider::Deepseek => (
                    "https://api.deepseek.com/chat/completions",
                    "deepseek-flash",
                ),
                SummaryProvider::Gemini => unreachable!(),
            };
            let model = custom_model.unwrap_or(default_model);
            let headers = vec![
                ("Authorization".to_string(), format!("Bearer {api_key}")),
                ("Content-Type".to_string(), "application/json".to_string()),
            ];
            let sys_role = if other == SummaryProvider::Openai {
                "developer"
            } else {
                "system"
            };
            let messages = build_chat_messages(sys_role, system_prompt, user_prompt);
            let is_reasoning = other == SummaryProvider::Openai
                && (model.starts_with("gpt-5")
                    || model.starts_with("o1")
                    || model.starts_with("o3")
                    || model.starts_with("o4"));
            let body = if other == SummaryProvider::Deepseek {
                serde_json::json!({
                    "model": model,
                    "messages": messages,
                    "thinking": { "type": "disabled" },
                    "temperature": 0.7
                })
            } else if other == SummaryProvider::Openai && is_reasoning {
                serde_json::json!({
                    "model": model,
                    "messages": messages,
                    "store": false,
                    "reasoning_effort": "low",
                    "max_completion_tokens": 1024
                })
            } else if other == SummaryProvider::Openai {
                serde_json::json!({
                    "model": model,
                    "messages": messages,
                    "store": false,
                    "temperature": 0.7
                })
            } else {
                serde_json::json!({
                    "model": model,
                    "messages": messages,
                    "temperature": 0.7
                })
            };
            (
                url.to_string(),
                headers,
                serde_json::to_vec(&body).unwrap_or_default(),
            )
        }
    }
}

fn collect_text_items(items: &[serde_json::Value]) -> String {
    items
        .iter()
        .filter(|item| item.get("type").and_then(|v| v.as_str()) == Some("text"))
        .filter_map(|item| item.get("text").and_then(|v| v.as_str()))
        .collect()
}

fn extract_interactions_text(val: &serde_json::Value) -> Option<String> {
    if let Some(steps) = val.get("steps").and_then(|v| v.as_array()) {
        let chunks: Vec<String> = steps
            .iter()
            .filter(|s| s.get("type").and_then(|v| v.as_str()) == Some("model_output"))
            .filter_map(|s| s.get("content").and_then(|v| v.as_array()))
            .map(|items| collect_text_items(items))
            .filter(|t| !t.trim().is_empty())
            .collect();
        if !chunks.is_empty() {
            return Some(chunks.join("\n"));
        }
    }
    val.get("outputs")
        .and_then(|v| v.as_array())
        .map(|items| collect_text_items(items))
        .filter(|t| !t.trim().is_empty())
}

fn extract_legacy_candidates_text(val: &serde_json::Value) -> Option<String> {
    let parts = val.pointer("/candidates/0/content/parts")?.as_array()?;
    let joined: String = parts
        .iter()
        .filter(|p| p.get("thought").and_then(|v| v.as_bool()) != Some(true))
        .filter_map(|p| p.get("text").and_then(|v| v.as_str()))
        .collect();
    (!joined.trim().is_empty()).then_some(joined)
}

pub fn parse_summary_http_response(
    provider: SummaryProvider,
    status: u16,
    raw_body: &[u8],
) -> SummaryCompletionEnvelope {
    let Ok(val) = serde_json::from_slice::<serde_json::Value>(raw_body) else {
        return SummaryCompletionEnvelope {
            http_status: status,
            finish_reason: None,
            has_tool_calls: false,
            text: None,
        };
    };
    if provider == SummaryProvider::Gemini {
        let is_interactions =
            val.get("steps").is_some() || val.get("outputs").is_some() || val.get("status").is_some();
        if is_interactions {
            let status_lower = val
                .get("status")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
                .to_ascii_lowercase();
            let finish_reason = match status_lower.as_str() {
                "" | "completed" => Some("stop".to_string()),
                "incomplete" | "budget_exceeded" | "requires_continuation" => {
                    Some("max_tokens".to_string())
                }
                "failed" | "cancelled" => Some("refusal".to_string()),
                other => Some(other.to_string()),
            };
            return SummaryCompletionEnvelope {
                http_status: status,
                finish_reason,
                has_tool_calls: false,
                text: extract_interactions_text(&val),
            };
        }
        let legacy_reason = val
            .pointer("/candidates/0/finishReason")
            .and_then(|v| v.as_str())
            .map(|r| if r.eq_ignore_ascii_case("stop") { "stop" } else { r }.to_string())
            .or_else(|| Some("stop".to_string()));
        return SummaryCompletionEnvelope {
            http_status: status,
            finish_reason: legacy_reason,
            has_tool_calls: false,
            text: extract_legacy_candidates_text(&val),
        };
    }
    SummaryCompletionEnvelope {
        http_status: status,
        finish_reason: val
            .pointer("/choices/0/finish_reason")
            .and_then(|v| v.as_str())
            .map(str::to_string),
        has_tool_calls: val
            .pointer("/choices/0/message/tool_calls")
            .and_then(|v| v.as_array())
            .is_some_and(|a| !a.is_empty()),
        text: val
            .pointer("/choices/0/message/content")
            .and_then(|v| v.as_str())
            .map(str::to_string),
    }
}
