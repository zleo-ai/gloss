use futures_util::StreamExt;
use serde_json::{json, Value};

use crate::config::AppConfig;
use crate::providers::{truncate_for_error, SseParser};

const DEFAULT_MAX_OUTPUT_TOKENS: u32 = 4096;

pub(crate) fn build_endpoint_url(base_url: &str, model: &str) -> String {
    let trimmed = base_url.trim().trim_end_matches('/');
    let base = if trimmed.is_empty() {
        "https://generativelanguage.googleapis.com"
    } else {
        trimmed
    };
    let clean_model = model.trim().trim_start_matches("models/");
    if base.ends_with("/v1beta") {
        format!("{base}/models/{clean_model}:streamGenerateContent?alt=sse")
    } else {
        format!("{base}/v1beta/models/{clean_model}:streamGenerateContent?alt=sse")
    }
}

fn build_thinking_config(model: &str, thinking_level: &str) -> Option<Value> {
    let model_lc = model.trim().to_ascii_lowercase();
    let level_lc = thinking_level.trim().to_ascii_lowercase();

    // Verified live against Google AI Studio (2026-12-07):
    // - gemini-4-* (e.g. gemini-4-hydrogen): rejects `thinkingBudget` and `MINIMAL` (400);
    //   lowest valid level is `LOW` (supports LOW / MEDIUM / HIGH / XHIGH).
    // - gemini-3* (e.g. gemini-3.5-flash-lite, gemini-3.8-flash): rejects `thinkingBudget` (400);
    //   supports `thinkingLevel` down to `MINIMAL` (0 thought tokens).
    // - gemini-2.5*: supports `thinkingBudget: 0` to disable thinking.
    if model_lc.starts_with("gemini-4") {
        let mapped = match level_lc.as_str() {
            "medium" => "MEDIUM",
            "high" => "HIGH",
            "xhigh" => "XHIGH",
            _ => "LOW",
        };
        return Some(json!({ "thinkingLevel": mapped }));
    }

    if model_lc.starts_with("gemini-3") {
        let mapped = match level_lc.as_str() {
            "off" | "none" | "0" | "minimal" => "MINIMAL",
            "medium" => "MEDIUM",
            "high" => "HIGH",
            _ => "LOW",
        };
        return Some(json!({ "thinkingLevel": mapped }));
    }

    if model_lc.starts_with("gemini-2.5") && matches!(level_lc.as_str(), "off" | "none" | "0" | "minimal") {
        return Some(json!({ "thinkingBudget": 0 }));
    }

    None
}

pub(crate) fn build_request_body(
    model: &str,
    thinking_level: &str,
    system_prompt: &str,
    user_text: &str,
    image: Option<(&str, &str)>,
) -> Value {
    let mut parts = Vec::new();
    if let Some((mime, b64)) = image {
        parts.push(json!({
            "inlineData": {
                "mimeType": mime,
                "data": b64
            }
        }));
    }
    parts.push(json!({ "text": user_text }));

    let mut generation_config = json!({
        "maxOutputTokens": DEFAULT_MAX_OUTPUT_TOKENS
    });

    if let Some(thinking_cfg) = build_thinking_config(model, thinking_level) {
        generation_config["thinkingConfig"] = thinking_cfg;
    }

    json!({
        "systemInstruction": {
            "parts": [
                { "text": system_prompt }
            ]
        },
        "contents": [
            {
                "role": "user",
                "parts": parts
            }
        ],
        "generationConfig": generation_config
    })
}

#[derive(Debug)]
pub(crate) struct GeminiChunkOutcome {
    pub delta: Option<String>,
    pub block_reason: Option<String>,
}

pub(crate) fn parse_sse_data(data: &str) -> Result<GeminiChunkOutcome, String> {
    let trimmed = data.trim();
    if trimmed.is_empty() || trimmed == "[DONE]" {
        return Ok(GeminiChunkOutcome {
            delta: None,
            block_reason: None,
        });
    }

    let parsed: Value = serde_json::from_str(trimmed)
        .map_err(|e| format!("解析 Gemini SSE 数据失败: {e}"))?;

    if let Some(err) = parsed.get("error") {
        return Err(format_gemini_error_value(None, err));
    }

    if let Some(reason) = parsed
        .get("promptFeedback")
        .and_then(|pf| pf.get("blockReason"))
        .and_then(Value::as_str)
    {
        if !reason.is_empty() {
            return Err(format!("Gemini 拦截了请求 ({reason})"));
        }
    }

    let mut text = String::new();
    let mut block_reason = None;

    if let Some(candidate) = parsed
        .get("candidates")
        .and_then(Value::as_array)
        .and_then(|arr| arr.first())
    {
        if let Some(parts) = candidate
            .get("content")
            .and_then(|c| c.get("parts"))
            .and_then(Value::as_array)
        {
            for part in parts {
                if part.get("thought").and_then(Value::as_bool) == Some(true) {
                    continue;
                }
                if let Some(t) = part.get("text").and_then(Value::as_str) {
                    text.push_str(t);
                }
            }
        }

        if let Some(reason) = candidate.get("finishReason").and_then(Value::as_str) {
            if !matches!(reason, "STOP" | "MAX_TOKENS" | "FINISH_REASON_UNSPECIFIED" | "") {
                block_reason = Some(reason.to_string());
            }
        }
    }

    Ok(GeminiChunkOutcome {
        delta: if text.is_empty() { None } else { Some(text) },
        block_reason,
    })
}

fn format_gemini_error_value(http_status: Option<u16>, err: &Value) -> String {
    let code = err
        .get("code")
        .and_then(Value::as_u64)
        .map(|c| c.to_string())
        .or_else(|| http_status.map(|s| s.to_string()));
    let status = err.get("status").and_then(Value::as_str);
    let msg = err
        .get("message")
        .and_then(Value::as_str)
        .or_else(|| err.as_str())
        .unwrap_or("Unknown error");

    match (code, status) {
        (Some(c), Some(s)) if !s.is_empty() => format!("Gemini API 错误 ({c}, {s}): {msg}"),
        (Some(c), _) => format!("Gemini API 错误 ({c}): {msg}"),
        (None, Some(s)) if !s.is_empty() => format!("Gemini API 错误 ({s}): {msg}"),
        _ => format!("Gemini API 错误: {msg}"),
    }
}

pub(crate) fn extract_error_message(status: u16, body: &str) -> String {
    if let Ok(v) = serde_json::from_str::<Value>(body) {
        if let Some(err) = v.get("error") {
            return format_gemini_error_value(Some(status), err);
        }
        // Google streaming endpoints sometimes wrap non-2xx errors in a JSON array: [{"error": {...}}]
        if let Some(err) = v
            .as_array()
            .and_then(|arr| arr.first())
            .and_then(|item| item.get("error"))
        {
            return format_gemini_error_value(Some(status), err);
        }
    }

    let summary = truncate_for_error(body, 280);
    if summary.is_empty() {
        format!("Gemini API 请求失败 (HTTP {status})")
    } else {
        format!("Gemini API 请求失败 (HTTP {status}): {summary}")
    }
}

pub(crate) async fn stream_generate_content<F>(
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
    let api_key = cfg.gemini_api_key.trim();
    if api_key.is_empty() {
        return Err("未配置 Gemini API Key，请在设置中填写。".to_string());
    }

    let url = build_endpoint_url(&cfg.gemini_base_url, model);
    let body = build_request_body(
        model,
        &cfg.gemini_thinking_level,
        system_prompt,
        user_text,
        image,
    );

    let resp = client
        .post(&url)
        .header("x-goog-api-key", api_key)
        .header("content-type", "application/json")
        .header("accept", "text/event-stream")
        .json(&body)
        .send()
        .await
        .map_err(|e| format!("连接 Gemini API 失败: {e}"))?;

    if !resp.status().is_success() {
        let status = resp.status().as_u16();
        let err_body = resp.text().await.unwrap_or_default();
        return Err(extract_error_message(status, &err_body));
    }

    let mut parser = SseParser::new();
    let mut stream = resp.bytes_stream();
    let mut emitted_any = false;
    let mut last_block_reason: Option<String> = None;

    while let Some(chunk) = stream.next().await {
        let bytes = chunk.map_err(|e| format!("读取 Gemini 流式响应失败: {e}"))?;
        for ev in parser.feed(&bytes) {
            let outcome = parse_sse_data(&ev.data)?;
            if let Some(delta) = outcome.delta {
                emitted_any = true;
                on_delta(&delta);
            }
            if outcome.block_reason.is_some() {
                last_block_reason = outcome.block_reason;
            }
        }
    }

    for ev in parser.finish() {
        let outcome = parse_sse_data(&ev.data)?;
        if let Some(delta) = outcome.delta {
            emitted_any = true;
            on_delta(&delta);
        }
        if outcome.block_reason.is_some() {
            last_block_reason = outcome.block_reason;
        }
    }

    if !emitted_any {
        if let Some(reason) = last_block_reason {
            return Err(format!("Gemini 未返回内容 (finishReason: {reason})"));
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn endpoint_url_never_contains_api_key_and_normalizes_model() {
        let url = build_endpoint_url(
            "https://generativelanguage.googleapis.com",
            "models/gemini-4-hydrogen",
        );
        assert_eq!(
            url,
            "https://generativelanguage.googleapis.com/v1beta/models/gemini-4-hydrogen:streamGenerateContent?alt=sse"
        );
        assert!(!url.contains("key="));

        let url_v1beta = build_endpoint_url(
            "https://proxy.example.com/v1beta/",
            "gemini-3.5-flash-lite",
        );
        assert_eq!(
            url_v1beta,
            "https://proxy.example.com/v1beta/models/gemini-3.5-flash-lite:streamGenerateContent?alt=sse"
        );
    }

    #[test]
    fn thinking_config_matches_gemini_4_and_flash_lite_rules() {
        let g4_low = build_request_body("gemini-4-hydrogen", "low", "sys", "hello", None);
        assert_eq!(
            g4_low["generationConfig"]["thinkingConfig"]["thinkingLevel"],
            "LOW"
        );
        assert!(g4_low["generationConfig"]["thinkingConfig"]
            .get("thinkingBudget")
            .is_none());

        let g4_med = build_request_body("gemini-4-hydrogen", "medium", "sys", "hello", None);
        assert_eq!(
            g4_med["generationConfig"]["thinkingConfig"]["thinkingLevel"],
            "MEDIUM"
        );

        let g4_off = build_request_body("gemini-4-hydrogen", "off", "sys", "hello", None);
        assert_eq!(
            g4_off["generationConfig"]["thinkingConfig"]["thinkingLevel"],
            "LOW"
        );
        assert!(g4_off["generationConfig"]["thinkingConfig"]
            .get("thinkingBudget")
            .is_none());

        let flash_lite_off =
            build_request_body("gemini-3.5-flash-lite", "off", "sys", "hello", None);
        assert_eq!(
            flash_lite_off["generationConfig"]["thinkingConfig"]["thinkingLevel"],
            "MINIMAL"
        );
        assert!(flash_lite_off["generationConfig"]["thinkingConfig"]
            .get("thinkingBudget")
            .is_none());

        let g25_off = build_request_body("gemini-2.5-flash-lite", "off", "sys", "hello", None);
        assert_eq!(
            g25_off["generationConfig"]["thinkingConfig"]["thinkingBudget"],
            0
        );
    }

    #[test]
    fn request_body_supports_inline_image_and_system_instruction() {
        let body = build_request_body(
            "gemini-4-hydrogen",
            "low",
            "Translate image",
            "Read text",
            Some(("image/jpeg", "AAAA")),
        );
        assert_eq!(body["systemInstruction"]["parts"][0]["text"], "Translate image");
        let parts = body["contents"][0]["parts"].as_array().expect("parts array");
        assert_eq!(parts.len(), 2);
        assert_eq!(parts[0]["inlineData"]["mimeType"], "image/jpeg");
        assert_eq!(parts[0]["inlineData"]["data"], "AAAA");
        assert_eq!(parts[1]["text"], "Read text");
    }

    #[test]
    fn sse_parsing_skips_thought_parts_and_concatenates_visible_text() {
        let sse = concat!(
            "data: {\"candidates\":[{\"content\":{\"parts\":[{\"text\":\"internal thinking...\",\"thought\":true},{\"text\":\"你好\"}]}}]}\n\n",
            "data: {\"candidates\":[{\"content\":{\"parts\":[{\"text\":\"，世界\"}]},\"finishReason\":\"STOP\"}]}\n\n"
        );

        let mut parser = SseParser::new();
        let mut out = String::new();
        for chunk in sse.as_bytes().chunks(9) {
            for ev in parser.feed(chunk) {
                let res = parse_sse_data(&ev.data).expect("valid Gemini chunk");
                if let Some(d) = res.delta {
                    out.push_str(&d);
                }
            }
        }
        assert_eq!(out, "你好，世界");
    }

    #[test]
    fn error_extraction_handles_object_array_and_block_reason() {
        let obj_err = extract_error_message(
            400,
            r#"{"error":{"code":400,"message":"API key not valid.","status":"INVALID_ARGUMENT"}}"#,
        );
        assert!(obj_err.contains("400"));
        assert!(obj_err.contains("INVALID_ARGUMENT"));
        assert!(obj_err.contains("API key not valid."));

        let arr_err = extract_error_message(
            429,
            r#"[{"error":{"code":429,"message":"Quota exceeded","status":"RESOURCE_EXHAUSTED"}}]"#,
        );
        assert!(arr_err.contains("429"));
        assert!(arr_err.contains("RESOURCE_EXHAUSTED"));
        assert!(arr_err.contains("Quota exceeded"));

        let blocked = parse_sse_data(r#"{"promptFeedback":{"blockReason":"SAFETY"}}"#)
            .expect_err("blocked prompt should error");
        assert!(blocked.contains("SAFETY"));
    }
}
