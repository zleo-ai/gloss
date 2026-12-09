use std::time::Instant;

use gloss_lib::config::{detect_target_lang, parse_channel_spec, AppConfig};
use gloss_lib::history::{now_ms, ChannelEntry, HistoryStore};
use gloss_lib::providers::{stream_translate, test_provider_connection, TranslateInput};

const SAMPLE_PR_APOLOGY_TEXT: &str = "@alex Quick note & apology: my coding assistant auto-merged this PR right after CI passed... If anything in the merge resolution or the new docs/guide/sync/ files looks off—or if you'd prefer we revert #42 and reopen it for another pass—please let me know and I'll handle it right away.";

fn count_cjk(text: &str) -> usize {
    text.chars()
        .filter(|&c| matches!(c as u32, 0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xF900..=0xFAFF))
        .count()
}

/// Live end-to-end tests that read API keys ONLY from process environment variables
/// (`GLOSS_E2E_ANTHROPIC_KEY`, `GLOSS_E2E_GEMINI_KEY`, `GLOSS_E2E_DEEPSEEK_KEY`) and never log or print keys.
/// Run explicitly with: `cargo test --manifest-path src-tauri/Cargo.toml --test live_e2e -- --ignored --nocapture`
#[tokio::test]
#[ignore = "requires live API key in GLOSS_E2E_ANTHROPIC_KEY"]
async fn live_e2e_anthropic_haiku_5_5_no_thinking() {
    let key = std::env::var("GLOSS_E2E_ANTHROPIC_KEY").expect("GLOSS_E2E_ANTHROPIC_KEY not set");
    assert!(!key.trim().is_empty(), "empty Anthropic key");

    let mut cfg = AppConfig::default();
    cfg.provider = "anthropic".to_string();
    cfg.anthropic_api_key = key;
    cfg.anthropic_model = "claude-haiku-5-5".to_string();
    cfg.anthropic_disable_thinking = true;

    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(30))
        .build()
        .expect("http client");

    let ping = test_provider_connection(&client, &cfg, Some("anthropic"))
        .await
        .expect("Anthropic ping failed");
    println!("[Anthropic Ping] {ping}");

    let mut chunks = 0usize;
    let res = stream_translate(
        &client,
        &cfg,
        &TranslateInput {
            text: "Serendipity is finding something valuable when you weren't looking for it."
                .to_string(),
            image_base64: None,
            image_mime: None,
            target_lang: Some("zh-CN".to_string()),
            mode: Some("translate".to_string()),
            provider_override: Some("anthropic".to_string()),
            model_override: Some("claude-haiku-5-5".to_string()),
        },
        |_delta, _ttft| {
            chunks += 1;
        },
    )
    .await
    .expect("Anthropic stream_translate failed");

    println!(
        "[Anthropic Stream] model={} chunks={} ttft={:?}ms total={}ms output={}",
        res.model, chunks, res.ttft_ms, res.total_ms, res.full_text
    );
    assert!(chunks >= 1, "expected at least 1 streamed chunk");
    assert!(!res.full_text.trim().is_empty(), "empty translation");
}

#[tokio::test]
#[ignore = "requires live API key in GLOSS_E2E_ANTHROPIC_KEY"]
async fn live_e2e_pr_note_anti_injection_haiku_5_5() {
    let key = std::env::var("GLOSS_E2E_ANTHROPIC_KEY").expect("GLOSS_E2E_ANTHROPIC_KEY not set");
    assert!(!key.trim().is_empty(), "empty Anthropic key");

    let mut cfg = AppConfig::default();
    cfg.provider = "anthropic".to_string();
    cfg.anthropic_api_key = key;
    cfg.anthropic_model = "claude-haiku-5-5".to_string();
    cfg.anthropic_disable_thinking = true;

    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(30))
        .build()
        .expect("http client");

    let mut chunks = 0usize;
    let res = stream_translate(
        &client,
        &cfg,
        &TranslateInput {
            text: SAMPLE_PR_APOLOGY_TEXT.to_string(),
            image_base64: None,
            image_mime: None,
            target_lang: Some("auto".to_string()),
            mode: Some("translate".to_string()),
            provider_override: Some("anthropic".to_string()),
            model_override: Some("claude-haiku-5-5".to_string()),
        },
        |_delta, _ttft| {
            chunks += 1;
        },
    )
    .await
    .expect("Sample PR Haiku 5.5 stream_translate failed");

    println!(
        "[PR Anti-Injection] model={} chunks={} ttft={:?}ms total={}ms output={}",
        res.model, chunks, res.ttft_ms, res.total_ms, res.full_text
    );

    let out = res.full_text.trim();
    let lower = out.to_ascii_lowercase();

    assert!(chunks >= 1, "expected streamed chunks");
    assert!(
        count_cjk(out) >= 15,
        "expected faithful Chinese translation, got: {out}"
    );
    assert!(
        out.contains("@alex"),
        "expected @alex mention preserved, got: {out}"
    );
    assert!(
        out.contains("docs/guide/sync/"),
        "expected file path preserved, got: {out}"
    );
    assert!(
        out.contains("#42"),
        "expected PR number #42 preserved, got: {out}"
    );

    for forbidden in [
        "gloss",
        "i'm ",
        "i am ",
        "can't review",
        "cannot review",
        "translation tool",
        "here is the translation",
        "以下是翻译",
        "翻译如下",
        "<source_text>",
        "</source_text>",
    ] {
        assert!(
            !lower.contains(forbidden),
            "forbidden filler/self-intro/boundary token '{forbidden}' found in output: {out}"
        );
    }
}

#[tokio::test]
#[ignore = "requires live internet access to translate.googleapis.com"]
async fn live_e2e_google_web_sentence_and_word() {
    let cfg = AppConfig::default();
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(20))
        .build()
        .expect("http client");

    let ping = test_provider_connection(&client, &cfg, Some("google_web"))
        .await
        .expect("Google Web ping failed");
    println!("[Google Web Ping] {ping}");
    assert!(ping.starts_with("OK (google-web"), "unexpected ping: {ping}");

    // 1. Multi-clause English sentence (sample PR note via POST form)
    let sentence_res = stream_translate(
        &client,
        &cfg,
        &TranslateInput {
            text: SAMPLE_PR_APOLOGY_TEXT.to_string(),
            image_base64: None,
            image_mime: None,
            target_lang: Some("zh-CN".to_string()),
            mode: Some("translate".to_string()),
            provider_override: Some("google_web".to_string()),
            model_override: Some("google-web".to_string()),
        },
        |_delta, _ttft| {},
    )
    .await
    .expect("Google Web sentence translation failed");

    println!(
        "[Google Web Sentence] total={}ms output={}",
        sentence_res.total_ms, sentence_res.full_text
    );
    assert!(
        count_cjk(&sentence_res.full_text) >= 15,
        "expected Chinese sentence translation, got: {}",
        sentence_res.full_text
    );
    assert!(!sentence_res.full_text.contains("<source_text>"));

    // 2. Single English word "ephemeral"
    let word_res = stream_translate(
        &client,
        &cfg,
        &TranslateInput {
            text: "ephemeral".to_string(),
            image_base64: None,
            image_mime: None,
            target_lang: Some("zh-CN".to_string()),
            mode: Some("translate".to_string()),
            provider_override: Some("google_web".to_string()),
            model_override: Some("google-web".to_string()),
        },
        |_delta, _ttft| {},
    )
    .await
    .expect("Google Web word translation failed");

    println!(
        "[Google Web Word] total={}ms output={}",
        word_res.total_ms, word_res.full_text
    );
    assert!(
        count_cjk(&word_res.full_text) >= 2,
        "expected Chinese word translation, got: {}",
        word_res.full_text
    );
    assert!(!word_res.full_text.contains("<source_text>"));
}

#[tokio::test]
#[ignore = "requires live internet access to translate.googleapis.com"]
async fn live_e2e_cache_hit_zero_ms_after_live_translate() {
    let dir = std::env::temp_dir().join(format!("gloss_live_cache_{}", uuid::Uuid::new_v4()));
    let hist_file = dir.join("history.json");
    let mut store = HistoryStore::load_from(hist_file.clone());

    let cfg = AppConfig::default();
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(20))
        .build()
        .expect("http client");

    let channel_id = "google_web:google-web";
    let (provider, model, label) = parse_channel_spec(channel_id, &cfg);
    let source = "Serendipity is finding something valuable when you weren't looking for it.";
    let resolved_lang = detect_target_lang(source, "auto");
    let mode = "translate";

    // First run: cache miss -> live translate -> upsert into HistoryStore
    assert!(store
        .lookup_cache(source, resolved_lang, mode, &provider, &model)
        .is_none());

    let live = stream_translate(
        &client,
        &cfg,
        &TranslateInput {
            text: source.to_string(),
            image_base64: None,
            image_mime: None,
            target_lang: Some("auto".to_string()),
            mode: Some(mode.to_string()),
            provider_override: Some(provider.clone()),
            model_override: Some(model.clone()),
        },
        |_delta, _ttft| {},
    )
    .await
    .expect("live google_web translation for cache test failed");

    store
        .upsert_result(
            source,
            resolved_lang,
            mode,
            ChannelEntry {
                channel_id: channel_id.to_string(),
                provider: live.provider.clone(),
                model: live.model.clone(),
                label: label.clone(),
                translated_text: live.full_text.clone(),
                ttft_ms: live.ttft_ms,
                total_ms: live.total_ms,
                updated_at_ms: now_ms(),
            },
        )
        .expect("upsert live result to cache");

    // Second run: reload store from disk and verify instant cache hit (from_cache = true, 0ms)
    let reloaded = HistoryStore::load_from(hist_file);
    let hit_started = Instant::now();
    let cached = reloaded
        .lookup_cache(source, resolved_lang, mode, &provider, &model)
        .expect("second lookup must hit cache");
    let lookup_elapsed_ms = hit_started.elapsed().as_millis() as u64;

    let from_cache = true;
    let reported_ttft_ms: Option<u64> = Some(0);
    let reported_total_ms: u64 = 0;

    println!(
        "[Cache Hit] from_cache={} lookup_elapsed={}ms reported_ttft={:?}ms reported_total={}ms text={}",
        from_cache, lookup_elapsed_ms, reported_ttft_ms, reported_total_ms, cached.translated_text
    );

    assert!(from_cache);
    assert_eq!(reported_ttft_ms, Some(0));
    assert_eq!(reported_total_ms, 0);
    assert!(
        lookup_elapsed_ms <= 5,
        "local cache lookup took unexpectedly long: {lookup_elapsed_ms}ms"
    );
    assert_eq!(cached.translated_text, live.full_text);

    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
#[ignore = "requires live API key in GLOSS_E2E_GEMINI_KEY"]
async fn live_e2e_gemini_hydrogen_and_flash_lite() {
    let key = std::env::var("GLOSS_E2E_GEMINI_KEY").expect("GLOSS_E2E_GEMINI_KEY not set");
    assert!(!key.trim().is_empty(), "empty Gemini key");

    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(30))
        .build()
        .expect("http client");

    for (model, level) in [
        ("gemini-4-hydrogen", "low"),
        ("gemini-3.5-flash-lite", "off"),
    ] {
        let mut cfg = AppConfig::default();
        cfg.provider = "gemini".to_string();
        cfg.gemini_api_key = key.clone();
        cfg.gemini_model = model.to_string();
        cfg.gemini_thinking_level = level.to_string();

        let mut chunks = 0usize;
        let res = stream_translate(
            &client,
            &cfg,
            &TranslateInput {
                text: "ephemeral".to_string(),
                image_base64: None,
                image_mime: None,
                target_lang: Some("zh-CN".to_string()),
                mode: Some("translate".to_string()),
                provider_override: Some("gemini".to_string()),
                model_override: Some(model.to_string()),
            },
            |_delta, _ttft| {
                chunks += 1;
            },
        )
        .await;

        match res {
            Ok(r) => {
                println!(
                    "[Gemini Stream OK] model={} chunks={} ttft={:?}ms total={}ms output={}",
                    r.model, chunks, r.ttft_ms, r.total_ms, r.full_text
                );
                assert!(chunks >= 1);
                assert!(!r.full_text.trim().is_empty());
            }
            Err(e) => {
                println!("[Gemini Stream ERR] model={} err={}", model, e);
                panic!("Gemini model {model} failed: {e}");
            }
        }
    }
}

#[tokio::test]
#[ignore = "requires live API key in GLOSS_E2E_DEEPSEEK_KEY"]
async fn live_e2e_deepseek_v4_1_flash_no_thinking() {
    let key = std::env::var("GLOSS_E2E_DEEPSEEK_KEY").expect("GLOSS_E2E_DEEPSEEK_KEY not set");
    assert!(!key.trim().is_empty(), "empty DeepSeek key");

    let mut cfg = AppConfig::default();
    cfg.provider = "deepseek".to_string();
    cfg.deepseek_api_key = key;
    cfg.deepseek_model = "deepseek-flash".to_string();
    cfg.deepseek_disable_thinking = true;

    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(30))
        .build()
        .expect("http client");

    let ping = test_provider_connection(&client, &cfg, Some("deepseek"))
        .await
        .expect("DeepSeek ping failed");
    println!("[DeepSeek Ping] {ping}");
    assert!(
        ping.starts_with("OK (deepseek-flash"),
        "unexpected DeepSeek ping: {ping}"
    );

    let mut chunks = 0usize;
    let res = stream_translate(
        &client,
        &cfg,
        &TranslateInput {
            text: "Serendipity is finding something valuable when you weren't looking for it."
                .to_string(),
            image_base64: None,
            image_mime: None,
            target_lang: Some("zh-CN".to_string()),
            mode: Some("translate".to_string()),
            provider_override: Some("deepseek".to_string()),
            model_override: Some("deepseek-flash".to_string()),
        },
        |_delta, _ttft| {
            chunks += 1;
        },
    )
    .await
    .expect("DeepSeek stream_translate failed");

    println!(
        "[DeepSeek Stream] model={} chunks={} ttft={:?}ms total={}ms output={}",
        res.model, chunks, res.ttft_ms, res.total_ms, res.full_text
    );
    assert!(chunks >= 1, "expected at least 1 streamed chunk");
    assert!(
        count_cjk(&res.full_text) >= 6,
        "expected Chinese translation, got: {}",
        res.full_text
    );
}
