use std::fmt;
use std::path::{Path, PathBuf};

use directories::ProjectDirs;
use serde::{Deserialize, Serialize};

fn default_provider() -> String {
    "anthropic".to_string()
}

fn default_anthropic_base_url() -> String {
    "https://api.anthropic.com".to_string()
}

fn default_anthropic_model() -> String {
    "claude-haiku-5-5".to_string()
}

fn default_gemini_base_url() -> String {
    "https://generativelanguage.googleapis.com".to_string()
}

fn default_gemini_model() -> String {
    "gemini-4-hydrogen".to_string()
}

fn default_gemini_thinking_level() -> String {
    "low".to_string()
}

fn default_deepseek_base_url() -> String {
    "https://api.deepseek.com".to_string()
}

fn default_deepseek_model() -> String {
    "deepseek-flash".to_string()
}

fn default_openai_base_url() -> String {
    "https://api.openai.com/v1".to_string()
}

fn default_openai_model() -> String {
    "gpt-4o-mini".to_string()
}

fn default_target_lang() -> String {
    "auto".to_string()
}

fn default_mode() -> String {
    "translate".to_string()
}

fn default_hotkey_translate() -> String {
    "Alt+D".to_string()
}

fn default_hotkey_toggle() -> String {
    "Alt+T".to_string()
}

fn default_theme() -> String {
    "system".to_string()
}

fn default_enabled_channels() -> Vec<String> {
    vec![
        "anthropic:claude-haiku-5-5".to_string(),
        "google_web:google-web".to_string(),
    ]
}

fn default_selection_excluded_languages() -> Vec<String> {
    vec!["zh".to_string()]
}

fn default_true() -> bool {
    true
}

fn default_empty() -> String {
    String::new()
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppConfig {
    #[serde(default = "default_provider")]
    pub provider: String,
    #[serde(default = "default_empty")]
    pub anthropic_api_key: String,
    #[serde(default = "default_anthropic_base_url")]
    pub anthropic_base_url: String,
    #[serde(default = "default_anthropic_model")]
    pub anthropic_model: String,
    #[serde(default = "default_true")]
    pub anthropic_disable_thinking: bool,
    #[serde(default = "default_empty")]
    pub gemini_api_key: String,
    #[serde(default = "default_gemini_base_url")]
    pub gemini_base_url: String,
    #[serde(default = "default_gemini_model")]
    pub gemini_model: String,
    #[serde(default = "default_gemini_thinking_level")]
    pub gemini_thinking_level: String,
    #[serde(default = "default_empty")]
    pub deepseek_api_key: String,
    #[serde(default = "default_deepseek_base_url")]
    pub deepseek_base_url: String,
    #[serde(default = "default_deepseek_model")]
    pub deepseek_model: String,
    #[serde(default = "default_true")]
    pub deepseek_disable_thinking: bool,
    #[serde(default = "default_empty")]
    pub openai_api_key: String,
    #[serde(default = "default_openai_base_url")]
    pub openai_base_url: String,
    #[serde(default = "default_openai_model")]
    pub openai_model: String,
    #[serde(default = "default_target_lang")]
    pub target_lang: String,
    #[serde(default = "default_mode")]
    pub mode: String,
    #[serde(default = "default_hotkey_translate")]
    pub hotkey_translate: String,
    #[serde(default = "default_hotkey_toggle")]
    pub hotkey_toggle: String,
    #[serde(default = "default_true")]
    pub mouse_selection_enabled: bool,
    #[serde(default = "default_selection_excluded_languages")]
    pub selection_excluded_languages: Vec<String>,
    #[serde(default = "default_theme")]
    pub theme: String,
    #[serde(default = "default_true")]
    pub always_on_top: bool,
    #[serde(default = "default_enabled_channels")]
    pub enabled_channels: Vec<String>,
    #[serde(default = "default_true")]
    pub cache_enabled: bool,
    #[serde(default = "default_true")]
    pub history_enabled: bool,
}

impl fmt::Debug for AppConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mask = |k: &str| {
            if k.trim().is_empty() {
                ""
            } else {
                "[REDACTED]"
            }
        };
        f.debug_struct("AppConfig")
            .field("provider", &self.provider)
            .field("anthropic_api_key", &mask(&self.anthropic_api_key))
            .field("anthropic_base_url", &self.anthropic_base_url)
            .field("anthropic_model", &self.anthropic_model)
            .field(
                "anthropic_disable_thinking",
                &self.anthropic_disable_thinking,
            )
            .field("gemini_api_key", &mask(&self.gemini_api_key))
            .field("gemini_base_url", &self.gemini_base_url)
            .field("gemini_model", &self.gemini_model)
            .field("gemini_thinking_level", &self.gemini_thinking_level)
            .field("deepseek_api_key", &mask(&self.deepseek_api_key))
            .field("deepseek_base_url", &self.deepseek_base_url)
            .field("deepseek_model", &self.deepseek_model)
            .field("deepseek_disable_thinking", &self.deepseek_disable_thinking)
            .field("openai_api_key", &mask(&self.openai_api_key))
            .field("openai_base_url", &self.openai_base_url)
            .field("openai_model", &self.openai_model)
            .field("target_lang", &self.target_lang)
            .field("mode", &self.mode)
            .field("hotkey_translate", &self.hotkey_translate)
            .field("hotkey_toggle", &self.hotkey_toggle)
            .field("mouse_selection_enabled", &self.mouse_selection_enabled)
            .field(
                "selection_excluded_languages",
                &self.selection_excluded_languages,
            )
            .field("theme", &self.theme)
            .field("always_on_top", &self.always_on_top)
            .field("enabled_channels", &self.enabled_channels)
            .field("cache_enabled", &self.cache_enabled)
            .field("history_enabled", &self.history_enabled)
            .finish()
    }
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            provider: default_provider(),
            anthropic_api_key: default_empty(),
            anthropic_base_url: default_anthropic_base_url(),
            anthropic_model: default_anthropic_model(),
            anthropic_disable_thinking: default_true(),
            gemini_api_key: default_empty(),
            gemini_base_url: default_gemini_base_url(),
            gemini_model: default_gemini_model(),
            gemini_thinking_level: default_gemini_thinking_level(),
            deepseek_api_key: default_empty(),
            deepseek_base_url: default_deepseek_base_url(),
            deepseek_model: default_deepseek_model(),
            deepseek_disable_thinking: default_true(),
            openai_api_key: default_empty(),
            openai_base_url: default_openai_base_url(),
            openai_model: default_openai_model(),
            target_lang: default_target_lang(),
            mode: default_mode(),
            hotkey_translate: default_hotkey_translate(),
            hotkey_toggle: default_hotkey_toggle(),
            mouse_selection_enabled: default_true(),
            selection_excluded_languages: default_selection_excluded_languages(),
            theme: default_theme(),
            always_on_top: default_true(),
            enabled_channels: default_enabled_channels(),
            cache_enabled: default_true(),
            history_enabled: default_true(),
        }
    }
}

pub fn config_path() -> PathBuf {
    if let Some(dirs) = ProjectDirs::from("ai", "zleo", "gloss") {
        dirs.config_dir().join("config.json")
    } else {
        PathBuf::from("gloss-config.json")
    }
}

pub fn load_config() -> AppConfig {
    load_config_from(&config_path())
}

fn load_config_from(path: &Path) -> AppConfig {
    match std::fs::read_to_string(path) {
        Ok(raw) => serde_json::from_str::<AppConfig>(&raw).unwrap_or_default(),
        Err(_) => AppConfig::default(),
    }
}

pub fn save_config(cfg: &AppConfig) -> Result<(), String> {
    save_config_to(&config_path(), cfg)
}

fn save_config_to(path: &Path, cfg: &AppConfig) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent).map_err(|e| format!("创建配置目录失败: {e}"))?;
        }
    }
    let mut normalized = cfg.clone();
    normalized.selection_excluded_languages =
        normalize_excluded_languages(&cfg.selection_excluded_languages);
    let json =
        serde_json::to_string_pretty(&normalized).map_err(|e| format!("序列化配置失败: {e}"))?;
    std::fs::write(path, json).map_err(|e| format!("写入配置文件失败: {e}"))
}

fn is_cjk_ideograph(c: char) -> bool {
    matches!(
        c as u32,
        0x3400..=0x4DBF
            | 0x4E00..=0x9FFF
            | 0xF900..=0xFAFF
            | 0x20000..=0x2A6DF
            | 0x2A700..=0x2B73F
            | 0x2B740..=0x2B81F
            | 0x2B820..=0x2CEAF
            | 0x2CEB0..=0x2EBEF
    )
}

pub fn detect_target_lang(text: &str, configured: &str) -> &'static str {
    match configured.trim().to_ascii_lowercase().as_str() {
        "zh-cn" | "zh" | "zh-hans" => return "zh-CN",
        "en" | "en-us" | "en-gb" => return "en",
        "ja" | "jp" | "ja-jp" => return "ja",
        _ => {}
    }

    let mut non_ws: usize = 0;
    let mut cjk: usize = 0;
    for ch in text.chars() {
        if !ch.is_whitespace() {
            non_ws += 1;
            if is_cjk_ideograph(ch) {
                cjk += 1;
            }
        }
    }

    if non_ws > 0 && cjk * 4 >= non_ws {
        "en"
    } else {
        "zh-CN"
    }
}

pub const SUPPORTED_SELECTION_EXCLUSION_LANGS: &[&str] = &["zh", "en", "ja", "ko"];

fn is_japanese_kana(c: char) -> bool {
    // Excludes U+30FB (`・`, katakana middle dot) because Chinese prose frequently uses `・` in
    // transliterated names (e.g. `乔治・奥威尔`), while retaining prolonged sound mark U+30FC (`ー`).
    matches!(
        c as u32,
        0x3041..=0x3096
            | 0x309D..=0x309F
            | 0x30A1..=0x30FA
            | 0x30FC..=0x30FF
            | 0x31F0..=0x31FF
            | 0xFF66..=0xFF9F
    )
}

fn is_korean_hangul(c: char) -> bool {
    matches!(
        c as u32,
        0xAC00..=0xD7AF
            | 0x1100..=0x11FF
            | 0x3130..=0x318F
            | 0xA960..=0xA97F
            | 0xD7B0..=0xD7FF
    )
}

/// Normalizes a language tag (e.g. `"zh-CN"`, `"ZH"`, `"en-US"`, `"ja-JP"`, `"ko-KR"`)
/// into Gloss's canonical short language code (`"zh"`, `"en"`, `"ja"`, `"ko"`).
pub fn normalize_selection_lang_code(raw: &str) -> Option<String> {
    let lc = raw.trim().to_ascii_lowercase();
    if lc.is_empty() {
        return None;
    }
    let canonical = match lc.as_str() {
        "zh" | "zh-cn" | "zh-tw" | "zh-hk" | "zh-hans" | "zh-hant" => "zh",
        "en" | "en-us" | "en-gb" => "en",
        "ja" | "jp" | "ja-jp" => "ja",
        "ko" | "kr" | "ko-kr" => "ko",
        other => return Some(other.to_string()),
    };
    Some(canonical.to_string())
}

/// Normalizes and deduplicates an excluded-language list while preserving explicit empty `[]`.
pub fn normalize_excluded_languages(list: &[String]) -> Vec<String> {
    let mut normalized = Vec::new();
    for raw in list {
        if let Some(code) = normalize_selection_lang_code(raw) {
            if !normalized.contains(&code) {
                normalized.push(code);
            }
        }
    }
    normalized
}

/// Deterministically detects the primary language (`"zh"`, `"en"`, `"ja"`, `"ko"`, or `"other"`)
/// of selected source text, returning `None` when the text contains no alphabetic or CJK characters.
///
/// Note: Pure kanji phrases containing zero Hiragana/Katakana (e.g. `"東京都"`) share codepoints
/// with Han ideographs and classify as `"zh"`; any Japanese text containing Hiragana or Katakana
/// (within up to 12 kanji per kana) classifies as `"ja"`.
pub fn detect_source_lang(text: &str) -> Option<&'static str> {
    let mut han: usize = 0;
    let mut kana: usize = 0;
    let mut hangul: usize = 0;
    let mut latin: usize = 0;
    let mut other_alpha: usize = 0;

    for ch in text.chars() {
        if is_japanese_kana(ch) {
            kana += 1;
        } else if is_korean_hangul(ch) {
            hangul += 1;
        } else if is_cjk_ideograph(ch) {
            han += 1;
        } else if ch.is_ascii_alphabetic() {
            latin += 1;
        } else if ch.is_alphabetic() {
            other_alpha += 1;
        }
    }

    // East Asian characters carry roughly 3x the lexical density of single ASCII Latin letters
    // (consistent with `detect_target_lang`'s `"abc中"` -> zh vs `"abcd中"` -> en boundary), while
    // neutral digits, punctuation, and whitespace do not skew the ratio.
    let (ea_lang, ea_weight) = if hangul > 0 && hangul >= kana && hangul * 2 >= han {
        ("ko", (hangul + han) * 3)
    } else if kana > 0 && (han == 0 || kana * 12 >= han) {
        ("ja", (kana + han) * 3)
    } else if han > 0 {
        ("zh", han * 3)
    } else {
        ("", 0)
    };

    if ea_weight == 0 && latin == 0 && other_alpha == 0 {
        return None;
    }

    if ea_weight > 0 && ea_weight >= latin && ea_weight >= other_alpha {
        Some(ea_lang)
    } else if latin > 0 && latin >= other_alpha {
        Some("en")
    } else {
        Some("other")
    }
}

/// Returns `true` when the primary language of `text` matches any language in `excluded_languages`.
pub fn is_selection_language_excluded(text: &str, excluded_languages: &[String]) -> bool {
    if excluded_languages.is_empty() {
        return false;
    }
    let Some(detected) = detect_source_lang(text) else {
        return false;
    };
    excluded_languages
        .iter()
        .filter_map(|raw| normalize_selection_lang_code(raw))
        .any(|code| code == detected)
}

fn is_local_openai_base_url(base_url: &str) -> bool {
    let lc = base_url.trim().to_ascii_lowercase();
    lc.starts_with("http://localhost")
        || lc.starts_with("http://127.0.0.1")
        || lc.starts_with("http://[::1]")
}

#[allow(dead_code)]
pub fn active_api_key_configured_for(cfg: &AppConfig, provider: &str) -> bool {
    match provider.trim().to_ascii_lowercase().as_str() {
        "google_web" | "google" => true,
        "anthropic" => !cfg.anthropic_api_key.trim().is_empty(),
        "gemini" => !cfg.gemini_api_key.trim().is_empty(),
        "deepseek" => !cfg.deepseek_api_key.trim().is_empty(),
        "openai_compat" | "openai" => {
            !cfg.openai_api_key.trim().is_empty() || is_local_openai_base_url(&cfg.openai_base_url)
        }
        _ => false,
    }
}

#[allow(dead_code)]
pub fn active_api_key_configured(cfg: &AppConfig) -> bool {
    active_api_key_configured_for(cfg, &cfg.provider)
}

pub fn active_model_for(cfg: &AppConfig, provider: &str) -> String {
    match provider.trim().to_ascii_lowercase().as_str() {
        "anthropic" => {
            let m = cfg.anthropic_model.trim();
            if m.is_empty() {
                default_anthropic_model()
            } else {
                m.to_string()
            }
        }
        "gemini" => {
            let m = cfg.gemini_model.trim();
            if m.is_empty() {
                default_gemini_model()
            } else {
                m.to_string()
            }
        }
        "deepseek" => {
            let m = cfg.deepseek_model.trim();
            if m.is_empty() {
                default_deepseek_model()
            } else {
                m.to_string()
            }
        }
        "google_web" | "google" => "google-web".to_string(),
        "openai_compat" | "openai" => {
            let m = cfg.openai_model.trim();
            if m.is_empty() {
                default_openai_model()
            } else {
                m.to_string()
            }
        }
        _ => String::new(),
    }
}

/// Parses a channel spec (e.g. `"anthropic:claude-haiku-5-5"`, `"google_web:google-web"`,
/// `"openai_compat:custom"`) into `(provider, model, display_label)`.
pub fn parse_channel_spec(spec: &str, cfg: &AppConfig) -> (String, String, String) {
    let trimmed = spec.trim();
    let (raw_provider, raw_model) = match trimmed.split_once(':') {
        Some((p, m)) => (p.trim(), Some(m.trim())),
        None => (trimmed, None),
    };

    let provider = match raw_provider.to_ascii_lowercase().as_str() {
        "anthropic" => "anthropic".to_string(),
        "gemini" => "gemini".to_string(),
        "deepseek" => "deepseek".to_string(),
        "google_web" | "google" => "google_web".to_string(),
        "openai_compat" | "openai" => "openai_compat".to_string(),
        other => other.to_string(),
    };

    let model = match provider.as_str() {
        "google_web" => "google-web".to_string(),
        _ => match raw_model {
            Some(m)
                if !m.is_empty()
                    && !m.eq_ignore_ascii_case("custom")
                    && !m.eq_ignore_ascii_case("default") =>
            {
                m.to_string()
            }
            _ => active_model_for(cfg, &provider),
        },
    };

    let label = match (provider.as_str(), model.as_str()) {
        ("google_web", _) => "Google 翻译".to_string(),
        ("anthropic", "claude-haiku-5-5") => "Haiku 5.5".to_string(),
        ("anthropic", "claude-sonnet-5-5") => "Sonnet 5.5".to_string(),
        ("gemini", "gemini-4-hydrogen") => "Hydrogen".to_string(),
        ("gemini", "gemini-3.5-flash-lite") => "Flash-Lite".to_string(),
        ("deepseek", "deepseek-flash") => "DeepSeek V4.1 Flash".to_string(),
        ("deepseek", "deepseek-v4-pro") => "DeepSeek V4 Pro".to_string(),
        ("openai_compat", m) if !m.is_empty() => m.to_string(),
        ("openai_compat", _) => "Custom".to_string(),
        (_, m) if !m.is_empty() => m.to_string(),
        (p, _) => p.to_string(),
    };

    (provider, model, label)
}

#[cfg(test)]
#[allow(clippy::field_reassign_with_default)]
mod tests {
    use super::*;

    #[test]
    fn default_config_matches_spec() {
        let cfg = AppConfig::default();
        assert_eq!(cfg.provider, "anthropic");
        assert_eq!(cfg.anthropic_api_key, "");
        assert_eq!(cfg.anthropic_base_url, "https://api.anthropic.com");
        assert_eq!(cfg.anthropic_model, "claude-haiku-5-5");
        assert!(cfg.anthropic_disable_thinking);
        assert_eq!(cfg.gemini_api_key, "");
        assert_eq!(
            cfg.gemini_base_url,
            "https://generativelanguage.googleapis.com"
        );
        assert_eq!(cfg.gemini_model, "gemini-4-hydrogen");
        assert_eq!(cfg.gemini_thinking_level, "low");
        assert_eq!(cfg.deepseek_api_key, "");
        assert_eq!(cfg.deepseek_base_url, "https://api.deepseek.com");
        assert_eq!(cfg.deepseek_model, "deepseek-flash");
        assert!(cfg.deepseek_disable_thinking);
        assert_eq!(cfg.openai_api_key, "");
        assert_eq!(cfg.openai_base_url, "https://api.openai.com/v1");
        assert_eq!(cfg.openai_model, "gpt-4o-mini");
        assert_eq!(cfg.target_lang, "auto");
        assert_eq!(cfg.mode, "translate");
        assert_eq!(cfg.hotkey_translate, "Alt+D");
        assert_eq!(cfg.hotkey_toggle, "Alt+T");
        assert!(cfg.mouse_selection_enabled);
        assert_eq!(cfg.theme, "system");
        assert!(cfg.always_on_top);
        assert_eq!(
            cfg.enabled_channels,
            vec![
                "anthropic:claude-haiku-5-5".to_string(),
                "google_web:google-web".to_string()
            ]
        );
        assert!(cfg.cache_enabled);
        assert!(cfg.history_enabled);
    }

    #[test]
    fn partial_json_deserializes_with_safe_defaults() {
        let empty: AppConfig = serde_json::from_str("{}").expect("empty object should deserialize");
        assert_eq!(empty, AppConfig::default());

        // Simulates upgrading a V1 config.json that does not have V1.2 fields yet
        let v1_json = r#"{
            "provider": "gemini",
            "gemini_model": "gemini-3.5-flash-lite",
            "always_on_top": false
        }"#;
        let partial: AppConfig =
            serde_json::from_str(v1_json).expect("V1 config JSON should upgrade cleanly");
        assert_eq!(partial.provider, "gemini");
        assert_eq!(partial.gemini_model, "gemini-3.5-flash-lite");
        assert!(!partial.always_on_top);
        assert_eq!(partial.anthropic_model, "claude-haiku-5-5");
        assert!(partial.anthropic_disable_thinking);
        assert_eq!(partial.deepseek_base_url, "https://api.deepseek.com");
        assert_eq!(partial.deepseek_model, "deepseek-flash");
        assert!(partial.deepseek_disable_thinking);
        assert_eq!(partial.hotkey_translate, "Alt+D");
        assert!(partial.mouse_selection_enabled);
        assert_eq!(
            partial.enabled_channels,
            vec![
                "anthropic:claude-haiku-5-5".to_string(),
                "google_web:google-web".to_string()
            ]
        );
        assert!(partial.cache_enabled);
        assert!(partial.history_enabled);
    }

    #[test]
    fn debug_impl_redacts_api_keys() {
        let mut cfg = AppConfig::default();
        cfg.anthropic_api_key = "sk-ant-secret-value-123".to_string();
        cfg.gemini_api_key = "AIza-secret-value-456".to_string();
        cfg.deepseek_api_key = "sk-ds-secret-value-999".to_string();
        cfg.openai_api_key = "sk-openai-secret-789".to_string();

        let rendered = format!("{cfg:?}");
        assert!(!rendered.contains("sk-ant-secret"));
        assert!(!rendered.contains("AIza-secret"));
        assert!(!rendered.contains("sk-ds-secret"));
        assert!(!rendered.contains("sk-openai-secret"));
        assert!(rendered.contains("[REDACTED]"));
    }

    #[test]
    fn detect_target_lang_auto_cjk_ratio_and_explicit_overrides() {
        assert_eq!(detect_target_lang("你好世界", "zh-CN"), "zh-CN");
        assert_eq!(detect_target_lang("Hello world", "en"), "en");
        assert_eq!(detect_target_lang("Hello world", "ja"), "ja");

        assert_eq!(detect_target_lang("", "auto"), "zh-CN");
        assert_eq!(detect_target_lang("   \n\t  ", "auto"), "zh-CN");
        assert_eq!(detect_target_lang("ephemeral", "auto"), "zh-CN");
        assert_eq!(detect_target_lang("Rust ownership model", "auto"), "zh-CN");
        assert_eq!(detect_target_lang("人工智能助手", "auto"), "en");
        assert_eq!(detect_target_lang("Rust 的所有权机制", "auto"), "en");

        assert_eq!(detect_target_lang("abc中", "auto"), "en");
        assert_eq!(detect_target_lang("abcd中", "auto"), "zh-CN");
    }

    #[test]
    fn active_api_key_and_model_helpers() {
        let mut cfg = AppConfig::default();
        assert!(!active_api_key_configured(&cfg));
        assert!(active_api_key_configured_for(&cfg, "google_web"));

        cfg.provider = "google_web".to_string();
        assert!(active_api_key_configured(&cfg));
        assert_eq!(active_model_for(&cfg, "google_web"), "google-web");

        cfg.provider = "anthropic".to_string();
        cfg.anthropic_api_key = "   ".to_string();
        assert!(!active_api_key_configured(&cfg));

        cfg.anthropic_api_key = "test-key".to_string();
        assert!(active_api_key_configured(&cfg));
        assert_eq!(active_model_for(&cfg, "anthropic"), "claude-haiku-5-5");

        cfg.provider = "gemini".to_string();
        assert!(!active_api_key_configured(&cfg));
        cfg.gemini_api_key = "gem-key".to_string();
        assert!(active_api_key_configured(&cfg));
        assert_eq!(active_model_for(&cfg, "gemini"), "gemini-4-hydrogen");

        cfg.provider = "deepseek".to_string();
        assert!(!active_api_key_configured(&cfg));
        cfg.deepseek_api_key = "ds-key".to_string();
        assert!(active_api_key_configured(&cfg));
        assert_eq!(active_model_for(&cfg, "deepseek"), "deepseek-flash");

        cfg.provider = "openai_compat".to_string();
        assert!(!active_api_key_configured(&cfg));
        cfg.openai_base_url = "http://127.0.0.1:11434/v1".to_string();
        assert!(active_api_key_configured(&cfg));

        cfg.openai_base_url = "https://api.openai.com/v1".to_string();
        assert!(!active_api_key_configured(&cfg));
        cfg.openai_api_key = "oa-key".to_string();
        assert!(active_api_key_configured(&cfg));
        assert_eq!(active_model_for(&cfg, "openai_compat"), "gpt-4o-mini");

        cfg.anthropic_model = "   ".to_string();
        assert_eq!(active_model_for(&cfg, "anthropic"), "claude-haiku-5-5");
    }

    #[test]
    fn parse_channel_spec_handles_all_presets_and_custom_models() {
        let mut cfg = AppConfig::default();
        cfg.openai_model = "deepseek-chat".to_string();

        assert_eq!(
            parse_channel_spec("anthropic:claude-haiku-5-5", &cfg),
            (
                "anthropic".to_string(),
                "claude-haiku-5-5".to_string(),
                "Haiku 5.5".to_string()
            )
        );
        assert_eq!(
            parse_channel_spec("anthropic:claude-sonnet-5-5", &cfg),
            (
                "anthropic".to_string(),
                "claude-sonnet-5-5".to_string(),
                "Sonnet 5.5".to_string()
            )
        );
        assert_eq!(
            parse_channel_spec("gemini:gemini-4-hydrogen", &cfg),
            (
                "gemini".to_string(),
                "gemini-4-hydrogen".to_string(),
                "Hydrogen".to_string()
            )
        );
        assert_eq!(
            parse_channel_spec("gemini:gemini-3.5-flash-lite", &cfg),
            (
                "gemini".to_string(),
                "gemini-3.5-flash-lite".to_string(),
                "Flash-Lite".to_string()
            )
        );
        assert_eq!(
            parse_channel_spec("deepseek:deepseek-flash", &cfg),
            (
                "deepseek".to_string(),
                "deepseek-flash".to_string(),
                "DeepSeek V4.1 Flash".to_string()
            )
        );
        assert_eq!(
            parse_channel_spec("deepseek:deepseek-v4-pro", &cfg),
            (
                "deepseek".to_string(),
                "deepseek-v4-pro".to_string(),
                "DeepSeek V4 Pro".to_string()
            )
        );
        assert_eq!(
            parse_channel_spec("deepseek", &cfg),
            (
                "deepseek".to_string(),
                "deepseek-flash".to_string(),
                "DeepSeek V4.1 Flash".to_string()
            )
        );
        assert_eq!(
            parse_channel_spec("google_web:google-web", &cfg),
            (
                "google_web".to_string(),
                "google-web".to_string(),
                "Google 翻译".to_string()
            )
        );
        assert_eq!(
            parse_channel_spec("openai_compat:custom", &cfg),
            (
                "openai_compat".to_string(),
                "deepseek-chat".to_string(),
                "deepseek-chat".to_string()
            )
        );
        assert_eq!(
            parse_channel_spec("openai_compat:gpt-4o-mini", &cfg),
            (
                "openai_compat".to_string(),
                "gpt-4o-mini".to_string(),
                "gpt-4o-mini".to_string()
            )
        );
    }

    #[test]
    fn save_and_load_config_roundtrip() {
        let dir = std::env::temp_dir().join(format!("gloss_cfg_test_{}", uuid::Uuid::new_v4()));
        let file = dir.join("nested").join("config.json");

        let mut cfg = AppConfig::default();
        cfg.provider = "gemini".to_string();
        cfg.theme = "dark".to_string();
        cfg.always_on_top = false;
        cfg.enabled_channels = vec![
            "gemini:gemini-4-hydrogen".to_string(),
            "google_web:google-web".to_string(),
        ];
        cfg.cache_enabled = false;

        save_config_to(&file, &cfg).expect("save should succeed");
        let loaded = load_config_from(&file);
        assert_eq!(loaded, cfg);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn selection_excluded_languages_defaults_to_zh_and_preserves_explicit_empty() {
        let cfg = AppConfig::default();
        assert_eq!(cfg.selection_excluded_languages, vec!["zh".to_string()]);

        // Legacy config without `selection_excluded_languages` upgrades smoothly to `["zh"]`.
        let legacy: AppConfig =
            serde_json::from_str(r#"{"provider":"anthropic"}"#).expect("legacy JSON should parse");
        assert_eq!(legacy.selection_excluded_languages, vec!["zh".to_string()]);

        // Explicit empty array `[]` must be preserved so user can allow all languages.
        let allow_all: AppConfig = serde_json::from_str(r#"{"selection_excluded_languages":[]}"#)
            .expect("explicit empty list should parse");
        assert!(allow_all.selection_excluded_languages.is_empty());
    }

    #[test]
    fn detect_source_lang_distinguishes_zh_en_ja_ko_and_mixed_boundaries() {
        // Pure Chinese (including CJK punctuation, digits, and middle dot U+30FB)
        assert_eq!(detect_source_lang("你好世界"), Some("zh"));
        assert_eq!(detect_source_lang("你好，2026-12-16 14:30！"), Some("zh"));
        assert_eq!(detect_source_lang("乔治・奥威尔《一九八四》"), Some("zh"));

        // Pure English (words, sentences, code snippets with operators & numbers)
        assert_eq!(detect_source_lang("ephemeral"), Some("en"));
        assert_eq!(
            detect_source_lang("Serendipity is finding something valuable."),
            Some("en")
        );
        assert_eq!(
            detect_source_lang("fn capture_selected_text() -> Option<String> { None }"),
            Some("en")
        );
        assert_eq!(detect_source_lang("HTTP 404: Page Not Found"), Some("en"));

        // Japanese (hiragana/katakana, including kanji-heavy Japanese phrases)
        assert_eq!(detect_source_lang("日本語のテスト"), Some("ja"));
        assert_eq!(detect_source_lang("東京タワー"), Some("ja"));
        assert_eq!(detect_source_lang("東京都議会議員選挙の結果"), Some("ja"));
        assert_eq!(detect_source_lang("AIモデルの選択"), Some("ja"));

        // Korean (Hangul and mixed Hangul + Hanja)
        assert_eq!(detect_source_lang("한국어 번역 테스트"), Some("ko"));
        assert_eq!(detect_source_lang("대한민국(大韓民國)"), Some("ko"));

        // Mixed Chinese + English boundaries (deterministic 3:1 Han-to-Latin weight)
        assert_eq!(detect_source_lang("在资源管理器打开 Gloss"), Some("zh"));
        assert_eq!(
            detect_source_lang("使用 Windows UI Automation 获取选中文本"),
            Some("zh")
        );
        assert_eq!(detect_source_lang("默认走 ChatGPT Pro 订阅"), Some("zh"));
        assert_eq!(detect_source_lang("abc中"), Some("zh"));
        assert_eq!(detect_source_lang("abcd中"), Some("en"));
        assert_eq!(
            detect_source_lang("Minimalist Windows AI translator (极简划词翻译)"),
            Some("en")
        );
        assert_eq!(
            detect_source_lang(
                "This PR fixes double-click misfires in Windows Explorer (资源管理器) when opening folders."
            ),
            Some("en")
        );

        // Non-language / symbol-only inputs
        assert_eq!(detect_source_lang(""), None);
        assert_eq!(detect_source_lang("   \n\t "), None);
        assert_eq!(detect_source_lang("2026-12-16 100%"), None);
    }

    #[test]
    fn selection_language_exclusion_handles_default_zh_empty_and_custom_rules() {
        let default_excluded = vec!["zh".to_string()];
        assert!(is_selection_language_excluded(
            "在资源管理器打开 Gloss",
            &default_excluded
        ));
        assert!(!is_selection_language_excluded(
            "Rust ownership model",
            &default_excluded
        ));
        assert!(!is_selection_language_excluded(
            "日本語のテスト",
            &default_excluded
        ));
        assert!(!is_selection_language_excluded(
            "한국어 번역 테스트",
            &default_excluded
        ));

        // Empty list `[]`: all languages are allowed to show floating button
        let allow_all: Vec<String> = Vec::new();
        assert!(!is_selection_language_excluded("你好世界", &allow_all));
        assert!(!is_selection_language_excluded("Hello world", &allow_all));

        // Custom exclusion `["en"]` (and case/locale normalization like `"EN-US"`, `"zh-CN"`, `"ja-JP"`)
        let exclude_en = vec!["EN-US".to_string()];
        assert!(is_selection_language_excluded(
            "Rust ownership model",
            &exclude_en
        ));
        assert!(!is_selection_language_excluded(
            "在资源管理器打开 Gloss",
            &exclude_en
        ));

        let normalized = normalize_excluded_languages(&[
            " zh-CN ".to_string(),
            "ZH".to_string(),
            "en-US".to_string(),
            "ja-JP".to_string(),
            "ko-KR".to_string(),
            "   ".to_string(),
        ]);
        assert_eq!(
            normalized,
            vec![
                "zh".to_string(),
                "en".to_string(),
                "ja".to_string(),
                "ko".to_string()
            ]
        );
    }

    #[test]
    fn empty_and_whitespace_excluded_languages_normalize_and_persist_empty_on_save() {
        assert!(normalize_excluded_languages(&[]).is_empty());
        assert!(normalize_excluded_languages(&["   ".to_string(), "\t\n".to_string()]).is_empty());

        let dir =
            std::env::temp_dir().join(format!("gloss_cfg_empty_excl_{}", uuid::Uuid::new_v4()));
        let ws_file = dir.join("whitespace_excl.json");
        let empty_file = dir.join("explicit_empty_excl.json");

        // Saving whitespace-only entries via `save_config_to` must normalize and persist `[]`.
        let mut cfg_ws = AppConfig::default();
        cfg_ws.selection_excluded_languages = vec!["   ".to_string()];
        save_config_to(&ws_file, &cfg_ws).expect("save whitespace excluded langs");
        let loaded_ws = load_config_from(&ws_file);
        assert!(
            loaded_ws.selection_excluded_languages.is_empty(),
            "whitespace-only excluded languages must normalize and reload as empty Vec"
        );

        // Saving explicit `[]` must persist `[]` across disk reload (never snapping back to `["zh"]`).
        let mut cfg_empty = AppConfig::default();
        cfg_empty.selection_excluded_languages = Vec::new();
        save_config_to(&empty_file, &cfg_empty).expect("save empty excluded langs");
        let loaded_empty = load_config_from(&empty_file);
        assert!(
            loaded_empty.selection_excluded_languages.is_empty(),
            "explicit empty selection_excluded_languages must survive save -> load roundtrip"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }
}
