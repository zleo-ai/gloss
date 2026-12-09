use futures_util::StreamExt;
use serde_json::{json, Value};

use crate::config::AppConfig;
use crate::providers::{truncate_for_error, SseParser};

pub(crate) fn build_endpoint_url(base_url: &str) -> String {
    let trimmed = base_url.trim().trim_end_matches('/');
    let base = if trimmed.is_empty() {
        "https://api.openai.com/v1"
    } else {
        trimmed
    };
    if base.ends_with("/chat/completions") {
        base.to_string()
    } else {
        format!("{base}/chat/completions")
    }
}

fn is_local_endpoint(url: &str) -> bool {
    let lc = url.to_ascii_lowercase();
    lc.starts_with("http://localhost")
        || lc.starts_with("http://127.0.0.1")
        || lc.starts_with("http://[::1]")
}

pub(crate) fn build_request_body(
    model: &str,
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

    json!({
        "model": model,
        "stream": true,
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
        .map_err(|e| format!("解析 OpenAI 兼容 SSE 数据失败: {e}"))?;

    if let Some(err) = parsed.get("error") {
        let msg = err
            .get("message")
            .and_then(Value::as_str)
            .or_else(|| err.as_str())
            .unwrap_or(trimmed);
        return Err(format!("OpenAI 兼容流错误: {msg}"));
    }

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
                    Some(t) if !t.is_empty() => format!("OpenAI 兼容 API 错误 ({status}, {t}): {msg}"),
                    _ => format!("OpenAI 兼容 API 错误 ({status}): {msg}"),
                };
            }
        }
        if let Some(msg) = v
            .get("message")
            .and_then(Value::as_str)
            .or_else(|| v.get("detail").and_then(Value::as_str))
        {
            return format!("OpenAI 兼容 API 错误 ({status}): {msg}");
        }
    }

    let summary = truncate_for_error(body, 280);
    if summary.is_empty() {
        format!("OpenAI 兼容 API 请求失败 (HTTP {status})")
    } else {
        format!("OpenAI 兼容 API 请求失败 (HTTP {status}): {summary}")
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
    let url = build_endpoint_url(&cfg.openai_base_url);
    let api_key = cfg.openai_api_key.trim();
    if api_key.is_empty() && !is_local_endpoint(&url) {
        return Err("未配置 OpenAI 兼容 API Key，请在设置中填写。".to_string());
    }

    let body = build_request_body(model, system_prompt, user_text, image);

    let mut req = client
        .post(&url)
        .header("content-type", "application/json")
        .header("accept", "text/event-stream");
    if !api_key.is_empty() {
        req = req.bearer_auth(api_key);
    }

    let resp = req
        .json(&body)
        .send()
        .await
        .map_err(|e| format!("连接 OpenAI 兼容 API 失败: {e}"))?;

    if !resp.status().is_success() {
        let status = resp.status().as_u16();
        let err_body = resp.text().await.unwrap_or_default();
        return Err(extract_error_message(status, &err_body));
    }

    let mut parser = SseParser::new();
    let mut stream = resp.bytes_stream();

    while let Some(chunk) = stream.next().await {
        let bytes = chunk.map_err(|e| format!("读取 OpenAI 兼容流式响应失败: {e}"))?;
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
    fn endpoint_url_handles_standard_and_custom_paths() {
        assert_eq!(
            build_endpoint_url("https://api.openai.com/v1"),
            "https://api.openai.com/v1/chat/completions"
        );
        assert_eq!(
            build_endpoint_url("https://api.openai.com/v1/"),
            "https://api.openai.com/v1/chat/completions"
        );
        assert_eq!(
            build_endpoint_url("https://gateway.example.com/v1/chat/completions"),
            "https://gateway.example.com/v1/chat/completions"
        );
        assert_eq!(
            build_endpoint_url(""),
            "https://api.openai.com/v1/chat/completions"
        );
    }

    #[test]
    fn request_body_supports_text_only_and_multimodal_image_url() {
        let text_body = build_request_body("gpt-4o-mini", "Translate", "Hello", None);
        assert_eq!(text_body["model"], "gpt-4o-mini");
        assert_eq!(text_body["stream"], true);
        assert_eq!(text_body["messages"][0]["role"], "system");
        assert_eq!(text_body["messages"][1]["content"], "Hello");

        let img_body = build_request_body(
            "gpt-4o-mini",
            "Translate image",
            "What does this say?",
            Some(("image/png", "YWJj")),
        );
        let parts = img_body["messages"][1]["content"]
            .as_array()
            .expect("multimodal content should be an array");
        assert_eq!(parts[0]["type"], "image_url");
        assert_eq!(parts[0]["image_url"]["url"], "data:image/png;base64,YWJj");
        assert_eq!(parts[1]["type"], "text");
        assert_eq!(parts[1]["text"], "What does this say?");
    }

    #[test]
    fn sse_parsing_extracts_content_ignores_reasoning_and_handles_done() {
        let sse = concat!(
            "data: {\"choices\":[{\"delta\":{\"role\":\"assistant\",\"reasoning_content\":\"chain\"}}]}\n\n",
            "data: {\"choices\":[{\"delta\":{\"content\":\"你好\"}}]}\n\n",
            "data: {\"choices\":[{\"delta\":{\"content\":\"世界\"}}]}\n\n",
            "data: [DONE]\n\n"
        );

        let mut parser = SseParser::new();
        let mut out = String::new();
        for chunk in sse.as_bytes().chunks(11) {
            for ev in parser.feed(chunk) {
                if let Some(d) = parse_sse_data(&ev.data).expect("valid OpenAI SSE") {
                    out.push_str(&d);
                }
            }
        }
        assert_eq!(out, "你好世界");
    }

    #[test]
    fn error_extraction_handles_json_and_stream_errors() {
        let http_err = extract_error_message(
            401,
            r#"{"error":{"message":"Incorrect API key provided","type":"invalid_request_error"}}"#,
        );
        assert!(http_err.contains("401"));
        assert!(http_err.contains("invalid_request_error"));
        assert!(http_err.contains("Incorrect API key provided"));

        let stream_err = parse_sse_data(r#"{"error":{"message":"Rate limit exceeded"}}"#)
            .expect_err("stream error should fail");
        assert!(stream_err.contains("Rate limit exceeded"));
    }
}
