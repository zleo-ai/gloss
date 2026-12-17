export type ProviderId =
  | "anthropic"
  | "gemini"
  | "deepseek"
  | "openai_compat"
  | "google_web";

export type ApiProviderId = Exclude<ProviderId, "google_web">;

export type TargetLang = "auto" | "zh-CN" | "en" | "ja";

export type SelectionExclusionLang = "zh" | "en" | "ja" | "ko";

export type TranslateMode = "translate" | "lookup" | "polish";

export type ThemeMode = "system" | "light" | "dark";

export type GeminiThinkingLevel = "off" | "low" | "medium";

export interface AppConfig {
  provider: ProviderId;
  anthropic_api_key: string;
  anthropic_base_url: string;
  anthropic_model: string;
  anthropic_disable_thinking: boolean;
  gemini_api_key: string;
  gemini_base_url: string;
  gemini_model: string;
  gemini_thinking_level: string;
  deepseek_api_key: string;
  deepseek_base_url: string;
  deepseek_model: string;
  deepseek_disable_thinking: boolean;
  openai_api_key: string;
  openai_base_url: string;
  openai_model: string;
  enabled_channels: string[];
  cache_enabled: boolean;
  history_enabled: boolean;
  target_lang: TargetLang;
  mode: TranslateMode;
  hotkey_translate: string;
  hotkey_toggle: string;
  mouse_selection_enabled: boolean;
  selection_excluded_languages: string[];
  theme: ThemeMode;
  always_on_top: boolean;
}

export const DEFAULT_ENABLED_CHANNELS: string[] = [
  "anthropic:claude-haiku-5-5",
  "google_web:google-web",
];

export const DEFAULT_SELECTION_EXCLUDED_LANGUAGES: string[] = ["zh"];

export const SELECTION_EXCLUSION_LANG_OPTIONS: readonly {
  code: SelectionExclusionLang;
  label: string;
}[] = [
  { code: "zh", label: "中文" },
  { code: "en", label: "英文" },
  { code: "ja", label: "日文" },
  { code: "ko", label: "韩文" },
] as const;

export function normalizeSelectionLangCode(raw: string): string | null {
  const lc = raw.trim().toLowerCase();
  if (!lc) return null;
  if (
    lc === "zh" ||
    lc === "zh-cn" ||
    lc === "zh-tw" ||
    lc === "zh-hk" ||
    lc === "zh-hans" ||
    lc === "zh-hant"
  ) {
    return "zh";
  }
  if (lc === "en" || lc === "en-us" || lc === "en-gb") return "en";
  if (lc === "ja" || lc === "jp" || lc === "ja-jp") return "ja";
  if (lc === "ko" || lc === "kr" || lc === "ko-kr") return "ko";
  return lc;
}

export function normalizeExcludedLanguages(list: readonly string[] | undefined | null): string[] {
  if (!Array.isArray(list)) return [...DEFAULT_SELECTION_EXCLUDED_LANGUAGES];
  const out: string[] = [];
  for (const item of list) {
    if (typeof item !== "string") continue;
    const code = normalizeSelectionLangCode(item);
    if (code && !out.includes(code)) {
      out.push(code);
    }
  }
  return out;
}

export const DEFAULT_CONFIG: AppConfig = {
  provider: "anthropic",
  anthropic_api_key: "",
  anthropic_base_url: "https://api.anthropic.com",
  anthropic_model: "claude-haiku-5-5",
  anthropic_disable_thinking: true,
  gemini_api_key: "",
  gemini_base_url: "https://generativelanguage.googleapis.com",
  gemini_model: "gemini-4-hydrogen",
  gemini_thinking_level: "low",
  deepseek_api_key: "",
  deepseek_base_url: "https://api.deepseek.com",
  deepseek_model: "deepseek-flash",
  deepseek_disable_thinking: true,
  openai_api_key: "",
  openai_base_url: "https://api.openai.com/v1",
  openai_model: "gpt-4o-mini",
  enabled_channels: [...DEFAULT_ENABLED_CHANNELS],
  cache_enabled: true,
  history_enabled: true,
  target_lang: "auto",
  mode: "translate",
  hotkey_translate: "Alt+D",
  hotkey_toggle: "Alt+T",
  mouse_selection_enabled: true,
  selection_excluded_languages: [...DEFAULT_SELECTION_EXCLUDED_LANGUAGES],
  theme: "system",
  always_on_top: true,
};

export interface ChannelEntry {
  channel_id: string;
  provider: string;
  model: string;
  label: string;
  translated_text: string;
  ttft_ms?: number | null;
  total_ms: number;
  updated_at_ms: number;
}

export interface HistoryRecord {
  id: string;
  source_text: string;
  target_lang: string;
  mode: string;
  created_at_ms: number;
  updated_at_ms: number;
  pinned: boolean;
  channels: ChannelEntry[];
}

export interface SelectionEventPayload {
  text: string;
  auto_translate: boolean;
}

export interface ChunkEventPayload {
  request_id: string;
  channel_id: string;
  provider: string;
  model: string;
  delta: string;
  ttft_ms?: number | null;
}

export interface DoneEventPayload {
  request_id: string;
  channel_id: string;
  provider: string;
  model: string;
  label: string;
  full_text: string;
  ttft_ms?: number | null;
  total_ms: number;
  from_cache: boolean;
}

export interface ErrorEventPayload {
  request_id: string;
  channel_id: string;
  provider: string;
  model: string;
  message: string;
}

export interface StartTranslationParams {
  request_id: string;
  text: string;
  target_lang?: TargetLang | null;
  mode?: TranslateMode | null;
  channels?: string[] | null;
  bypass_cache?: boolean | null;
  provider?: ProviderId | null;
  model?: string | null;
}

export interface RetryChannelParams {
  request_id: string;
  channel_id: string;
  text: string;
  target_lang?: TargetLang | null;
  mode?: TranslateMode | null;
}

export interface ChannelPreset {
  id: string;
  label: string;
  shortLabel: string;
  provider: ProviderId;
  model: string | null;
  subtitle: string;
}

export const CHANNEL_PRESETS: readonly ChannelPreset[] = [
  {
    id: "anthropic:claude-haiku-5-5",
    label: "Haiku 5.5",
    shortLabel: "Haiku 5.5",
    provider: "anthropic",
    model: "claude-haiku-5-5",
    subtitle: "Anthropic · 极速直出",
  },
  {
    id: "anthropic:claude-sonnet-5-5",
    label: "Sonnet 5.5",
    shortLabel: "Sonnet 5.5",
    provider: "anthropic",
    model: "claude-sonnet-5-5",
    subtitle: "Anthropic · 精细润色",
  },
  {
    id: "gemini:gemini-4-hydrogen",
    label: "Hydrogen",
    shortLabel: "Hydrogen",
    provider: "gemini",
    model: "gemini-4-hydrogen",
    subtitle: "Google AI · 均衡流畅",
  },
  {
    id: "gemini:gemini-3.5-flash-lite",
    label: "Flash-Lite",
    shortLabel: "Flash-Lite",
    provider: "gemini",
    model: "gemini-3.5-flash-lite",
    subtitle: "Google AI · 轻量低延迟",
  },
  {
    id: "deepseek:deepseek-flash",
    label: "DeepSeek V4.1 Flash",
    shortLabel: "DeepSeek",
    provider: "deepseek",
    model: "deepseek-flash",
    subtitle: "DeepSeek 官方 · 无思考极速",
  },
  {
    id: "deepseek:deepseek-v4-pro",
    label: "DeepSeek V4 Pro",
    shortLabel: "DeepSeek Pro",
    provider: "deepseek",
    model: "deepseek-v4-pro",
    subtitle: "DeepSeek 官方 · 精细润色",
  },
  {
    id: "google_web:google-web",
    label: "Google 翻译",
    shortLabel: "Google",
    provider: "google_web",
    model: "google-web",
    subtitle: "免费 · 免 API Key",
  },
  {
    id: "openai_compat:custom",
    label: "Custom",
    shortLabel: "Custom",
    provider: "openai_compat",
    model: null,
    subtitle: "OpenAI 兼容接口",
  },
] as const;

export const TARGET_LANG_OPTIONS: readonly { value: TargetLang; label: string; short: string }[] = [
  { value: "auto", label: "自动检测", short: "自动" },
  { value: "zh-CN", label: "简体中文", short: "简体中文" },
  { value: "en", label: "English", short: "English" },
  { value: "ja", label: "日本語", short: "日本語" },
] as const;

export const MODE_OPTIONS: readonly { value: TranslateMode; label: string }[] = [
  { value: "translate", label: "翻译" },
  { value: "lookup", label: "查词" },
  { value: "polish", label: "润色" },
] as const;

export const PROVIDER_LABELS: Record<ProviderId, string> = {
  anthropic: "Anthropic",
  gemini: "Google AI",
  deepseek: "DeepSeek",
  openai_compat: "OpenAI 兼容",
  google_web: "Google 翻译",
};

export function getActiveModelId(config: AppConfig, provider: ProviderId = config.provider): string {
  switch (provider) {
    case "anthropic":
      return config.anthropic_model.trim() || "claude-haiku-5-5";
    case "gemini":
      return config.gemini_model.trim() || "gemini-4-hydrogen";
    case "deepseek":
      return config.deepseek_model.trim() || "deepseek-flash";
    case "openai_compat":
      return config.openai_model.trim() || "gpt-4o-mini";
    case "google_web":
      return "google-web";
  }
}

export function isLocalOpenAiEndpoint(baseUrl: string): boolean {
  const lc = baseUrl.trim().toLowerCase();
  return (
    lc.startsWith("http://localhost") ||
    lc.startsWith("http://127.0.0.1") ||
    lc.startsWith("http://[::1]")
  );
}

export function geminiSupportsThinkingOff(model: string): boolean {
  const normalized = model.trim().toLowerCase();
  // Live-verified against Google AI Studio: gemini-4-* rejects MINIMAL & thinkingBudget=0; lowest valid level is LOW.
  return !normalized.startsWith("gemini-4");
}

export function isProviderConfigured(config: AppConfig, provider: ProviderId = config.provider): boolean {
  switch (provider) {
    case "google_web":
      return true;
    case "anthropic":
      return config.anthropic_api_key.trim().length > 0;
    case "gemini":
      return config.gemini_api_key.trim().length > 0;
    case "deepseek":
      return config.deepseek_api_key.trim().length > 0;
    case "openai_compat":
      return (
        config.openai_api_key.trim().length > 0 ||
        isLocalOpenAiEndpoint(config.openai_base_url)
      );
  }
}

export interface ResolvedChannelMeta {
  channelId: string;
  provider: ProviderId;
  model: string;
  label: string;
  shortLabel: string;
  configured: boolean;
}

export function normalizeProviderId(raw: string): ProviderId {
  const lc = raw.trim().toLowerCase();
  if (lc === "anthropic") return "anthropic";
  if (lc === "gemini") return "gemini";
  if (lc === "deepseek") return "deepseek";
  if (lc === "google_web" || lc === "google-web") return "google_web";
  return "openai_compat";
}

export function resolveChannelMeta(channelId: string, config: AppConfig): ResolvedChannelMeta {
  const preset = CHANNEL_PRESETS.find((item) => item.id === channelId);
  if (preset) {
    const model =
      preset.model ?? getActiveModelId(config, preset.provider);
    return {
      channelId: preset.id,
      provider: preset.provider,
      model,
      label: preset.label,
      shortLabel: preset.shortLabel,
      configured: isProviderConfigured(config, preset.provider),
    };
  }

  const colonIdx = channelId.indexOf(":");
  const rawProvider = colonIdx >= 0 ? channelId.slice(0, colonIdx) : channelId;
  const rawModel = colonIdx >= 0 ? channelId.slice(colonIdx + 1).trim() : "";
  const provider = normalizeProviderId(rawProvider);
  const model =
    !rawModel || rawModel === "custom"
      ? getActiveModelId(config, provider)
      : rawModel;

  const label =
    provider === "google_web"
      ? "Google 翻译"
      : provider === "openai_compat" && rawModel === "custom"
        ? "Custom"
        : shortenModelId(model);

  return {
    channelId,
    provider,
    model,
    label,
    shortLabel: provider === "google_web" ? "Google" : label,
    configured: isProviderConfigured(config, provider),
  };
}

export function getEffectiveChannels(config: AppConfig): string[] {
  const cleaned = (config.enabled_channels ?? [])
    .map((c) => c.trim())
    .filter((c, idx, arr) => c.length > 0 && arr.indexOf(c) === idx);
  if (cleaned.length > 0) return cleaned;
  return [...DEFAULT_ENABLED_CHANNELS];
}

export function formatChannelSummary(channels: string[], config: AppConfig): string {
  const metas = channels.map((id) => resolveChannelMeta(id, config));
  if (metas.length === 0) return "选择渠道";
  if (metas.length === 1) return metas[0].label;
  if (metas.length === 2) return `${metas[0].shortLabel} + ${metas[1].shortLabel}`;
  return `${metas.length} 个渠道`;
}

export function getLangDisplayLabel(code: string): string {
  const found = TARGET_LANG_OPTIONS.find((opt) => opt.value === code);
  if (found) return found.short;
  return code;
}

export function getModeDisplayLabel(mode: string): string {
  const found = MODE_OPTIONS.find((opt) => opt.value === mode);
  if (found) return found.label;
  return mode;
}

function shortenModelId(modelId: string): string {
  if (modelId.length <= 16) return modelId;
  return `${modelId.slice(0, 15)}…`;
}

export function formatErrorMessage(err: unknown): string {
  if (typeof err === "string") return err;
  if (err instanceof Error) return err.message;
  if (err && typeof err === "object" && "message" in err && typeof err.message === "string") {
    return err.message;
  }
  try {
    return JSON.stringify(err);
  } catch {
    return "发生未知错误";
  }
}
