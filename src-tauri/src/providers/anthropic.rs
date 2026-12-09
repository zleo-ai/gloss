use futures_util::StreamExt;
use serde_json::{json, Value};

use crate::config::AppConfig;
use crate::providers::{truncate_for_error, SseEvent, SseParser};

const ANTHROPIC_VERSION: &str = "2023-06-01";
const DEFAULT_MAX_TOKENS: u32 = 4096;

pub(crate) fn build_endpoint_url(base_url: &str) -> String {
    let trimmed = base_url.trim().trim_end_matches('/');
    let base = if trimmed.is_empty() {
        "https://api.anthropic.com"
    } else {
        trimmed
    };
    if base.ends_with("/v1") {
        format!("{base}/messages")
    } else {
        format!("{base}/v1/messages")
    }
}

pub(crate) fn build_request_body(
    model: &str,
    disable_thinking: bool,
    system_prompt: &str,
    user_text: &str,
    image: Option<(&str, &str)>,
) -> Value {
    let mut content_blocks = Vec::new();
    if let Some((mime, b64)) = image {
        content_blocks.push(json!({
            "type": "image",
            "source": {
                "type": "base64",
                "media_type": mime,
                "data": b64
            }
        }));
    }
    content_blocks.push(json!({
        "type": "text",
        "text": user_text
    }));

    let mut body = json!({
        "model": model,
        "max_tokens": DEFAULT_MAX_TOKENS,
        "stream": true,
        "system": system_prompt,
        "messages": [
            {
                "role": "user",
                "content": content_blocks
            }
        ]
    });

    if disable_thinking {
        // Verified Anthropic rule for claude-haiku-5-5:
        // disable thinking explicitly and pair with low effort (never xhigh/max).
        body["thinking"] = json!({ "type": "disabled" });
        body["output_config"] = json!({ "effort": "low" });
    }

    body
}

pub(crate) fn parse_sse_event(ev: &SseEvent) -> Result<Option<String>, String> {
    let data = ev.data.trim();
    if data.is_empty() || data == "[DONE]" {
        return Ok(None);
    }

    let parsed: Value = match serde_json::from_str(data) {
        Ok(v) => v,
        Err(err) => {
            if ev.event.as_deref() == Some("error") {
                return Err(format!("Anthropic 流错误: {}", truncate_for_error(data, 240)));
            }
            return Err(format!("解析 Anthropic SSE 数据失败: {err}"));
        }
    };

    let event_type = parsed
        .get("type")
        .and_then(Value::as_str)
        .or(ev.event.as_deref())
        .unwrap_or("");

    match event_type {
        "content_block_delta" => {
            let delta = parsed.get("delta");
            let delta_type = delta
                .and_then(|d| d.get("type"))
                .and_then(Value::as_str)
                .unwrap_or("");
            if delta_type == "text_delta" {
                let text = delta
                    .and_then(|d| d.get("text"))
                    .and_then(Value::as_str)
                    .unwrap_or("");
                if !text.is_empty() {
                    return Ok(Some(text.to_string()));
                }
            }
            Ok(None)
        }
        "error" => {
            let err_obj = parsed.get("error");
            let err_type = err_obj
                .and_then(|e| e.get("type"))
                .and_then(Value::as_str)
                .unwrap_or("api_error");
            let msg = err_obj
                .and_then(|e| e.get("message"))
                .and_then(Value::as_str)
                .or_else(|| parsed.get("message").and_then(Value::as_str))
                .unwrap_or(data);
            Err(format!("Anthropic 错误 ({err_type}): {msg}"))
        }
        _ => Ok(None),
    }
}

pub(crate) fn extract_error_message(status: u16, body: &str) -> String {
    if let Ok(v) = serde_json::from_str::<Value>(body) {
        if let Some(err) = v.get("error") {
            let err_type = err.get("type").and_then(Value::as_str);
            let msg = err
                .get("message")
                .and_then(Value::as_str)
                .or_else(|| err.as_str());
            if let Some(msg) = msg {
                return match err_type {
                    Some(t) if !t.is_empty() => format!("Anthropic API 错误 ({status}, {t}): {msg}"),
                    _ => format!("Anthropic API 错误 ({status}): {msg}"),
                };
            }
        }
        if let Some(msg) = v.get("message").and_then(Value::as_str) {
            return format!("Anthropic API 错误 ({status}): {msg}");
        }
    }

    let summary = truncate_for_error(body, 280);
    if summary.is_empty() {
        format!("Anthropic API 请求失败 (HTTP {status})")
    } else {
        format!("Anthropic API 请求失败 (HTTP {status}): {summary}")
    }
}

pub(crate) async fn stream_messages<F>(
    client: &reqwest::Client,
    cfg: &AppConfig,
    model: &str,
    system_prompt: &str,
    user_text: &str,
    image: Option<(&str, &str)>,
    on_delta: &mut F,
) -> Result<(), String>
where
    F: FnMut(&str) + Send,
{
    let api_key = cfg.anthropic_api_key.trim();
    if api_key.is_empty() {
        return Err("未配置 Anthropic API Key，请在设置中填写。".to_string());
    }

    let url = build_endpoint_url(&cfg.anthropic_base_url);
    let body = build_request_body(
        model,
        cfg.anthropic_disable_thinking,
        system_prompt,
        user_text,
        image,
    );

    let resp = client
        .post(&url)
        .header("x-api-key", api_key)
        .header("anthropic-version", ANTHROPIC_VERSION)
        .header("content-type", "application/json")
        .header("accept", "text/event-stream")
        .json(&body)
        .send()
        .await
        .map_err(|e| format!("连接 Anthropic API 失败: {e}"))?;

    if !resp.status().is_success() {
        let status = resp.status().as_u16();
        let err_body = resp.text().await.unwrap_or_default();
        return Err(extract_error_message(status, &err_body));
    }

    let mut parser = SseParser::new();
    let mut stream = resp.bytes_stream();

    while let Some(chunk) = stream.next().await {
        let bytes = chunk.map_err(|e| format!("读取 Anthropic 流式响应失败: {e}"))?;
        for ev in parser.feed(&bytes) {
            if let Some(delta) = parse_sse_event(&ev)? {
                on_delta(&delta);
            }
        }
    }

    for ev in parser.finish() {
        if let Some(delta) = parse_sse_event(&ev)? {
            on_delta(&delta);
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn endpoint_url_handles_variants() {
        assert_eq!(
            build_endpoint_url("https://api.anthropic.com"),
            "https://api.anthropic.com/v1/messages"
        );
        assert_eq!(
            build_endpoint_url("https://api.anthropic.com/"),
            "https://api.anthropic.com/v1/messages"
        );
        assert_eq!(
            build_endpoint_url("https://proxy.example.com/v1"),
            "https://proxy.example.com/v1/messages"
        );
        assert_eq!(
            build_endpoint_url("  "),
            "https://api.anthropic.com/v1/messages"
        );
    }

    #[test]
    fn haiku_5_5_payload_disables_thinking_with_low_effort() {
        let body = build_request_body(
            "claude-haiku-5-5",
            true,
            "Translate to zh-CN",
            "ephemeral",
            None,
        );

        assert_eq!(body["model"], "claude-haiku-5-5");
        assert_eq!(body["stream"], true);
        assert_eq!(body["thinking"]["type"], "disabled");
        assert_eq!(body["output_config"]["effort"], "low");
        assert_ne!(body["output_config"]["effort"], "xhigh");
        assert_ne!(body["output_config"]["effort"], "max");
        assert_eq!(body["messages"][0]["role"], "user");
        assert_eq!(body["messages"][0]["content"][0]["type"], "text");
        assert_eq!(body["messages"][0]["content"][0]["text"], "ephemeral");
    }

    #[test]
    fn payload_omits_thinking_override_when_disabled_flag_is_false() {
        let body = build_request_body(
            "claude-sonnet-5-5",
            false,
            "Translate",
            "hello",
            None,
        );
        assert!(body.get("thinking").is_none());
        assert!(body.get("output_config").is_none());
    }

    #[test]
    fn payload_supports_multimodal_base64_image_block() {
        let body = build_request_body(
            "claude-haiku-5-5",
            true,
            "Translate image",
            "Translate this screenshot",
            Some(("image/png", "iVBORw0KGgo=")),
        );

        let content = body["messages"][0]["content"]
            .as_array()
            .expect("content should be an array");
        assert_eq!(content.len(), 2);
        assert_eq!(content[0]["type"], "image");
        assert_eq!(content[0]["source"]["type"], "base64");
        assert_eq!(content[0]["source"]["media_type"], "image/png");
        assert_eq!(content[0]["source"]["data"], "iVBORw0KGgo=");
        assert_eq!(content[1]["type"], "text");
        assert_eq!(content[1]["text"], "Translate this screenshot");
    }

    #[test]
    fn sse_stream_parsing_extracts_text_deltas_and_skips_thinking() {
        let stream_payload = concat!(
            "event: message_start\n",
            "data: {\"type\":\"message_start\",\"message\":{\"id\":\"msg_1\"}}\n\n",
            "event: content_block_delta\n",
            "data: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"thinking_delta\",\"thinking\":\"hidden\"}}\n\n",
            "event: content_block_delta\n",
            "data: {\"type\":\"content_block_delta\",\"index\":1,\"delta\":{\"type\":\"text_delta\",\"text\":\"短暂的\"}}\n\n",
            "event: content_block_delta\n",
            "data: {\"type\":\"content_block_delta\",\"index\":1,\"delta\":{\"type\":\"text_delta\",\"text\":\"，转瞬即逝\"}}\n\n",
            "event: ping\n",
            "data: {\"type\":\"ping\"}\n\n",
            "event: message_stop\n",
            "data: {\"type\":\"message_stop\"}\n\n"
        );

        let mut parser = SseParser::new();
        let mut collected = String::new();
        for chunk in stream_payload.as_bytes().chunks(7) {
            for ev in parser.feed(chunk) {
                if let Some(delta) = parse_sse_event(&ev).expect("valid SSE frame") {
                    collected.push_str(&delta);
                }
            }
        }
        for ev in parser.finish() {
            if let Some(delta) = parse_sse_event(&ev).expect("valid final SSE frame") {
                collected.push_str(&delta);
            }
        }

        assert_eq!(collected, "短暂的，转瞬即逝");
    }

    #[test]
    fn sse_error_event_and_http_error_extraction() {
        let ev = SseEvent {
            event: Some("error".to_string()),
            data: r#"{"type":"error","error":{"type":"overloaded_error","message":"Overloaded"}}"#
                .to_string(),
        };
        let err = parse_sse_event(&ev).expect_err("error event should fail");
        assert!(err.contains("overloaded_error"));
        assert!(err.contains("Overloaded"));

        let http_err = extract_error_message(
            401,
            r#"{"type":"error","error":{"type":"authentication_error","message":"invalid x-api-key"}}"#,
        );
        assert!(http_err.contains("401"));
        assert!(http_err.contains("authentication_error"));
        assert!(http_err.contains("invalid x-api-key"));

        let plain_err = extract_error_message(502, "Bad Gateway");
        assert!(plain_err.contains("502"));
        assert!(plain_err.contains("Bad Gateway"));
    }
}
