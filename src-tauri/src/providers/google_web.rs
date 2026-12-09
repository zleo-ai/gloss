use serde_json::Value;

use crate::providers::truncate_for_error;

const GOOGLE_WEB_USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";

pub(crate) fn map_target_lang(target_lang: &str) -> &'static str {
    match target_lang.trim().to_ascii_lowercase().as_str() {
        "zh-cn" | "zh" | "zh-hans" => "zh-CN",
        "en" | "en-us" | "en-gb" => "en",
        "ja" | "jp" | "ja-jp" => "ja",
        _ => "zh-CN",
    }
}

pub(crate) fn build_endpoint_url(target_lang: &str) -> String {
    let tl = map_target_lang(target_lang);
    format!(
        "https://translate.googleapis.com/translate_a/single?client=gtx&sl=auto&tl={tl}&dt=t&dt=bd&dt=rm"
    )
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

    let url = build_endpoint_url(resolved_target_lang);
    let form_body = format!("q={}", percent_encode_form_value(source_text));

    let resp = client
        .post(&url)
        .header("user-agent", GOOGLE_WEB_USER_AGENT)
        .header(
            "content-type",
            "application/x-www-form-urlencoded; charset=utf-8",
        )
        .header("accept", "application/json, text/plain, */*")
        .body(form_body)
        .send()
        .await
        .map_err(|e| format!("连接 Google 网页翻译失败: {e}"))?;

    if !resp.status().is_success() {
        let status = resp.status().as_u16();
        let body = resp.text().await.unwrap_or_default();
        let summary = truncate_for_error(&body, 180);
        if summary.is_empty() || summary.starts_with('<') {
            return Err(format!("Google 网页翻译请求失败 (HTTP {status})"));
        }
        return Err(format!("Google 网页翻译请求失败 (HTTP {status}): {summary}"));
    }

    let body = resp
        .text()
        .await
        .map_err(|e| format!("读取 Google 网页翻译响应失败: {e}"))?;

    let translated = parse_response_json(&body, source_text, resolved_target_lang)?;
    on_delta(&translated);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn endpoint_url_and_form_encoding() {
        assert_eq!(
            build_endpoint_url("zh-CN"),
            "https://translate.googleapis.com/translate_a/single?client=gtx&sl=auto&tl=zh-CN&dt=t&dt=bd&dt=rm"
        );
        assert_eq!(
            build_endpoint_url("en"),
            "https://translate.googleapis.com/translate_a/single?client=gtx&sl=auto&tl=en&dt=t&dt=bd&dt=rm"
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
    fn rejects_empty_or_malformed_response() {
        assert!(parse_response_json("{}", "hello", "zh-CN").is_err());
        assert!(parse_response_json("[[], null, \"en\"]", "hello", "zh-CN").is_err());
    }
}
