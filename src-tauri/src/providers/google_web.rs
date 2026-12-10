use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::Value;

use crate::providers::truncate_for_error;

const GOOGLE_WEB_USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";
const MAX_GOOGLE_CHUNK_CHARS: usize = 4_200;
const GTX_SINGLE_COOLDOWN_MS: u64 = 5 * 60 * 1000;

static GTX_SINGLE_COOLDOWN_UNTIL_MS: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum GoogleEndpoint {
    GtxSingle,
    WebBatchExecute,
    Clients5ChromeEx,
    GoogleApisT,
}

impl GoogleEndpoint {
    fn name(self) -> &'static str {
        match self {
            GoogleEndpoint::GtxSingle => "gtx_single",
            GoogleEndpoint::WebBatchExecute => "web_batchexecute",
            GoogleEndpoint::Clients5ChromeEx => "clients5_chrome_ex",
            GoogleEndpoint::GoogleApisT => "googleapis_t",
        }
    }
}

fn now_epoch_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

pub(crate) fn map_target_lang(target_lang: &str) -> &'static str {
    match target_lang.trim().to_ascii_lowercase().as_str() {
        "zh-cn" | "zh" | "zh-hans" => "zh-CN",
        "en" | "en-us" | "en-gb" => "en",
        "ja" | "jp" | "ja-jp" => "ja",
        _ => "zh-CN",
    }
}

pub(crate) fn build_gtx_single_url(target_lang: &str, include_dict: bool) -> String {
    let tl = map_target_lang(target_lang);
    if include_dict {
        format!(
            "https://translate.googleapis.com/translate_a/single?client=gtx&sl=auto&tl={tl}&dt=t&dt=bd&dt=rm"
        )
    } else {
        format!("https://translate.googleapis.com/translate_a/single?client=gtx&sl=auto&tl={tl}&dt=t")
    }
}

pub(crate) fn build_batchexecute_url(target_lang: &str) -> String {
    let tl = map_target_lang(target_lang);
    format!(
        "https://translate.google.com/_/TranslateWebserverUi/data/batchexecute?rpcids=MkEWBc&hl={tl}&soc-app=1&soc-platform=1&soc-device=1"
    )
}

pub(crate) fn build_batchexecute_body(source_text: &str, target_lang: &str) -> String {
    let tl = map_target_lang(target_lang);
    let inner = serde_json::json!([[source_text, "auto", tl, true], [1]]).to_string();
    let outer = serde_json::json!([[["MkEWBc", inner, Value::Null, "generic"]]]).to_string();
    format!("f.req={}", percent_encode_form_value(&outer))
}

pub(crate) fn build_clients5_url(target_lang: &str) -> String {
    let tl = map_target_lang(target_lang);
    format!("https://clients5.google.com/translate_a/t?client=dict-chrome-ex&sl=auto&tl={tl}")
}

pub(crate) fn build_googleapis_t_url(target_lang: &str) -> String {
    let tl = map_target_lang(target_lang);
    format!("https://translate.googleapis.com/translate_a/t?client=gtx&sl=auto&tl={tl}")
}

pub(crate) fn percent_encode_form_value(input: &str) -> String {
    let mut out = String::with_capacity(input.len() + 16);
    for byte in input.as_bytes() {
        match *byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(*byte as char);
            }
            other => {
                out.push('%');
                let hi = (other >> 4) & 0x0F;
                let lo = other & 0x0F;
                out.push(hex_digit(hi));
                out.push(hex_digit(lo));
            }
        }
    }
    out
}

fn hex_digit(nibble: u8) -> char {
    match nibble {
        0..=9 => (b'0' + nibble) as char,
        10..=15 => (b'A' + (nibble - 10)) as char,
        _ => '0',
    }
}

fn abbreviate_pos(pos: &str) -> &str {
    match pos.trim().to_ascii_lowercase().as_str() {
        "noun" => "n.",
        "verb" => "v.",
        "adjective" => "adj.",
        "adverb" => "adv.",
        "preposition" => "prep.",
        "conjunction" => "conj.",
        "pronoun" => "pron.",
        "interjection" => "interj.",
        "exclamation" => "excl.",
        "abbreviation" => "abbr.",
        "article" => "art.",
        _ => pos.trim(),
    }
}

fn is_short_term(source_text: &str) -> bool {
    let trimmed = source_text.trim();
    !trimmed.is_empty()
        && !trimmed.contains('\n')
        && !trimmed.contains('\r')
        && trimmed.split_whitespace().count() <= 3
        && trimmed.chars().count() <= 48
}

/// Splits long input into UTF-8-safe slices of at most `max_chars` characters,
/// preferring paragraph, line, or whitespace boundaries.
pub(crate) fn split_into_chunks(text: &str, max_chars: usize) -> Vec<&str> {
    if max_chars == 0 || text.chars().count() <= max_chars {
        return vec![text];
    }

    let mut chunks = Vec::new();
    let mut rest = text;

    while !rest.is_empty() {
        if rest.chars().count() <= max_chars {
            chunks.push(rest);
            break;
        }

        let limit_byte = rest
            .char_indices()
            .nth(max_chars)
            .map(|(idx, _)| idx)
            .unwrap_or(rest.len());
        let window = &rest[..limit_byte];

        let split_at = window
            .rfind("\n\n")
            .filter(|&i| i > limit_byte / 3)
            .map(|i| i + 2)
            .or_else(|| {
                window
                    .rfind('\n')
                    .filter(|&i| i > limit_byte / 3)
                    .map(|i| i + 1)
            })
            .or_else(|| {
                window
                    .rfind(|c: char| c.is_whitespace())
                    .filter(|&i| i > limit_byte / 3)
                    .map(|i| i + 1)
            })
            .unwrap_or(limit_byte);

        let (head, tail) = rest.split_at(split_at);
        if !head.is_empty() {
            chunks.push(head);
        }
        rest = tail;
    }

    chunks
}

pub(crate) fn parse_response_json(
    body: &str,
    source_text: &str,
    target_lang: &str,
) -> Result<String, String> {
    let root: Value =
        serde_json::from_str(body).map_err(|e| format!("解析 Google 网页翻译响应失败: {e}"))?;
    let Some(arr) = root.as_array() else {
        return Err("Google 网页翻译响应格式异常".to_string());
    };

    let mut primary = String::new();
    let mut source_phonetic: Option<String> = None;

    if let Some(sentences) = arr.first().and_then(Value::as_array) {
        for seg in sentences {
            let Some(parts) = seg.as_array() else {
                continue;
            };
            if let Some(t) = parts.first().and_then(Value::as_str) {
                primary.push_str(t);
            } else if source_phonetic.is_none() {
                if let Some(rm) = parts.get(3).and_then(Value::as_str) {
                    let rm_trimmed = rm.trim();
                    if !rm_trimmed.is_empty()
                        && !rm_trimmed.eq_ignore_ascii_case(source_text.trim())
                    {
                        source_phonetic = Some(rm_trimmed.to_string());
                    }
                }
            }
        }
    }

    let primary_trimmed = primary.trim();
    if primary_trimmed.is_empty() {
        return Err("Google 网页翻译未返回有效译文".to_string());
    }

    if !is_short_term(source_text) {
        return Ok(primary_trimmed.to_string());
    }

    let sep = if map_target_lang(target_lang) == "zh-CN" {
        "；"
    } else {
        ", "
    };

    let mut dict_lines: Vec<String> = Vec::new();
    if let Some(dict_groups) = arr.get(1).and_then(Value::as_array) {
        for group in dict_groups {
            let Some(items) = group.as_array() else {
                continue;
            };
            let pos_raw = items.first().and_then(Value::as_str).unwrap_or("").trim();
            let Some(terms) = items.get(1).and_then(Value::as_array) else {
                continue;
            };
            let glosses: Vec<&str> = terms
                .iter()
                .filter_map(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .take(6)
                .collect();
            if glosses.is_empty() {
                continue;
            }
            if pos_raw.is_empty() {
                dict_lines.push(glosses.join(sep));
            } else {
                let pos = abbreviate_pos(pos_raw);
                dict_lines.push(format!("*{pos}* {}", glosses.join(sep)));
            }
        }
    }

    if source_phonetic.is_none() && dict_lines.is_empty() {
        return Ok(primary_trimmed.to_string());
    }

    let mut out = String::from(primary_trimmed);
    if let Some(phonetic) = source_phonetic {
        out.push_str(&format!("\n`/{phonetic}/`"));
    }
    if !dict_lines.is_empty() {
        out.push('\n');
        for line in dict_lines {
            out.push('\n');
            out.push_str(&line);
        }
    }
    Ok(out)
}

fn needs_space_between_segments(prev: &str, next: &str, target_lang: &str) -> bool {
    let Some(last_ch) = prev.chars().last() else {
        return false;
    };
    let Some(first_ch) = next.chars().next() else {
        return false;
    };
    if last_ch.is_whitespace() || first_ch.is_whitespace() {
        return false;
    }
    if map_target_lang(target_lang) == "en" {
        return true;
    }
    last_ch.is_ascii_alphanumeric() && first_ch.is_ascii_alphanumeric()
}

/// Parses Google Translate's `batchexecute` (`MkEWBc`) response envelope.
pub(crate) fn parse_batchexecute_response(
    body: &str,
    target_lang: &str,
) -> Result<String, String> {
    let mut inner_json_str: Option<String> = None;

    for raw_line in body.lines() {
        let line = raw_line.trim();
        if !line.starts_with('[') || !line.contains("\"MkEWBc\"") {
            continue;
        }
        let Ok(outer) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        let Some(entries) = outer.as_array() else {
            continue;
        };
        for entry in entries {
            let Some(parts) = entry.as_array() else {
                continue;
            };
            if parts.first().and_then(Value::as_str) == Some("wrb.fr")
                && parts.get(1).and_then(Value::as_str) == Some("MkEWBc")
            {
                if let Some(payload) = parts.get(2).and_then(Value::as_str) {
                    inner_json_str = Some(payload.to_string());
                    break;
                }
            }
        }
        if inner_json_str.is_some() {
            break;
        }
    }

    let Some(payload_str) = inner_json_str else {
        return Err("Google 网页 RPC 响应中未找到有效译文负载".to_string());
    };

    let inner: Value = serde_json::from_str(&payload_str)
        .map_err(|e| format!("解析 Google 网页 RPC 负载失败: {e}"))?;

    let mut combined = String::new();
    if let Some(segments) = inner
        .get(1)
        .and_then(|v| v.get(0))
        .and_then(|v| v.get(0))
        .and_then(|v| v.get(5))
        .and_then(Value::as_array)
    {
        for seg in segments {
            if let Some(text) = seg.as_array().and_then(|a| a.first()).and_then(Value::as_str) {
                if !text.is_empty() {
                    if needs_space_between_segments(&combined, text, target_lang) {
                        combined.push(' ');
                    }
                    combined.push_str(text);
                }
            }
        }
    }

    if combined.trim().is_empty() {
        if let Some(fallback) = inner
            .get(1)
            .and_then(|v| v.get(0))
            .and_then(|v| v.get(0))
            .and_then(|v| v.get(0))
            .and_then(Value::as_str)
        {
            combined.push_str(fallback);
        }
    }

    let trimmed = combined.trim();
    if trimmed.is_empty() {
        return Err("Google 网页 RPC 未返回有效译文".to_string());
    }
    Ok(trimmed.to_string())
}

/// Parses `/translate_a/t` JSON responses from `clients5.google.com` or `translate.googleapis.com`.
pub(crate) fn parse_translate_a_t_response(body: &str) -> Result<String, String> {
    let root: Value =
        serde_json::from_str(body).map_err(|e| format!("解析 Google 备用接口响应失败: {e}"))?;

    let extracted = match &root {
        Value::String(s) => Some(s.clone()),
        Value::Array(items) => {
            let mut out = String::new();
            for item in items {
                match item {
                    Value::String(s) => out.push_str(s),
                    Value::Array(pair) => {
                        if let Some(first) = pair.first().and_then(Value::as_str) {
                            out.push_str(first);
                        }
                    }
                    _ => {}
                }
            }
            if out.trim().is_empty() {
                None
            } else {
                Some(out)
            }
        }
        Value::Object(map) => map
            .get("sentences")
            .and_then(Value::as_array)
            .map(|sentences| {
                sentences
                    .iter()
                    .filter_map(|s| s.get("trans").and_then(Value::as_str))
                    .collect::<String>()
            })
            .filter(|s| !s.trim().is_empty()),
        _ => None,
    };

    extracted
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "Google 备用接口未返回有效译文".to_string())
}

enum EndpointError {
    RateLimited(String),
    Other(String),
}

async fn call_endpoint(
    client: &reqwest::Client,
    endpoint: GoogleEndpoint,
    source_text: &str,
    resolved_target_lang: &str,
) -> Result<String, EndpointError> {
    let req = match endpoint {
        GoogleEndpoint::GtxSingle => {
            let url = build_gtx_single_url(resolved_target_lang, is_short_term(source_text));
            let form_body = format!("q={}", percent_encode_form_value(source_text));
            client
                .post(&url)
                .header("user-agent", GOOGLE_WEB_USER_AGENT)
                .header("accept-language", "zh-CN,zh;q=0.9,en;q=0.8")
                .header(
                    "content-type",
                    "application/x-www-form-urlencoded; charset=utf-8",
                )
                .header("accept", "application/json, text/plain, */*")
                .body(form_body)
        }
        GoogleEndpoint::WebBatchExecute => {
            let url = build_batchexecute_url(resolved_target_lang);
            let body = build_batchexecute_body(source_text, resolved_target_lang);
            client
                .post(&url)
                .header("user-agent", GOOGLE_WEB_USER_AGENT)
                .header("accept-language", "zh-CN,zh;q=0.9,en;q=0.8")
                .header("origin", "https://translate.google.com")
                .header("referer", "https://translate.google.com/")
                .header(
                    "content-type",
                    "application/x-www-form-urlencoded;charset=UTF-8",
                )
                .header("accept", "*/*")
                .body(body)
        }
        GoogleEndpoint::Clients5ChromeEx => {
            let url = build_clients5_url(resolved_target_lang);
            let form_body = format!("q={}", percent_encode_form_value(source_text));
            client
                .post(&url)
                .header("user-agent", GOOGLE_WEB_USER_AGENT)
                .header("accept-language", "zh-CN,zh;q=0.9,en;q=0.8")
                .header(
                    "content-type",
                    "application/x-www-form-urlencoded; charset=utf-8",
                )
                .header("accept", "application/json, text/plain, */*")
                .body(form_body)
        }
        GoogleEndpoint::GoogleApisT => {
            let url = build_googleapis_t_url(resolved_target_lang);
            let form_body = format!("q={}", percent_encode_form_value(source_text));
            client
                .post(&url)
                .header("user-agent", GOOGLE_WEB_USER_AGENT)
                .header("accept-language", "zh-CN,zh;q=0.9,en;q=0.8")
                .header(
                    "content-type",
                    "application/x-www-form-urlencoded; charset=utf-8",
                )
                .header("accept", "application/json, text/plain, */*")
                .body(form_body)
        }
    };

    let resp = req
        .send()
        .await
        .map_err(|e| EndpointError::Other(format!("连接 Google 网页翻译失败: {e}")))?;

    let status = resp.status();
    if !status.is_success() {
        let code = status.as_u16();
        let body = resp.text().await.unwrap_or_default();
        let summary = truncate_for_error(&body, 160);
        let msg = if summary.is_empty() || summary.starts_with('<') {
            format!("Google 网页翻译请求失败 (HTTP {code})")
        } else {
            format!("Google 网页翻译请求失败 (HTTP {code}): {summary}")
        };
        crate::logger::log_info(
            "google_web",
            &format!("endpoint={} status={code}", endpoint.name()),
        );
        if code == 429 {
            return Err(EndpointError::RateLimited(msg));
        }
        return Err(EndpointError::Other(msg));
    }

    let body = resp
        .text()
        .await
        .map_err(|e| EndpointError::Other(format!("读取 Google 网页翻译响应失败: {e}")))?;

    let parsed = match endpoint {
        GoogleEndpoint::GtxSingle => parse_response_json(&body, source_text, resolved_target_lang),
        GoogleEndpoint::WebBatchExecute => parse_batchexecute_response(&body, resolved_target_lang),
        GoogleEndpoint::Clients5ChromeEx | GoogleEndpoint::GoogleApisT => {
            parse_translate_a_t_response(&body)
        }
    };

    match parsed {
        Ok(text) => {
            crate::logger::log_info(
                "google_web",
                &format!(
                    "endpoint={} status=200 out_chars={}",
                    endpoint.name(),
                    text.chars().count()
                ),
            );
            Ok(text)
        }
        Err(err) => {
            crate::logger::log_info(
                "google_web",
                &format!("endpoint={} parse_error", endpoint.name()),
            );
            Err(EndpointError::Other(err))
        }
    }
}

fn select_endpoint_order(now_ms: u64, is_short: bool) -> [GoogleEndpoint; 4] {
    let cooldown_until = GTX_SINGLE_COOLDOWN_UNTIL_MS.load(Ordering::Relaxed);
    if !is_short || cooldown_until > now_ms {
        [
            GoogleEndpoint::WebBatchExecute,
            GoogleEndpoint::Clients5ChromeEx,
            GoogleEndpoint::GoogleApisT,
            GoogleEndpoint::GtxSingle,
        ]
    } else {
        [
            GoogleEndpoint::GtxSingle,
            GoogleEndpoint::WebBatchExecute,
            GoogleEndpoint::Clients5ChromeEx,
            GoogleEndpoint::GoogleApisT,
        ]
    }
}

async fn translate_chunk_with_fallback(
    client: &reqwest::Client,
    chunk: &str,
    resolved_target_lang: &str,
) -> Result<String, String> {
    let now_ms = now_epoch_ms();
    let order = select_endpoint_order(now_ms, is_short_term(chunk));
    let mut saw_rate_limit = false;
    let mut last_error: Option<String> = None;

    for endpoint in order {
        match call_endpoint(client, endpoint, chunk, resolved_target_lang).await {
            Ok(translated) => return Ok(translated),
            Err(EndpointError::RateLimited(msg)) => {
                saw_rate_limit = true;
                last_error = Some(msg);
                if endpoint == GoogleEndpoint::GtxSingle {
                    GTX_SINGLE_COOLDOWN_UNTIL_MS
                        .store(now_ms.saturating_add(GTX_SINGLE_COOLDOWN_MS), Ordering::Relaxed);
                }
            }
            Err(EndpointError::Other(msg)) => {
                last_error = Some(msg);
            }
        }
    }

    if saw_rate_limit {
        Err("Google 网页翻译触发了频率限制（HTTP 429），已自动尝试多条备用线路仍受限，请稍后重试或切换代理节点。".to_string())
    } else {
        Err(last_error.unwrap_or_else(|| "Google 网页翻译请求失败".to_string()))
    }
}

pub(crate) async fn translate<F>(
    client: &reqwest::Client,
    source_text: &str,
    resolved_target_lang: &str,
    on_delta: &mut F,
) -> Result<(), String>
where
    F: FnMut(&str) + Send,
{
    let trimmed = source_text.trim();
    if trimmed.is_empty() {
        return Err("Google 网页翻译仅支持非空文本输入。".to_string());
    }

    let chunks = split_into_chunks(source_text, MAX_GOOGLE_CHUNK_CHARS);
    for (idx, chunk) in chunks.iter().enumerate() {
        if chunk.trim().is_empty() {
            continue;
        }
        let translated = translate_chunk_with_fallback(client, chunk, resolved_target_lang).await?;
        if idx > 0 {
            on_delta("\n\n");
        }
        on_delta(&translated);
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn endpoint_url_and_form_encoding() {
        assert_eq!(
            build_gtx_single_url("zh-CN", true),
            "https://translate.googleapis.com/translate_a/single?client=gtx&sl=auto&tl=zh-CN&dt=t&dt=bd&dt=rm"
        );
        assert_eq!(
            build_gtx_single_url("en", true),
            "https://translate.googleapis.com/translate_a/single?client=gtx&sl=auto&tl=en&dt=t&dt=bd&dt=rm"
        );
        assert_eq!(
            build_gtx_single_url("zh-CN", false),
            "https://translate.googleapis.com/translate_a/single?client=gtx&sl=auto&tl=zh-CN&dt=t"
        );
        assert_eq!(
            percent_encode_form_value("Hello & 世界\nline2"),
            "Hello%20%26%20%E4%B8%96%E7%95%8C%0Aline2"
        );
    }

    #[test]
    fn parses_multi_sentence_translation_cleanly() {
        let json = r#"[
            [
                ["你好，世界。", "Hello, world. ", null, null, 10],
                ["这是第二句。", "This is the second sentence.", null, null, 10]
            ],
            null,
            "en"
        ]"#;
        let out = parse_response_json(
            json,
            "Hello, world. This is the second sentence.",
            "zh-CN",
        )
        .expect("should parse multi-sentence translation");
        assert_eq!(out, "你好，世界。这是第二句。");
    }

    #[test]
    fn parses_short_word_with_phonetic_and_dictionary_entries() {
        let json = r#"[
            [
                ["短暂的", "ephemeral", null, null, 10],
                [null, null, "duǎnzàn de", "əˈfem(ə)rəl"]
            ],
            [
                ["adjective", ["短暂", "瞬息", "朝生暮死"], [], "adjective", 3],
                ["noun", ["朝生暮死的生物", "短命的事物"], [], "noun", 1]
            ],
            "en"
        ]"#;
        let out = parse_response_json(json, "ephemeral", "zh-CN")
            .expect("should parse dictionary response");
        assert!(out.starts_with("短暂的"));
        assert!(out.contains("`/əˈfem(ə)rəl/`"));
        assert!(out.contains("*adj.* 短暂；瞬息；朝生暮死"));
        assert!(out.contains("*n.* 朝生暮死的生物；短命的事物"));
    }

    #[test]
    fn parses_batchexecute_response_for_zh_and_en() {
        let zh_inner = serde_json::json!([
            null,
            [[[null, null, null, null, null, [
                ["第一句。"],
                ["\n第二段。"],
                ["\n\n- 要点一"]
            ]]]]
        ])
        .to_string();
        let zh_body = format!(
            ")]}}'\n\n{}\n",
            serde_json::json!([["wrb.fr", "MkEWBc", zh_inner, null, null, null, "generic"]])
        );
        let out_zh = parse_batchexecute_response(&zh_body, "zh-CN")
            .expect("should parse zh batchexecute response");
        assert_eq!(out_zh, "第一句。\n第二段。\n\n- 要点一");

        let en_inner = serde_json::json!([
            null,
            [[[null, null, null, null, null, [
                ["First sentence."],
                ["Second sentence."],
                ["\n\nSecond paragraph."]
            ]]]]
        ])
        .to_string();
        let en_body = format!(
            ")]}}'\n\n{}\n",
            serde_json::json!([["wrb.fr", "MkEWBc", en_inner, null, null, null, "generic"]])
        );
        let out_en = parse_batchexecute_response(&en_body, "en")
            .expect("should parse en batchexecute response");
        assert_eq!(out_en, "First sentence. Second sentence.\n\nSecond paragraph.");
    }

    #[test]
    fn parses_translate_a_t_variants() {
        assert_eq!(
            parse_translate_a_t_response(r#"[["你好世界\n第二行","en"]]"#).unwrap(),
            "你好世界\n第二行"
        );
        assert_eq!(
            parse_translate_a_t_response(r#"["Hello world."]"#).unwrap(),
            "Hello world."
        );
        assert!(parse_translate_a_t_response("[]").is_err());
    }

    #[test]
    fn split_into_chunks_preserves_boundaries_and_utf8() {
        assert_eq!(split_into_chunks("short text", 100), vec!["short text"]);
        let text = "第一段内容在这里。\n\n第二段内容在这里。\n\n第三段内容在这里。";
        let chunks = split_into_chunks(text, 16);
        assert!(chunks.len() >= 2);
        assert_eq!(chunks.concat(), text);
    }

    #[test]
    fn rejects_empty_or_malformed_response() {
        assert!(parse_response_json("{}", "hello", "zh-CN").is_err());
        assert!(parse_response_json("[[], null, \"en\"]", "hello", "zh-CN").is_err());
        assert!(parse_batchexecute_response(")]}'\n\n[]", "zh-CN").is_err());
    }

    #[tokio::test]
    #[ignore = "hits live Google Translate web endpoints over the network"]
    async fn live_e2e_google_web_endpoints() {
        let client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(15))
            .build()
            .expect("client");
        let sample = "I checked: the review path has never been run end to end.\n\n- Send PR content;\n- Verify results.";

        let mut merged = String::new();
        translate(&client, sample, "zh-CN", &mut |delta| {
            merged.push_str(delta);
        })
        .await
        .expect("google web translate with fallback should succeed");
        assert!(merged.contains("检查") || merged.contains("查") || merged.contains("审查"));

        // Verify fallback endpoints directly via reqwest too.
        let batch = call_endpoint(&client, GoogleEndpoint::WebBatchExecute, sample, "zh-CN")
            .await
            .map_err(|e| match e {
                EndpointError::RateLimited(m) | EndpointError::Other(m) => m,
            })
            .expect("batchexecute fallback should succeed");
        assert!(!batch.trim().is_empty());

        let c5 = call_endpoint(&client, GoogleEndpoint::Clients5ChromeEx, sample, "zh-CN")
            .await
            .map_err(|e| match e {
                EndpointError::RateLimited(m) | EndpointError::Other(m) => m,
            })
            .expect("clients5 fallback should succeed");
        assert!(!c5.trim().is_empty());
    }
}
