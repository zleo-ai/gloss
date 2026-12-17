import { useEffect, useMemo, useRef, useState } from "react";
import {
  AlertCircleIcon,
  ArrowLeftIcon,
  CheckIcon,
  CloseIcon,
  EyeIcon,
  EyeOffIcon,
  LoaderIcon,
  PlugIcon,
} from "./Icons";
import { hideMainWindow, saveConfig, testConnection } from "../lib/tauri";
import {
  SELECTION_EXCLUSION_LANG_OPTIONS,
  formatErrorMessage,
  geminiSupportsThinkingOff,
  isProviderConfigured,
  normalizeExcludedLanguages,
  type ApiProviderId,
  type AppConfig,
  type GeminiThinkingLevel,
  type ProviderId,
  type SelectionExclusionLang,
  type ThemeMode,
} from "../lib/types";

interface SettingsViewProps {
  config: AppConfig;
  initialProviderTab?: ProviderId;
  onConfigSaved: (saved: AppConfig) => void;
  onPreviewTheme: (theme: ThemeMode) => void;
  onBack: () => void;
}

const PROVIDER_TABS: readonly { id: ApiProviderId; label: string }[] = [
  { id: "anthropic", label: "Anthropic" },
  { id: "gemini", label: "Google AI" },
  { id: "deepseek", label: "DeepSeek" },
  { id: "openai_compat", label: "OpenAI 兼容" },
] as const;

function resolveInitialTab(
  initialProviderTab: ProviderId | undefined,
  currentProvider: ProviderId
): ApiProviderId {
  if (initialProviderTab && initialProviderTab !== "google_web") {
    return initialProviderTab;
  }
  if (currentProvider !== "google_web") {
    return currentProvider;
  }
  return "anthropic";
}

const ANTHROPIC_MODELS: readonly { id: string; name: string; note: string }[] = [
  { id: "claude-haiku-5-5", name: "Haiku 5.5", note: "极速直出 · 默认推荐" },
  { id: "claude-sonnet-5-5", name: "Sonnet 5.5", note: "长难句与润色更稳" },
] as const;

const GEMINI_MODELS: readonly { id: string; name: string; note: string }[] = [
  { id: "gemini-4-hydrogen", name: "Hydrogen", note: "均衡质量与速度" },
  { id: "gemini-3.5-flash-lite", name: "Flash-Lite", note: "轻量低延迟" },
] as const;

const DEEPSEEK_MODELS: readonly { id: string; name: string; note: string }[] = [
  { id: "deepseek-flash", name: "V4.1 Flash", note: "无思考极速 · 默认推荐" },
  { id: "deepseek-v4-pro", name: "V4 Pro", note: "复杂长句与精细润色" },
] as const;

const GEMINI_THINKING_OPTIONS: readonly { value: GeminiThinkingLevel; label: string }[] = [
  { value: "off", label: "关闭" },
  { value: "low", label: "低" },
  { value: "medium", label: "中" },
] as const;

const THEME_OPTIONS: readonly { value: ThemeMode; label: string }[] = [
  { value: "system", label: "跟随系统" },
  { value: "light", label: "浅色" },
  { value: "dark", label: "深色" },
] as const;

type HotkeyField = "hotkey_translate" | "hotkey_toggle";

function formatKeyEventToShortcut(
  event: Pick<globalThis.KeyboardEvent, "key" | "ctrlKey" | "altKey" | "shiftKey" | "metaKey">
): string | null {
  const ignoredKeys = new Set([
    "Control",
    "Alt",
    "Shift",
    "Meta",
    "OS",
    "Unidentified",
    "Process",
    "Dead",
  ]);
  if (ignoredKeys.has(event.key)) return null;

  const parts: string[] = [];
  if (event.ctrlKey) parts.push("Ctrl");
  if (event.altKey) parts.push("Alt");
  if (event.shiftKey) parts.push("Shift");
  if (event.metaKey) parts.push("Super");

  if (parts.length === 0) return null;

  let mainKey = event.key;
  if (mainKey === " ") {
    mainKey = "Space";
  } else if (mainKey.length === 1) {
    mainKey = mainKey.toUpperCase();
  } else if (mainKey.startsWith("Arrow")) {
    mainKey = mainKey.slice(5);
  }

  parts.push(mainKey);
  return parts.join("+");
}

function configsEqual(a: AppConfig, b: AppConfig): boolean {
  return (
    a.provider === b.provider &&
    a.anthropic_api_key === b.anthropic_api_key &&
    a.anthropic_base_url === b.anthropic_base_url &&
    a.anthropic_model === b.anthropic_model &&
    a.anthropic_disable_thinking === b.anthropic_disable_thinking &&
    a.gemini_api_key === b.gemini_api_key &&
    a.gemini_base_url === b.gemini_base_url &&
    a.gemini_model === b.gemini_model &&
    a.gemini_thinking_level === b.gemini_thinking_level &&
    a.deepseek_api_key === b.deepseek_api_key &&
    a.deepseek_base_url === b.deepseek_base_url &&
    a.deepseek_model === b.deepseek_model &&
    a.deepseek_disable_thinking === b.deepseek_disable_thinking &&
    a.openai_api_key === b.openai_api_key &&
    a.openai_base_url === b.openai_base_url &&
    a.openai_model === b.openai_model &&
    a.cache_enabled === b.cache_enabled &&
    a.history_enabled === b.history_enabled &&
    a.enabled_channels.join("|") === b.enabled_channels.join("|") &&
    a.target_lang === b.target_lang &&
    a.mode === b.mode &&
    a.hotkey_translate === b.hotkey_translate &&
    a.hotkey_toggle === b.hotkey_toggle &&
    a.mouse_selection_enabled === b.mouse_selection_enabled &&
    [...normalizeExcludedLanguages(a.selection_excluded_languages)]
      .sort()
      .join("|") ===
      [...normalizeExcludedLanguages(b.selection_excluded_languages)]
        .sort()
        .join("|") &&
    a.theme === b.theme &&
    a.always_on_top === b.always_on_top
  );
}

export function SettingsView({
  config,
  initialProviderTab,
  onConfigSaved,
  onPreviewTheme,
  onBack,
}: SettingsViewProps) {
  const [activeTab, setActiveTab] = useState<ApiProviderId>(() =>
    resolveInitialTab(initialProviderTab, config.provider)
  );
  const [draft, setDraft] = useState<AppConfig>(() => ({
    ...config,
    enabled_channels: [...config.enabled_channels],
    selection_excluded_languages: normalizeExcludedLanguages(
      config.selection_excluded_languages
    ),
  }));
  const [revealedKey, setRevealedKey] = useState<Record<ApiProviderId, boolean>>({
    anthropic: false,
    gemini: false,
    deepseek: false,
    openai_compat: false,
  });
  const [recordingHotkey, setRecordingHotkey] = useState<HotkeyField | null>(null);
  const hotkeyInputRefs = useRef<Record<HotkeyField, HTMLInputElement | null>>({
    hotkey_translate: null,
    hotkey_toggle: null,
  });
  const [isSaving, setIsSaving] = useState(false);
  const [saveNotice, setSaveNotice] = useState<{
    kind: "saved" | "error";
    text: string;
  } | null>(null);
  const [isTesting, setIsTesting] = useState(false);
  const [testResult, setTestResult] = useState<{
    kind: "ok" | "error";
    text: string;
  } | null>(null);

  const isDirty = useMemo(() => !configsEqual(draft, config), [draft, config]);

  // Sync live theme preview; revert if user leaves without saving
  useEffect(() => {
    onPreviewTheme(draft.theme);
  }, [draft.theme, onPreviewTheme]);

  useEffect(() => {
    const onWindowKeyDown = (event: globalThis.KeyboardEvent) => {
      if (recordingHotkey) {
        event.preventDefault();
        event.stopPropagation();
        if (event.key === "Escape") {
          setRecordingHotkey(null);
          return;
        }
        const formatted = formatKeyEventToShortcut(event);
        if (formatted) {
          updateDraft(recordingHotkey, formatted);
          setRecordingHotkey(null);
        }
        return;
      }

      if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "s") {
        event.preventDefault();
        void handleSave();
      } else if (event.key === "Escape") {
        event.preventDefault();
        handleReturn();
      }
    };
    window.addEventListener("keydown", onWindowKeyDown, true);
    return () => window.removeEventListener("keydown", onWindowKeyDown, true);
  });

  const updateDraft = <K extends keyof AppConfig>(key: K, value: AppConfig[K]) => {
    setDraft((prev) => ({ ...prev, [key]: value }));
    setSaveNotice(null);
  };

  const handleReturn = () => {
    onPreviewTheme(config.theme);
    onBack();
  };

  const handleSave = async (): Promise<AppConfig | null> => {
    if (isSaving) return null;
    setIsSaving(true);
    setSaveNotice(null);
    try {
      const geminiModel = draft.gemini_model.trim() || "gemini-4-hydrogen";
      const geminiThinkingLevel =
        !geminiSupportsThinkingOff(geminiModel) && draft.gemini_thinking_level === "off"
          ? "low"
          : draft.gemini_thinking_level;
      const normalized: AppConfig = {
        ...draft,
        anthropic_api_key: draft.anthropic_api_key.trim(),
        anthropic_base_url:
          draft.anthropic_base_url.trim() || "https://api.anthropic.com",
        anthropic_model: draft.anthropic_model.trim() || "claude-haiku-5-5",
        gemini_api_key: draft.gemini_api_key.trim(),
        gemini_base_url:
          draft.gemini_base_url.trim() || "https://generativelanguage.googleapis.com",
        gemini_model: geminiModel,
        gemini_thinking_level: geminiThinkingLevel,
        deepseek_api_key: draft.deepseek_api_key.trim(),
        deepseek_base_url:
          draft.deepseek_base_url.trim() || "https://api.deepseek.com",
        deepseek_model: draft.deepseek_model.trim() || "deepseek-flash",
        openai_api_key: draft.openai_api_key.trim(),
        openai_base_url:
          draft.openai_base_url.trim() || "https://api.openai.com/v1",
        openai_model: draft.openai_model.trim() || "gpt-4o-mini",
        hotkey_translate: draft.hotkey_translate.trim(),
        hotkey_toggle: draft.hotkey_toggle.trim(),
        selection_excluded_languages: normalizeExcludedLanguages(
          draft.selection_excluded_languages
        ),
      };
      const saved = await saveConfig(normalized);
      setDraft(saved);
      onConfigSaved(saved);
      setSaveNotice({ kind: "saved", text: "已保存" });
      window.setTimeout(() => {
        setSaveNotice((prev) => (prev?.kind === "saved" ? null : prev));
      }, 1800);
      return saved;
    } catch (err) {
      setSaveNotice({ kind: "error", text: formatErrorMessage(err) });
      return null;
    } finally {
      setIsSaving(false);
    }
  };

  const handleTestConnection = async () => {
    if (isTesting) return;
    setTestResult(null);

    if (!isProviderConfigured(draft, activeTab)) {
      setTestResult({
        kind: "error",
        text: "请先填写当前服务商的 API Key 再测试连接。",
      });
      return;
    }

    setIsTesting(true);
    try {
      // Persist active draft first so Rust backend tests the exact credentials & model shown here
      const saved = await handleSave();
      if (!saved) {
        setIsTesting(false);
        return;
      }
      const message = await testConnection(activeTab);
      setTestResult({ kind: "ok", text: message });
    } catch (err) {
      setTestResult({ kind: "error", text: formatErrorMessage(err) });
    } finally {
      setIsTesting(false);
    }
  };

  const toggleReveal = (provider: ApiProviderId) => {
    setRevealedKey((prev) => ({ ...prev, [provider]: !prev[provider] }));
  };

  const renderApiKeyField = (
    provider: ApiProviderId,
    value: string,
    onChange: (next: string) => void,
    placeholder: string
  ) => {
    const shown = revealedKey[provider];
    return (
      <div className="space-y-1">
        <label className="block text-[12px] font-medium text-[var(--ink-secondary)]">
          API Key
        </label>
        <div className="relative flex items-center">
          <input
            type={shown ? "text" : "password"}
            value={value}
            onChange={(e) => onChange(e.target.value)}
            placeholder={placeholder}
            autoComplete="off"
            spellCheck={false}
            className="gloss-transition gloss-focus h-8 w-full rounded-[8px] border border-[var(--border-hairline)] bg-[var(--bg-card)] pl-2.5 pr-8 font-mono text-[12px] text-[var(--ink-primary)] placeholder:text-[var(--ink-tertiary)] focus:border-[var(--border-strong)] focus:outline-none"
          />
          <button
            type="button"
            onClick={() => toggleReveal(provider)}
            aria-label={shown ? "隐藏密钥" : "显示密钥"}
            title={shown ? "隐藏密钥" : "显示密钥"}
            className="gloss-transition gloss-focus absolute right-1 flex h-6 w-6 cursor-pointer items-center justify-center rounded-[6px] text-[var(--ink-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--ink-primary)]"
          >
            {shown ? <EyeOffIcon size={14} /> : <EyeIcon size={14} />}
          </button>
        </div>
      </div>
    );
  };

  return (
    <div className="flex h-full w-full flex-col overflow-hidden">
      {/* 38px Draggable Settings Header */}
      <header
        data-tauri-drag-region
        className="flex h-[38px] shrink-0 items-center justify-between border-b border-[var(--border-hairline)] px-2.5 select-none"
      >
        <div className="flex items-center gap-1.5">
          <button
            type="button"
            onClick={handleReturn}
            aria-label="返回翻译界面"
            title="返回"
            className="gloss-transition gloss-focus flex h-[26px] w-[26px] cursor-pointer items-center justify-center rounded-[7px] text-[var(--ink-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--ink-primary)]"
          >
            <ArrowLeftIcon size={15} />
          </button>
          <span className="pointer-events-none text-[13px] font-semibold tracking-[-0.01em] text-[var(--ink-primary)]">
            设置
          </span>
          {isDirty && (
            <span
              title="有未保存更改"
              className="h-1.5 w-1.5 rounded-full bg-[var(--accent)]"
            />
          )}
        </div>

        <div data-tauri-drag-region className="h-full flex-1" />

        <button
          type="button"
          onClick={() => void hideMainWindow()}
          aria-label="隐藏窗口"
          title="隐藏到托盘"
          className="gloss-transition gloss-focus flex h-[26px] w-[26px] cursor-pointer items-center justify-center rounded-[7px] text-[var(--ink-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--ink-primary)]"
        >
          <CloseIcon size={14} />
        </button>
      </header>

      {/* Scrollable Settings Body */}
      <div className="gloss-scroll flex-1 space-y-4 overflow-y-auto px-3.5 py-3">
        {/* Section 1: Model Provider */}
        <section className="space-y-2.5">
          <div className="flex items-center justify-between">
            <h2 className="m-0 text-[12px] font-semibold tracking-[0.01em] text-[var(--ink-secondary)]">
              模型服务商
            </h2>
            <span className="font-mono text-[11px] text-[var(--ink-tertiary)]">
              本地配置 · 直连请求
            </span>
          </div>

          {/* 4-Segment Provider Tabs */}
          <div
            role="tablist"
            aria-label="选择模型服务商"
            className="grid grid-cols-4 gap-1 rounded-[10px] border border-[var(--border-hairline)] bg-[var(--bg-well)] p-1"
          >
            {PROVIDER_TABS.map((tab) => {
              const selected = activeTab === tab.id;
              const configured = isProviderConfigured(draft, tab.id);
              return (
                <button
                  key={tab.id}
                  type="button"
                  role="tab"
                  aria-selected={selected}
                  onClick={() => {
                    setActiveTab(tab.id);
                    updateDraft("provider", tab.id);
                    setTestResult(null);
                  }}
                  className={`gloss-transition gloss-focus flex h-7 cursor-pointer items-center justify-center gap-1 whitespace-nowrap rounded-[7px] px-1.5 text-[11.5px] font-medium ${
                    selected
                      ? "border border-[var(--border-hairline)] bg-[var(--bg-card)] text-[var(--ink-primary)] shadow-[0_1px_2px_oklch(0.15_0.01_250/0.08)]"
                      : "border border-transparent text-[var(--ink-secondary)] hover:text-[var(--ink-primary)]"
                  }`}
                >
                  <span>{tab.label}</span>
                  {configured && (
                    <span
                      title="已配置"
                      className={`h-1.5 w-1.5 shrink-0 rounded-full ${
                        selected ? "bg-[var(--accent)]" : "bg-[var(--ink-tertiary)]"
                      }`}
                    />
                  )}
                </button>
              );
            })}
          </div>

          {/* Provider Detail Card */}
          <div className="space-y-3 rounded-[11px] border border-[var(--border-hairline)] bg-[var(--bg-well)] p-3">
            {activeTab === "anthropic" && (
              <>
                {renderApiKeyField(
                  "anthropic",
                  draft.anthropic_api_key,
                  (val) => updateDraft("anthropic_api_key", val),
                  "sk-ant-api03-..."
                )}

                <div className="space-y-1.5">
                  <label className="block text-[12px] font-medium text-[var(--ink-secondary)]">
                    模型
                  </label>
                  <div className="grid grid-cols-2 gap-1.5">
                    {ANTHROPIC_MODELS.map((preset) => {
                      const active = draft.anthropic_model === preset.id;
                      return (
                        <button
                          key={preset.id}
                          type="button"
                          onClick={() => updateDraft("anthropic_model", preset.id)}
                          className={`gloss-transition gloss-focus flex cursor-pointer flex-col items-start rounded-[8px] border px-2.5 py-1.5 text-left ${
                            active
                              ? "border-[var(--accent-border)] bg-[var(--accent-soft)]"
                              : "border-[var(--border-hairline)] bg-[var(--bg-card)] hover:border-[var(--border-strong)]"
                          }`}
                        >
                          <span
                            className={`text-[12.5px] font-semibold ${
                              active
                                ? "text-[var(--accent)]"
                                : "text-[var(--ink-primary)]"
                            }`}
                          >
                            {preset.name}
                          </span>
                          <span className="text-[11px] text-[var(--ink-secondary)]">
                            {preset.note}
                          </span>
                        </button>
                      );
                    })}
                  </div>
                  <input
                    type="text"
                    value={draft.anthropic_model}
                    onChange={(e) => updateDraft("anthropic_model", e.target.value)}
                    placeholder="claude-haiku-5-5"
                    spellCheck={false}
                    className="gloss-transition gloss-focus h-8 w-full rounded-[8px] border border-[var(--border-hairline)] bg-[var(--bg-card)] px-2.5 font-mono text-[12px] text-[var(--ink-primary)] placeholder:text-[var(--ink-tertiary)] focus:border-[var(--border-strong)] focus:outline-none"
                  />
                </div>

                <div className="space-y-1">
                  <label className="block text-[12px] font-medium text-[var(--ink-secondary)]">
                    Base URL
                  </label>
                  <input
                    type="text"
                    value={draft.anthropic_base_url}
                    onChange={(e) => updateDraft("anthropic_base_url", e.target.value)}
                    placeholder="https://api.anthropic.com"
                    spellCheck={false}
                    className="gloss-transition gloss-focus h-8 w-full rounded-[8px] border border-[var(--border-hairline)] bg-[var(--bg-card)] px-2.5 font-mono text-[12px] text-[var(--ink-primary)] placeholder:text-[var(--ink-tertiary)] focus:border-[var(--border-strong)] focus:outline-none"
                  />
                </div>

                {/* Disable Thinking Toggle */}
                <div className="flex items-start justify-between gap-3 rounded-[8px] border border-[var(--border-hairline)] bg-[var(--bg-card)] px-2.5 py-2">
                  <div className="space-y-0.5">
                    <div className="text-[12.5px] font-medium text-[var(--ink-primary)]">
                      关闭深度思考
                    </div>
                    <p className="m-0 text-[11.5px] leading-[1.45] text-[var(--ink-secondary)]">
                      默认开启。禁用思考链路并以低开销直出译文，获得最快首字延迟（TTFT）。
                    </p>
                  </div>
                  <button
                    type="button"
                    role="switch"
                    aria-checked={draft.anthropic_disable_thinking}
                    aria-label="关闭深度思考"
                    onClick={() =>
                      updateDraft(
                        "anthropic_disable_thinking",
                        !draft.anthropic_disable_thinking
                      )
                    }
                    className={`gloss-transition gloss-focus relative mt-0.5 inline-flex h-5 w-9 shrink-0 cursor-pointer items-center rounded-full border ${
                      draft.anthropic_disable_thinking
                        ? "border-transparent bg-[var(--accent)]"
                        : "border-[var(--border-strong)] bg-[var(--bg-well)]"
                    }`}
                  >
                    <span
                      className={`gloss-transition block h-3.5 w-3.5 rounded-full shadow-xs ${
                        draft.anthropic_disable_thinking
                          ? "translate-x-[18px] bg-[var(--accent-ink)]"
                          : "translate-x-[2px] bg-[var(--ink-secondary)]"
                      }`}
                    />
                  </button>
                </div>
              </>
            )}

            {activeTab === "gemini" && (
              <>
                {renderApiKeyField(
                  "gemini",
                  draft.gemini_api_key,
                  (val) => updateDraft("gemini_api_key", val),
                  "AIza..."
                )}

                <div className="space-y-1.5">
                  <label className="block text-[12px] font-medium text-[var(--ink-secondary)]">
                    模型
                  </label>
                  <div className="grid grid-cols-2 gap-1.5">
                    {GEMINI_MODELS.map((preset) => {
                      const active = draft.gemini_model === preset.id;
                      return (
                        <button
                          key={preset.id}
                          type="button"
                          onClick={() => {
                            setDraft((prev) => ({
                              ...prev,
                              gemini_model: preset.id,
                              gemini_thinking_level:
                                !geminiSupportsThinkingOff(preset.id) &&
                                prev.gemini_thinking_level === "off"
                                  ? "low"
                                  : prev.gemini_thinking_level,
                            }));
                            setSaveNotice(null);
                          }}
                          className={`gloss-transition gloss-focus flex cursor-pointer flex-col items-start rounded-[8px] border px-2.5 py-1.5 text-left ${
                            active
                              ? "border-[var(--accent-border)] bg-[var(--accent-soft)]"
                              : "border-[var(--border-hairline)] bg-[var(--bg-card)] hover:border-[var(--border-strong)]"
                          }`}
                        >
                          <span
                            className={`text-[12.5px] font-semibold ${
                              active
                                ? "text-[var(--accent)]"
                                : "text-[var(--ink-primary)]"
                            }`}
                          >
                            {preset.name}
                          </span>
                          <span className="text-[11px] text-[var(--ink-secondary)]">
                            {preset.note}
                          </span>
                        </button>
                      );
                    })}
                  </div>
                  <input
                    type="text"
                    value={draft.gemini_model}
                    onChange={(e) => {
                      const nextModel = e.target.value;
                      setDraft((prev) => ({
                        ...prev,
                        gemini_model: nextModel,
                        gemini_thinking_level:
                          !geminiSupportsThinkingOff(nextModel) &&
                          prev.gemini_thinking_level === "off"
                            ? "low"
                            : prev.gemini_thinking_level,
                      }));
                      setSaveNotice(null);
                    }}
                    placeholder="gemini-4-hydrogen"
                    spellCheck={false}
                    className="gloss-transition gloss-focus h-8 w-full rounded-[8px] border border-[var(--border-hairline)] bg-[var(--bg-card)] px-2.5 font-mono text-[12px] text-[var(--ink-primary)] placeholder:text-[var(--ink-tertiary)] focus:border-[var(--border-strong)] focus:outline-none"
                  />
                </div>

                {(() => {
                  const offDisabled = !geminiSupportsThinkingOff(draft.gemini_model);
                  const activeLevel =
                    offDisabled && draft.gemini_thinking_level === "off"
                      ? "low"
                      : draft.gemini_thinking_level;
                  return (
                    <div className="space-y-1.5">
                      <div className="flex items-center justify-between">
                        <label className="text-[12px] font-medium text-[var(--ink-secondary)]">
                          思考档位 (Thinking Level)
                        </label>
                        <span className="font-mono text-[11px] text-[var(--ink-tertiary)]">
                          {activeLevel}
                        </span>
                      </div>
                      <div className="grid grid-cols-3 gap-1 rounded-[8px] border border-[var(--border-hairline)] bg-[var(--bg-card)] p-0.5">
                        {GEMINI_THINKING_OPTIONS.map((opt) => {
                          const disabled = opt.value === "off" && offDisabled;
                          const active = !disabled && activeLevel === opt.value;
                          return (
                            <button
                              key={opt.value}
                              type="button"
                              disabled={disabled}
                              aria-disabled={disabled}
                              title={
                                disabled
                                  ? "Gemini 4 系列不支持关闭思考，最低档为低 (LOW)"
                                  : undefined
                              }
                              onClick={() => {
                                if (!disabled) {
                                  updateDraft("gemini_thinking_level", opt.value);
                                }
                              }}
                              className={`gloss-transition gloss-focus h-7 rounded-[6px] text-[12px] font-medium ${
                                disabled
                                  ? "cursor-not-allowed text-[var(--ink-tertiary)] opacity-45"
                                  : active
                                    ? "cursor-pointer bg-[var(--accent-soft)] text-[var(--accent)]"
                                    : "cursor-pointer text-[var(--ink-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--ink-primary)]"
                              }`}
                            >
                              {opt.label}
                            </button>
                          );
                        })}
                      </div>
                      <p className="m-0 text-[11px] leading-[1.4] text-[var(--ink-tertiary)]">
                        {offDisabled
                          ? "Gemini 4 Hydrogen 不支持关闭思考，最低档为低 (LOW)。"
                          : "关闭档将使用最小思考开销（0 思考 token）。"}
                      </p>
                    </div>
                  );
                })()}

                <div className="space-y-1">
                  <label className="block text-[12px] font-medium text-[var(--ink-secondary)]">
                    Base URL
                  </label>
                  <input
                    type="text"
                    value={draft.gemini_base_url}
                    onChange={(e) => updateDraft("gemini_base_url", e.target.value)}
                    placeholder="https://generativelanguage.googleapis.com"
                    spellCheck={false}
                    className="gloss-transition gloss-focus h-8 w-full rounded-[8px] border border-[var(--border-hairline)] bg-[var(--bg-card)] px-2.5 font-mono text-[12px] text-[var(--ink-primary)] placeholder:text-[var(--ink-tertiary)] focus:border-[var(--border-strong)] focus:outline-none"
                  />
                </div>
              </>
            )}

            {activeTab === "deepseek" && (
              <>
                {renderApiKeyField(
                  "deepseek",
                  draft.deepseek_api_key,
                  (val) => updateDraft("deepseek_api_key", val),
                  "sk-..."
                )}

                <div className="space-y-1.5">
                  <label className="block text-[12px] font-medium text-[var(--ink-secondary)]">
                    模型
                  </label>
                  <div className="grid grid-cols-2 gap-1.5">
                    {DEEPSEEK_MODELS.map((preset) => {
                      const active = draft.deepseek_model === preset.id;
                      return (
                        <button
                          key={preset.id}
                          type="button"
                          onClick={() => updateDraft("deepseek_model", preset.id)}
                          className={`gloss-transition gloss-focus flex cursor-pointer flex-col items-start rounded-[8px] border px-2.5 py-1.5 text-left ${
                            active
                              ? "border-[var(--accent-border)] bg-[var(--accent-soft)]"
                              : "border-[var(--border-hairline)] bg-[var(--bg-card)] hover:border-[var(--border-strong)]"
                          }`}
                        >
                          <span
                            className={`text-[12.5px] font-semibold ${
                              active
                                ? "text-[var(--accent)]"
                                : "text-[var(--ink-primary)]"
                            }`}
                          >
                            {preset.name}
                          </span>
                          <span className="text-[11px] text-[var(--ink-secondary)]">
                            {preset.note}
                          </span>
                        </button>
                      );
                    })}
                  </div>
                  <input
                    type="text"
                    value={draft.deepseek_model}
                    onChange={(e) => updateDraft("deepseek_model", e.target.value)}
                    placeholder="deepseek-flash"
                    spellCheck={false}
                    className="gloss-transition gloss-focus h-8 w-full rounded-[8px] border border-[var(--border-hairline)] bg-[var(--bg-card)] px-2.5 font-mono text-[12px] text-[var(--ink-primary)] placeholder:text-[var(--ink-tertiary)] focus:border-[var(--border-strong)] focus:outline-none"
                  />
                </div>

                <div className="space-y-1">
                  <label className="block text-[12px] font-medium text-[var(--ink-secondary)]">
                    Base URL
                  </label>
                  <input
                    type="text"
                    value={draft.deepseek_base_url}
                    onChange={(e) => updateDraft("deepseek_base_url", e.target.value)}
                    placeholder="https://api.deepseek.com"
                    spellCheck={false}
                    className="gloss-transition gloss-focus h-8 w-full rounded-[8px] border border-[var(--border-hairline)] bg-[var(--bg-card)] px-2.5 font-mono text-[12px] text-[var(--ink-primary)] placeholder:text-[var(--ink-tertiary)] focus:border-[var(--border-strong)] focus:outline-none"
                  />
                </div>

                {/* Disable Thinking Toggle */}
                <div className="flex items-start justify-between gap-3 rounded-[8px] border border-[var(--border-hairline)] bg-[var(--bg-card)] px-2.5 py-2">
                  <div className="space-y-0.5">
                    <div className="text-[12.5px] font-medium text-[var(--ink-primary)]">
                      关闭深度思考
                    </div>
                    <p className="m-0 text-[11.5px] leading-[1.45] text-[var(--ink-secondary)]">
                      默认开启。显式发送{" "}
                      <code className="font-mono text-[11px]">
                        thinking: disabled
                      </code>
                      ，使 DeepSeek V4.1 Flash 以无思考模式直出译文，降低首字延迟。
                    </p>
                  </div>
                  <button
                    type="button"
                    role="switch"
                    aria-checked={draft.deepseek_disable_thinking}
                    aria-label="关闭深度思考"
                    onClick={() =>
                      updateDraft(
                        "deepseek_disable_thinking",
                        !draft.deepseek_disable_thinking
                      )
                    }
                    className={`gloss-transition gloss-focus relative mt-0.5 inline-flex h-5 w-9 shrink-0 cursor-pointer items-center rounded-full border ${
                      draft.deepseek_disable_thinking
                        ? "border-transparent bg-[var(--accent)]"
                        : "border-[var(--border-strong)] bg-[var(--bg-well)]"
                    }`}
                  >
                    <span
                      className={`gloss-transition block h-3.5 w-3.5 rounded-full shadow-xs ${
                        draft.deepseek_disable_thinking
                          ? "translate-x-[18px] bg-[var(--accent-ink)]"
                          : "translate-x-[2px] bg-[var(--ink-secondary)]"
                      }`}
                    />
                  </button>
                </div>
              </>
            )}

            {activeTab === "openai_compat" && (
              <>
                <div className="space-y-1">
                  <label className="block text-[12px] font-medium text-[var(--ink-secondary)]">
                    Base URL
                  </label>
                  <input
                    type="text"
                    value={draft.openai_base_url}
                    onChange={(e) => updateDraft("openai_base_url", e.target.value)}
                    placeholder="https://api.openai.com/v1"
                    spellCheck={false}
                    className="gloss-transition gloss-focus h-8 w-full rounded-[8px] border border-[var(--border-hairline)] bg-[var(--bg-card)] px-2.5 font-mono text-[12px] text-[var(--ink-primary)] placeholder:text-[var(--ink-tertiary)] focus:border-[var(--border-strong)] focus:outline-none"
                  />
                </div>

                {renderApiKeyField(
                  "openai_compat",
                  draft.openai_api_key,
                  (val) => updateDraft("openai_api_key", val),
                  "sk-...（本地 localhost / 127.0.0.1 可留空）"
                )}

                <div className="space-y-1">
                  <label className="block text-[12px] font-medium text-[var(--ink-secondary)]">
                    模型 ID
                  </label>
                  <input
                    type="text"
                    value={draft.openai_model}
                    onChange={(e) => updateDraft("openai_model", e.target.value)}
                    placeholder="gpt-4o-mini"
                    spellCheck={false}
                    className="gloss-transition gloss-focus h-8 w-full rounded-[8px] border border-[var(--border-hairline)] bg-[var(--bg-card)] px-2.5 font-mono text-[12px] text-[var(--ink-primary)] placeholder:text-[var(--ink-tertiary)] focus:border-[var(--border-strong)] focus:outline-none"
                  />
                </div>
              </>
            )}

            {/* Test Connection Row */}
            <div className="space-y-2 border-t border-[var(--border-hairline)] pt-2.5">
              <div className="flex items-center justify-between gap-2">
                <span className="text-[11.5px] text-[var(--ink-secondary)]">
                  发送最小翻译请求检验密钥与延迟
                </span>
                <button
                  type="button"
                  disabled={isTesting}
                  onClick={() => void handleTestConnection()}
                  className="gloss-transition gloss-focus inline-flex h-7 shrink-0 cursor-pointer items-center gap-1.5 rounded-[7px] border border-[var(--border-strong)] bg-[var(--bg-card)] px-2.5 text-[12px] font-medium text-[var(--ink-primary)] hover:bg-[var(--bg-hover)] disabled:cursor-not-allowed disabled:opacity-60"
                >
                  {isTesting ? (
                    <LoaderIcon size={13} className="gloss-spin" />
                  ) : (
                    <PlugIcon size={13} />
                  )}
                  <span>{isTesting ? "测试中…" : "测试连接"}</span>
                </button>
              </div>

              {testResult && (
                <div
                  role="status"
                  className={`flex items-start gap-2 rounded-[8px] border px-2.5 py-2 text-[12px] leading-[1.45] select-text ${
                    testResult.kind === "ok"
                      ? "border-[var(--success-border)] bg-[var(--success-soft)] text-[var(--success)]"
                      : "border-[var(--danger-border)] bg-[var(--danger-soft)] text-[var(--danger)]"
                  }`}
                >
                  {testResult.kind === "ok" ? (
                    <CheckIcon size={14} className="mt-0.5 shrink-0" />
                  ) : (
                    <AlertCircleIcon size={14} className="mt-0.5 shrink-0" />
                  )}
                  <span className="font-mono text-[11.5px] break-all">
                    {testResult.text}
                  </span>
                </div>
              )}
            </div>
          </div>
        </section>

        {/* Section 2: Behavior & Appearance */}
        <section className="space-y-2.5">
          <h2 className="m-0 text-[12px] font-semibold tracking-[0.01em] text-[var(--ink-secondary)]">
            交互与外观
          </h2>

          <div className="space-y-3 rounded-[11px] border border-[var(--border-hairline)] bg-[var(--bg-well)] p-3">
            {/* Theme Segmented Control */}
            <div className="space-y-1.5">
              <label className="block text-[12px] font-medium text-[var(--ink-secondary)]">
                外观主题
              </label>
              <div className="grid grid-cols-3 gap-1 rounded-[8px] border border-[var(--border-hairline)] bg-[var(--bg-card)] p-0.5">
                {THEME_OPTIONS.map((opt) => {
                  const active = draft.theme === opt.value;
                  return (
                    <button
                      key={opt.value}
                      type="button"
                      onClick={() => updateDraft("theme", opt.value)}
                      className={`gloss-transition gloss-focus h-7 cursor-pointer rounded-[6px] text-[12px] font-medium ${
                        active
                          ? "bg-[var(--accent-soft)] text-[var(--accent)]"
                          : "text-[var(--ink-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--ink-primary)]"
                      }`}
                    >
                      {opt.label}
                    </button>
                  );
                })}
              </div>
            </div>

            {/* Mouse Selection Float Icon Toggle + Per-Language Suppression */}
            <div className="space-y-2.5 rounded-[8px] border border-[var(--border-hairline)] bg-[var(--bg-card)] px-2.5 py-2">
              <div className="flex items-start justify-between gap-3">
                <div className="space-y-0.5">
                  <div className="text-[12.5px] font-medium text-[var(--ink-primary)]">
                    划词悬浮触发图标
                  </div>
                  <p className="m-0 text-[11.5px] leading-[1.45] text-[var(--ink-secondary)]">
                    拖选或双击文字后，在光标旁轻量浮现触发按钮。
                  </p>
                </div>
                <button
                  type="button"
                  role="switch"
                  aria-checked={draft.mouse_selection_enabled}
                  aria-label="划词悬浮触发图标"
                  onClick={() =>
                    updateDraft(
                      "mouse_selection_enabled",
                      !draft.mouse_selection_enabled
                    )
                  }
                  className={`gloss-transition gloss-focus relative mt-0.5 inline-flex h-5 w-9 shrink-0 cursor-pointer items-center rounded-full border ${
                    draft.mouse_selection_enabled
                      ? "border-transparent bg-[var(--accent)]"
                      : "border-[var(--border-strong)] bg-[var(--bg-well)]"
                  }`}
                >
                  <span
                    className={`gloss-transition block h-3.5 w-3.5 rounded-full shadow-xs ${
                      draft.mouse_selection_enabled
                        ? "translate-x-[18px] bg-[var(--accent-ink)]"
                        : "translate-x-[2px] bg-[var(--ink-secondary)]"
                    }`}
                  />
                </button>
              </div>

              <div
                className={`space-y-1.5 border-t border-[var(--border-hairline)] pt-2 ${
                  draft.mouse_selection_enabled ? "" : "opacity-55"
                }`}
              >
                <div className="flex items-center justify-between gap-2">
                  <span className="text-[12px] font-medium text-[var(--ink-primary)]">
                    不弹出悬浮按钮的语言
                  </span>
                  <span className="font-mono text-[10.5px] text-[var(--ink-tertiary)]">
                    {normalizeExcludedLanguages(draft.selection_excluded_languages).length === 0
                      ? "全部弹出"
                      : `已跳过 ${normalizeExcludedLanguages(draft.selection_excluded_languages).length} 项`}
                  </span>
                </div>
                <div
                  role="group"
                  aria-label="不弹出悬浮按钮的语言"
                  className="grid grid-cols-4 gap-1.5"
                >
                  {SELECTION_EXCLUSION_LANG_OPTIONS.map((opt) => {
                    const currentExcluded = normalizeExcludedLanguages(
                      draft.selection_excluded_languages
                    );
                    const checked = currentExcluded.includes(opt.code);
                    const toggleLang = (code: SelectionExclusionLang) => {
                      const next = checked
                        ? currentExcluded.filter((item) => item !== code)
                        : [...currentExcluded, code];
                      updateDraft("selection_excluded_languages", next);
                    };
                    return (
                      <button
                        key={opt.code}
                        type="button"
                        aria-pressed={checked}
                        onClick={() => toggleLang(opt.code)}
                        className={`gloss-transition gloss-focus flex h-7 cursor-pointer items-center justify-center gap-1 rounded-[6px] border px-1.5 text-[11.5px] font-medium ${
                          checked
                            ? "border-[var(--accent-border)] bg-[var(--accent-soft)] text-[var(--accent)]"
                            : "border-[var(--border-hairline)] bg-[var(--bg-well)] text-[var(--ink-secondary)] hover:border-[var(--border-strong)] hover:text-[var(--ink-primary)]"
                        }`}
                      >
                        {checked && <CheckIcon size={11} className="shrink-0" />}
                        <span>{opt.label}</span>
                      </button>
                    );
                  })}
                </div>
                <p className="m-0 text-[11px] leading-[1.45] text-[var(--ink-secondary)]">
                  选中的语言在划词时不弹出悬浮翻译按钮，不影响快捷键与主窗口手动翻译。
                </p>
              </div>
            </div>

            {/* Translation Result Cache Toggle */}
            <div className="flex items-start justify-between gap-3 rounded-[8px] border border-[var(--border-hairline)] bg-[var(--bg-card)] px-2.5 py-2">
              <div className="space-y-0.5">
                <div className="text-[12.5px] font-medium text-[var(--ink-primary)]">
                  翻译结果缓存
                </div>
                <p className="m-0 text-[11.5px] leading-[1.45] text-[var(--ink-secondary)]">
                  相同文本与目标语言命中本地缓存时 0ms 秒出，跳过重复请求。
                </p>
              </div>
              <button
                type="button"
                role="switch"
                aria-checked={draft.cache_enabled}
                aria-label="翻译结果缓存"
                onClick={() => updateDraft("cache_enabled", !draft.cache_enabled)}
                className={`gloss-transition gloss-focus relative mt-0.5 inline-flex h-5 w-9 shrink-0 cursor-pointer items-center rounded-full border ${
                  draft.cache_enabled
                    ? "border-transparent bg-[var(--accent)]"
                    : "border-[var(--border-strong)] bg-[var(--bg-well)]"
                }`}
              >
                <span
                  className={`gloss-transition block h-3.5 w-3.5 rounded-full shadow-xs ${
                    draft.cache_enabled
                      ? "translate-x-[18px] bg-[var(--accent-ink)]"
                      : "translate-x-[2px] bg-[var(--ink-secondary)]"
                  }`}
                />
              </button>
            </div>

            {/* Translation History Toggle */}
            <div className="flex items-start justify-between gap-3 rounded-[8px] border border-[var(--border-hairline)] bg-[var(--bg-card)] px-2.5 py-2">
              <div className="space-y-0.5">
                <div className="text-[12.5px] font-medium text-[var(--ink-primary)]">
                  保存翻译历史记录
                </div>
                <p className="m-0 text-[11.5px] leading-[1.45] text-[var(--ink-secondary)]">
                  自动在本机保存各渠道译文，便于随时搜索、收藏与零开销回看。
                </p>
              </div>
              <button
                type="button"
                role="switch"
                aria-checked={draft.history_enabled}
                aria-label="保存翻译历史记录"
                onClick={() => updateDraft("history_enabled", !draft.history_enabled)}
                className={`gloss-transition gloss-focus relative mt-0.5 inline-flex h-5 w-9 shrink-0 cursor-pointer items-center rounded-full border ${
                  draft.history_enabled
                    ? "border-transparent bg-[var(--accent)]"
                    : "border-[var(--border-strong)] bg-[var(--bg-well)]"
                }`}
              >
                <span
                  className={`gloss-transition block h-3.5 w-3.5 rounded-full shadow-xs ${
                    draft.history_enabled
                      ? "translate-x-[18px] bg-[var(--accent-ink)]"
                      : "translate-x-[2px] bg-[var(--ink-secondary)]"
                  }`}
                />
              </button>
            </div>

            {/* Hotkeys */}
            <div className="grid grid-cols-2 gap-2.5">
              {(
                [
                  {
                    field: "hotkey_translate" as const,
                    label: "划词翻译快捷键",
                    placeholder: "Alt+D",
                  },
                  {
                    field: "hotkey_toggle" as const,
                    label: "呼出 / 隐藏窗口",
                    placeholder: "Alt+T",
                  },
                ] as const
              ).map((item) => {
                const isRec = recordingHotkey === item.field;
                return (
                  <div key={item.field} className="space-y-1">
                    <label className="block text-[12px] font-medium text-[var(--ink-secondary)]">
                      {item.label}
                    </label>
                    <div className="relative flex items-center">
                      <input
                        ref={(el) => {
                          hotkeyInputRefs.current[item.field] = el;
                        }}
                        type="text"
                        value={draft[item.field]}
                        readOnly={isRec}
                        onChange={(e) => updateDraft(item.field, e.target.value)}
                        onBlur={() => {
                          if (isRec) setRecordingHotkey(null);
                        }}
                        placeholder={isRec ? "按下组合键…" : item.placeholder}
                        spellCheck={false}
                        className={`gloss-transition gloss-focus h-8 w-full rounded-[8px] border bg-[var(--bg-card)] pl-2.5 pr-11 font-mono text-[12px] text-[var(--ink-primary)] placeholder:text-[var(--ink-tertiary)] focus:outline-none ${
                          isRec
                            ? "border-[var(--accent)] ring-1 ring-[var(--accent-border)]"
                            : "border-[var(--border-hairline)] focus:border-[var(--border-strong)]"
                        }`}
                      />
                      <button
                        type="button"
                        onMouseDown={(e) => e.preventDefault()}
                        onClick={() => {
                          if (isRec) {
                            setRecordingHotkey(null);
                          } else {
                            setRecordingHotkey(item.field);
                            hotkeyInputRefs.current[item.field]?.focus();
                          }
                        }}
                        className={`gloss-transition absolute right-1 rounded-[5px] px-1.5 py-0.5 text-[10.5px] font-medium cursor-pointer ${
                          isRec
                            ? "bg-[var(--accent)] text-[var(--accent-ink)]"
                            : "text-[var(--ink-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--ink-primary)]"
                        }`}
                      >
                        {isRec ? "按键" : "录制"}
                      </button>
                    </div>
                  </div>
                );
              })}
            </div>
          </div>
        </section>
      </div>

      {/* Sticky Footer Bar */}
      <footer className="flex h-[46px] shrink-0 items-center justify-between gap-2 border-t border-[var(--border-hairline)] bg-[var(--bg-card)] px-3.5">
        <div className="min-w-0 flex-1 truncate text-[12px]">
          {saveNotice?.kind === "saved" ? (
            <span className="inline-flex items-center gap-1 font-medium text-[var(--success)]">
              <CheckIcon size={13} />
              <span>{saveNotice.text}</span>
            </span>
          ) : saveNotice?.kind === "error" ? (
            <span
              title={saveNotice.text}
              className="inline-flex items-center gap-1 text-[var(--danger)]"
            >
              <AlertCircleIcon size={13} className="shrink-0" />
              <span className="truncate">{saveNotice.text}</span>
            </span>
          ) : isDirty ? (
            <span className="text-[var(--ink-secondary)]">有未保存更改</span>
          ) : (
            <span className="text-[var(--ink-tertiary)]">配置保存在本机</span>
          )}
        </div>

        <div className="flex shrink-0 items-center gap-1.5">
          <button
            type="button"
            onClick={handleReturn}
            className="gloss-transition gloss-focus h-7 cursor-pointer rounded-[7px] px-2.5 text-[12px] font-medium text-[var(--ink-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--ink-primary)]"
          >
            返回
          </button>
          <button
            type="button"
            disabled={isSaving}
            onClick={() => void handleSave()}
            className="gloss-transition gloss-focus inline-flex h-7 cursor-pointer items-center gap-1 rounded-[7px] bg-[var(--accent)] px-3 text-[12px] font-medium text-[var(--accent-ink)] hover:bg-[var(--accent-hover)] disabled:cursor-not-allowed disabled:opacity-60"
          >
            {isSaving ? (
              <LoaderIcon size={13} className="gloss-spin" />
            ) : (
              <CheckIcon size={13} />
            )}
            <span>{isSaving ? "保存中" : "保存设置"}</span>
          </button>
        </div>
      </footer>
    </div>
  );
}
