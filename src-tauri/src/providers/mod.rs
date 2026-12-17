use std::time::Instant;

use serde::Serialize;

use crate::config::{active_model_for, detect_target_lang, AppConfig};

pub mod anthropic;
pub mod deepseek;
pub mod gemini;
pub mod google_web;
pub mod openai_compat;
pub mod prompt;

#[derive(Debug, Clone)]
pub struct TranslateInput {
    pub text: String,
    pub image_base64: Option<String>,
    pub image_mime: Option<String>,
    pub target_lang: Option<String>,
    pub mode: Option<String>,
    pub provider_override: Option<String>,
    pub model_override: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct TranslateResult {
    pub full_text: String,
    pub model: String,
    pub provider: String,
    pub ttft_ms: Option<u64>,
    pub total_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SseEvent {
    pub event: Option<String>,
    pub data: String,
}

/// UTF-8-safe incremental Server-Sent Events parser.
///
/// Buffers raw bytes until `\n` (`0x0A`, which never appears inside a multi-byte UTF-8 sequence),
/// guaranteeing multi-byte CJK characters split across TCP frames are decoded cleanly.
#[derive(Default)]
pub(crate) struct SseParser {
    byte_buf: Vec<u8>,
    current_event: Option<String>,
    current_data: String,
}

impl SseParser {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    pub(crate) fn feed(&mut self, bytes: &[u8]) -> Vec<SseEvent> {
        self.byte_buf.extend_from_slice(bytes);
        let mut out = Vec::new();

        while let Some(pos) = self.byte_buf.iter().position(|&b| b == b'\n') {
            let mut line_bytes: Vec<u8> = self.byte_buf.drain(..=pos).collect();
            if line_bytes.last() == Some(&b'\n') {
                line_bytes.pop();
            }
            if line_bytes.last() == Some(&b'\r') {
                line_bytes.pop();
            }
            let line = String::from_utf8_lossy(&line_bytes);
            if let Some(ev) = self.process_line(&line) {
                out.push(ev);
            }
        }

        out
    }

    pub(crate) fn finish(&mut self) -> Vec<SseEvent> {
        let mut out = Vec::new();
        if !self.byte_buf.is_empty() {
            let mut tail = std::mem::take(&mut self.byte_buf);
            if tail.last() == Some(&b'\r') {
                tail.pop();
            }
            let line = String::from_utf8_lossy(&tail);
            if let Some(ev) = self.process_line(&line) {
                out.push(ev);
            }
        }
        if !self.current_data.is_empty() {
            out.push(SseEvent {
                event: self.current_event.take(),
                data: std::mem::take(&mut self.current_data),
            });
        } else {
            self.current_event = None;
        }
        out
    }

    fn process_line(&mut self, line: &str) -> Option<SseEvent> {
        if line.is_empty() {
            if !self.current_data.is_empty() {
                return Some(SseEvent {
                    event: self.current_event.take(),
                    data: std::mem::take(&mut self.current_data),
                });
            }
            self.current_event = None;
            return None;
        }

        if line.starts_with(':') {
            return None;
        }

        if let Some(rest) = line.strip_prefix("event:") {
            self.current_event = Some(rest.trim().to_string());
        } else if let Some(rest) = line.strip_prefix("data:") {
            let payload = rest.strip_prefix(' ').unwrap_or(rest);
            if !self.current_data.is_empty() {
                self.current_data.push('\n');
            }
            self.current_data.push_str(payload);
        }

        None
    }
}

/// Normalizes optional base64 image input (stripping any `data:<mime>;base64,` prefix).
/// Returns `Some((mime, raw_base64))` when valid image data is present.
pub(crate) fn normalize_image_input<'a>(
    base64: Option<&'a str>,
    mime: Option<&'a str>,
) -> Option<(&'a str, &'a str)> {
    let raw = base64?.trim();
    if raw.is_empty() {
        return None;
    }

    let explicit_mime = mime.map(str::trim).filter(|m| !m.is_empty());

    if let Some(rest) = raw.strip_prefix("data:") {
        if let Some((header, payload)) = rest.split_once(";base64,") {
            let clean_payload = payload.trim();
            if clean_payload.is_empty() {
                return None;
            }
            let effective_mime = explicit_mime
                .or_else(|| {
                    let h = header.trim();
                    if h.is_empty() {
                        None
                    } else {
                        Some(h)
                    }
                })
                .unwrap_or("image/png");
            return Some((effective_mime, clean_payload));
        }
    }

    Some((explicit_mime.unwrap_or("image/png"), raw))
}

pub(crate) fn truncate_for_error(s: &str, max_chars: usize) -> String {
    let trimmed = s.trim();
    let mut iter = trimmed.chars();
    let head: String = iter.by_ref().take(max_chars).collect();
    if iter.next().is_some() {
        format!("{head}...")
    } else {
        head
    }
}

fn normalize_provider_name(raw: &str) -> String {
    match raw.trim().to_ascii_lowercase().as_str() {
        "anthropic" => "anthropic".to_string(),
        "gemini" => "gemini".to_string(),
        "deepseek" => "deepseek".to_string(),
        "google_web" | "google" => "google_web".to_string(),
        "openai_compat" | "openai" => "openai_compat".to_string(),
        other => other.to_string(),
    }
}

pub async fn stream_translate<F>(
    client: &reqwest::Client,
    cfg: &AppConfig,
    input: &TranslateInput,
    mut on_delta: F,
) -> Result<TranslateResult, String>
where
    F: FnMut(&str, Option<u64>) + Send,
{
    let image = normalize_image_input(input.image_base64.as_deref(), input.image_mime.as_deref());
    if input.text.trim().is_empty() && image.is_none() {
        return Err("输入内容为空".to_string());
    }

    let raw_provider = input
        .provider_override
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(cfg.provider.as_str());
    let provider = normalize_provider_name(raw_provider);

    let model = input
        .model_override
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| active_model_for(cfg, &provider));

    if model.is_empty() {
        return Err(format!("未配置模型或不支持的服务商: {provider}"));
    }

    let mode = input
        .mode
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(cfg.mode.as_str());

    let configured_lang = input
        .target_lang
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(cfg.target_lang.as_str());
    let resolved_lang = detect_target_lang(&input.text, configured_lang);

    let started = Instant::now();
    let mut ttft_ms: Option<u64> = None;
    let mut full_text = String::new();

    {
        let mut emit = |delta: &str| {
            if delta.is_empty() {
                return;
            }
            let first_ttft = if ttft_ms.is_none() {
                let elapsed = started.elapsed().as_millis() as u64;
                ttft_ms = Some(elapsed);
                Some(elapsed)
            } else {
                None
            };
            full_text.push_str(delta);
            on_delta(delta, first_ttft);
        };

        if provider == "google_web" {
            // Google Web Translate expects raw source text without XML boundary tags.
            google_web::translate(client, &input.text, resolved_lang, &mut emit).await?;
        } else {
            let (source_tag, user_text) =
                prompt::build_user_message(&input.text, image.is_some());
            let system_prompt = prompt::build_system_prompt(
                mode,
                resolved_lang,
                configured_lang,
                &input.text,
                &source_tag,
            );

            match provider.as_str() {
                "anthropic" => {
                    anthropic::stream_messages(
                        client,
                        cfg,
                        &model,
                        &system_prompt,
                        &user_text,
                        image,
                        &mut emit,
                    )
                    .await?;
                }
                "gemini" => {
                    gemini::stream_generate_content(
                        client,
                        cfg,
                        &model,
                        &system_prompt,
                        &user_text,
                        image,
                        &mut emit,
                    )
                    .await?;
                }
                "deepseek" => {
                    deepseek::stream_chat_completions(
                        client,
                        cfg,
                        &model,
                        &system_prompt,
                        &user_text,
                        image,
                        &mut emit,
                    )
                    .await?;
                }
                "openai_compat" => {
                    openai_compat::stream_chat_completions(
                        client,
                        cfg,
                        &model,
                        &system_prompt,
                        &user_text,
                        image,
                        &mut emit,
                    )
                    .await?;
                }
                other => {
                    return Err(format!("不支持的服务商: {other}"));
                }
            }
        }
    }

    if full_text.is_empty() {
        return Err("模型未返回任何文本内容".to_string());
    }

    let total_ms = started.elapsed().as_millis() as u64;
    Ok(TranslateResult {
        full_text,
        model,
        provider,
        ttft_ms,
        total_ms,
    })
}

pub async fn test_provider_connection(
    client: &reqwest::Client,
    cfg: &AppConfig,
    provider_override: Option<&str>,
) -> Result<String, String> {
    let input = TranslateInput {
        text: "hello".to_string(),
        image_base64: None,
        image_mime: None,
        target_lang: Some("zh-CN".to_string()),
        mode: Some("translate".to_string()),
        provider_override: provider_override.map(str::to_string),
        model_override: None,
    };

    let result = stream_translate(client, cfg, &input, |_, _| {}).await?;
    Ok(format!("OK ({} · {}ms)", result.model, result.total_ms))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sse_parser_handles_byte_split_utf8_and_crlf() {
        let raw = "event: content_block_delta\r\ndata: {\"text\":\"你好世界\"}\r\n\r\n: keep-alive\n\ndata: line1\ndata: line2\n\n";
        let mut parser = SseParser::new();
        let mut events = Vec::new();
        // Feed 1 byte at a time to stress-test multi-byte UTF-8 and CRLF boundary splitting
        for b in raw.as_bytes() {
            events.extend(parser.feed(&[*b]));
        }
        events.extend(parser.finish());

        assert_eq!(events.len(), 2);
        assert_eq!(events[0].event.as_deref(), Some("content_block_delta"));
        assert_eq!(events[0].data, "{\"text\":\"你好世界\"}");
        assert_eq!(events[1].event, None);
        assert_eq!(events[1].data, "line1\nline2");
    }

    #[test]
    fn sse_parser_flushes_final_event_without_trailing_blank_line() {
        let mut parser = SseParser::new();
        let mut events = parser.feed(b"data: {\"ok\":true}");
        assert!(events.is_empty());
        events.extend(parser.finish());
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].data, "{\"ok\":true}");
    }

    #[test]
    fn normalize_image_input_handles_raw_and_data_uri() {
        assert_eq!(normalize_image_input(None, None), None);
        assert_eq!(normalize_image_input(Some("  "), None), None);
        assert_eq!(
            normalize_image_input(Some("YWJj"), None),
            Some(("image/png", "YWJj"))
        );
        assert_eq!(
            normalize_image_input(Some("YWJj"), Some("image/webp")),
            Some(("image/webp", "YWJj"))
        );
        assert_eq!(
            normalize_image_input(Some("data:image/jpeg;base64,YWJj"), None),
            Some(("image/jpeg", "YWJj"))
        );
        assert_eq!(
            normalize_image_input(Some("data:image/jpeg;base64,YWJj"), Some("image/png")),
            Some(("image/png", "YWJj"))
        );
    }
}
