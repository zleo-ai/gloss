use futures_util::StreamExt;
use serde_json::{json, Value};

use crate::config::AppConfig;
use crate::providers::{truncate_for_error, SseParser};

const DEFAULT_BASE_URL: &str = "https://api.deepseek.com";
const DEFAULT_MAX_TOKENS: u32 = 4096;

pub(crate) fn build_endpoint_url(base_url: &str) -> String {
    let trimmed = base_url.trim().trim_end_matches('/');
    let base = if trimmed.is_empty() {
        DEFAULT_BASE_URL
    } else {
        trimmed
    };
    if base.ends_with("/chat/completions") {
        base.to_string()
    } else {
        format!("{base}/chat/completions")
    }
}

pub(crate) fn build_request_body(
    model: &str,
    disable_thinking: bool,
    system_prompt: &str,
    user_text: &str,
    image: Option<(&str, &str)>,
) -> Value {
    let user_content = if let Some((mime, b64)) = image {
        json!([
            {
                "type": "image_url",
                "image_url": {
                    "url": format!("data:{mime};base64,{b64}")
                }
            },
            {
                "type": "text",
                "text": user_text
            }
        ])
    } else {
        json!(user_text)
    };

    // DeepSeek V4.1 official Chat Completions API defaults to thinking enabled;
    // send an explicit thinking.type toggle so V4.1 Flash runs in fast no-thinking mode by default.
    let thinking_type = if disable_thinking {
        "disabled"
    } else {
        "enabled"
    };

    json!({
        "model": model,
        "max_tokens": DEFAULT_MAX_TOKENS,
        "stream": true,
        "thinking": {
            "type": thinking_type
        },
        "messages": [
            {
                "role": "system",
                "content": system_prompt
            },
            {
                "role": "user",
                "content": user_content
            }
        ]
    })
}

pub(crate) fn parse_sse_data(data: &str) -> Result<Option<String>, String> {
    let trimmed = data.trim();
    if trimmed.is_empty() || trimmed == "[DONE]" {
        return Ok(None);
    }

    let parsed: Value = serde_json::from_str(trimmed)
        .map_err(|e| format!("解析 DeepSeek SSE 数据失败: {e}"))?;

    if let Some(err) = parsed.get("error") {
        let msg = err
            .get("message")
            .and_then(Value::as_str)
            .or_else(|| err.as_str())
            .unwrap_or(trimmed);
        return Err(format!("DeepSeek 流错误: {msg}"));
    }

    // Strictly emit delta.content only; ignore delta.reasoning_content / delta.reasoning
    // so reasoning tokens never leak into translated output.
    let delta_content = parsed
        .get("choices")
        .and_then(Value::as_array)
        .and_then(|arr| arr.first())
        .and_then(|c| c.get("delta"))
        .and_then(|d| d.get("content"));

    match delta_content {
        Some(Value::String(s)) if !s.is_empty() => Ok(Some(s.clone())),
        Some(Value::Array(parts)) => {
            let mut buf = String::new();
            for p in parts {
                if let Some(t) = p.get("text").and_then(Value::as_str) {
                    buf.push_str(t);
                }
            }
            if buf.is_empty() {
                Ok(None)
            } else {
                Ok(Some(buf))
            }
        }
        _ => Ok(None),
    }
}

fn status_hint(status: u16) -> Option<&'static str> {
    match status {
        401 => Some("API Key 无效或已失效"),
        402 => Some("账户余额不足，请前往 DeepSeek 开放平台充值"),
        429 => Some("请求频率或并发超限，请稍后重试"),
        _ => None,
    }
}

pub(crate) fn extract_error_message(status: u16, body: &str) -> String {
    let hint = status_hint(status);

    if let Ok(v) = serde_json::from_str::<Value>(body) {
        if let Some(err) = v.get("error") {
            let err_type = err.get("type").and_then(Value::as_str);
            let msg = err
                .get("message")
                .and_then(Value::as_str)
                .or_else(|| err.as_str());
            if let Some(msg) = msg {
                return match (hint, err_type) {
                    (Some(h), Some(t)) if !t.is_empty() => {
                        format!("DeepSeek API 错误 ({status} · {h}, {t}): {msg}")
                    }
                    (Some(h), _) => format!("DeepSeek API 错误 ({status} · {h}): {msg}"),
                    (None, Some(t)) if !t.is_empty() => {
                        format!("DeepSeek API 错误 ({status}, {t}): {msg}")
                    }
                    (None, _) => format!("DeepSeek API 错误 ({status}): {msg}"),
                };
            }
        }
        if let Some(msg) = v
            .get("message")
            .and_then(Value::as_str)
            .or_else(|| v.get("detail").and_then(Value::as_str))
        {
            return match hint {
                Some(h) => format!("DeepSeek API 错误 ({status} · {h}): {msg}"),
                None => format!("DeepSeek API 错误 ({status}): {msg}"),
            };
        }
    }

    let summary = truncate_for_error(body, 280);
    match (hint, summary.is_empty()) {
        (Some(h), true) => format!("DeepSeek API 请求失败 (HTTP {status} · {h})"),
        (Some(h), false) => format!("DeepSeek API 请求失败 (HTTP {status} · {h}): {summary}"),
        (None, true) => format!("DeepSeek API 请求失败 (HTTP {status})"),
        (None, false) => format!("DeepSeek API 请求失败 (HTTP {status}): {summary}"),
    }
}

pub(crate) async fn stream_chat_completions<F>(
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
    let api_key = cfg.deepseek_api_key.trim();
    if api_key.is_empty() {
        return Err("未配置 DeepSeek API Key，请在设置中填写。".to_string());
    }

    let url = build_endpoint_url(&cfg.deepseek_base_url);
    let body = build_request_body(
        model,
        cfg.deepseek_disable_thinking,
        system_prompt,
        user_text,
        image,
    );

    let resp = client
        .post(&url)
        .bearer_auth(api_key)
        .header("content-type", "application/json")
        .header("accept", "text/event-stream")
        .json(&body)
        .send()
        .await
        .map_err(|e| format!("连接 DeepSeek API 失败: {e}"))?;

    if !resp.status().is_success() {
        let status = resp.status().as_u16();
        let err_body = resp.text().await.unwrap_or_default();
        return Err(extract_error_message(status, &err_body));
    }

    let mut parser = SseParser::new();
    let mut stream = resp.bytes_stream();

    while let Some(chunk) = stream.next().await {
        let bytes = chunk.map_err(|e| format!("读取 DeepSeek 流式响应失败: {e}"))?;
        for ev in parser.feed(&bytes) {
            if let Some(delta) = parse_sse_data(&ev.data)? {
                on_delta(&delta);
            }
        }
    }

    for ev in parser.finish() {
        if let Some(delta) = parse_sse_data(&ev.data)? {
            on_delta(&delta);
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn endpoint_url_handles_official_v1_and_full_paths() {
        assert_eq!(
            build_endpoint_url("https://api.deepseek.com"),
            "https://api.deepseek.com/chat/completions"
        );
        assert_eq!(
            build_endpoint_url("https://api.deepseek.com/"),
            "https://api.deepseek.com/chat/completions"
        );
        assert_eq!(
            build_endpoint_url("https://api.deepseek.com/v1"),
            "https://api.deepseek.com/v1/chat/completions"
        );
        assert_eq!(
            build_endpoint_url("https://api.deepseek.com/chat/completions"),
            "https://api.deepseek.com/chat/completions"
        );
        assert_eq!(
            build_endpoint_url("   "),
            "https://api.deepseek.com/chat/completions"
        );
    }

    #[test]
    fn v4_1_flash_payload_disables_thinking_by_default() {
        let body = build_request_body(
            "deepseek-flash",
            true,
            "Translate to zh-CN",
            "ephemeral",
            None,
        );

        assert_eq!(body["model"], "deepseek-flash");
        assert_eq!(body["max_tokens"], 4096);
        assert_eq!(body["stream"], true);
        assert_eq!(body["thinking"]["type"], "disabled");
        assert_eq!(body["messages"][0]["role"], "system");
        assert_eq!(body["messages"][0]["content"], "Translate to zh-CN");
        assert_eq!(body["messages"][1]["role"], "user");
        assert_eq!(body["messages"][1]["content"], "ephemeral");
    }

    #[test]
    fn payload_enables_thinking_when_disable_flag_is_false() {
        let body = build_request_body(
            "deepseek-flash",
            false,
            "Translate",
            "hello",
            None,
        );
        assert_eq!(body["thinking"]["type"], "enabled");
    }

    #[test]
    fn payload_supports_multimodal_image_url() {
        let body = build_request_body(
            "deepseek-flash",
            true,
            "Translate image",
            "Translate this text",
            Some(("image/png", "YWJj")),
        );

        let parts = body["messages"][1]["content"]
            .as_array()
            .expect("multimodal content should be an array");
        assert_eq!(parts.len(), 2);
        assert_eq!(parts[0]["type"], "image_url");
        assert_eq!(parts[0]["image_url"]["url"], "data:image/png;base64,YWJj");
        assert_eq!(parts[1]["type"], "text");
        assert_eq!(parts[1]["text"], "Translate this text");
    }

    #[test]
    fn sse_parsing_extracts_content_and_ignores_reasoning_content() {
        let sse = concat!(
            "data: {\"choices\":[{\"delta\":{\"role\":\"assistant\",\"reasoning_content\":\"internal thought\"}}]}\n\n",
            "data: {\"choices\":[{\"delta\":{\"reasoning\":\"more thought\",\"content\":\"\"}}]}\n\n",
            "data: {\"choices\":[{\"delta\":{\"content\":\"短暂的\"}}]}\n\n",
            "data: {\"choices\":[{\"delta\":{\"content\":\"，转瞬即逝\"}}]}\n\n",
            "data: [DONE]\n\n"
        );

        let mut parser = SseParser::new();
        let mut out = String::new();
        for chunk in sse.as_bytes().chunks(9) {
            for ev in parser.feed(chunk) {
                if let Some(delta) = parse_sse_data(&ev.data).expect("valid DeepSeek SSE") {
                    out.push_str(&delta);
                }
            }
        }
        for ev in parser.finish() {
            if let Some(delta) = parse_sse_data(&ev.data).expect("valid final SSE") {
                out.push_str(&delta);
            }
        }
        assert_eq!(out, "短暂的，转瞬即逝");
    }

    #[test]
    fn error_extraction_surfaces_401_402_429_and_stream_errors() {
        let err_401 = extract_error_message(
            401,
            r#"{"error":{"message":"Authentication Fails","type":"authentication_error"}}"#,
        );
        assert!(err_401.contains("401"));
        assert!(err_401.contains("API Key 无效"));
        assert!(err_401.contains("Authentication Fails"));

        let err_402 = extract_error_message(
            402,
            r#"{"error":{"message":"Insufficient Balance","type":"invalid_request_error"}}"#,
        );
        assert!(err_402.contains("402"));
        assert!(err_402.contains("余额不足"));
        assert!(err_402.contains("Insufficient Balance"));

        let err_429 = extract_error_message(429, "Too Many Requests");
        assert!(err_429.contains("429"));
        assert!(err_429.contains("频率"));

        let stream_err = parse_sse_data(r#"{"error":{"message":"Server overloaded"}}"#)
            .expect_err("stream error should fail");
        assert!(stream_err.contains("Server overloaded"));
    }
}
