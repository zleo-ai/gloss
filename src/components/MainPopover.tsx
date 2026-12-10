import { useCallback, useEffect, useRef, useState } from "react";
import {
  AlertCircleIcon,
  CheckIcon,
  ChevronDownIcon,
  CloseIcon,
  CompressHeightIcon,
  CopyIcon,
  DeepSeekIcon,
  DiamondIcon,
  ExpandHeightIcon,
  GlobeIcon,
  HistoryIcon,
  KeyIcon,
  MarginaliaIcon,
  MonitorIcon,
  MoonIcon,
  PinIcon,
  PlugIcon,
  RefreshIcon,
  ReturnIcon,
  SettingsIcon,
  StopIcon,
  SunIcon,
} from "./Icons";
import {
  ChannelResultBody,
  MULTI_CHANNEL_CARD_MAX_HEIGHT_PX,
} from "./ChannelResultBody";
import { HistoryView } from "./HistoryView";
import { SettingsView } from "./SettingsView";
import {
  cancelTranslation,
  hideMainWindow,
  isTauriRuntime,
  onChunk,
  onDone,
  onError,
  onOpenSettings,
  onSelection,
  retryChannel,
  saveConfig,
  setAlwaysOnTop,
  startTranslation,
} from "../lib/tauri";
import {
  CHANNEL_PRESETS,
  MODE_OPTIONS,
  PROVIDER_LABELS,
  TARGET_LANG_OPTIONS,
  formatChannelSummary,
  formatErrorMessage,
  getActiveModelId,
  getEffectiveChannels,
  isProviderConfigured,
  normalizeProviderId,
  resolveChannelMeta,
  type AppConfig,
  type ChannelPreset,
  type HistoryRecord,
  type ProviderId,
  type TargetLang,
  type ThemeMode,
  type TranslateMode,
} from "../lib/types";

export type PanelView = "main" | "settings" | "history";

interface MainPopoverProps {
  config: AppConfig;
  initialView?: PanelView;
  onConfigChange: (next: AppConfig) => void;
  onPreviewTheme: (theme: ThemeMode) => void;
}

type ChannelStatus = "idle" | "streaming" | "done" | "error" | "history";

interface ChannelCardState {
  channel_id: string;
  provider: ProviderId;
  model: string;
  label: string;
  status: ChannelStatus;
  text: string;
  ttft_ms: number | null;
  total_ms: number | null;
  from_cache: boolean;
  error: string | null;
}

function createRequestId(): string {
  if (typeof crypto !== "undefined" && typeof crypto.randomUUID === "function") {
    return crypto.randomUUID();
  }
  return `req-${Date.now()}-${Math.random().toString(36).slice(2, 9)}`;
}

function nextThemeMode(current: ThemeMode): ThemeMode {
  if (current === "system") return "light";
  if (current === "light") return "dark";
  return "system";
}

function themeLabel(theme: ThemeMode): string {
  switch (theme) {
    case "system":
      return "主题：跟随系统（点击切换）";
    case "light":
      return "主题：浅色（点击切换）";
    case "dark":
      return "主题：深色（点击切换）";
  }
}

function createIdleCardState(channelId: string, config: AppConfig): ChannelCardState {
  const meta = resolveChannelMeta(channelId, config);
  return {
    channel_id: meta.channelId,
    provider: meta.provider,
    model: meta.model,
    label: meta.label,
    status: "idle",
    text: "",
    ttft_ms: null,
    total_ms: null,
    from_cache: false,
    error: null,
  };
}

function orderChannelsCanonically(ids: string[]): string[] {
  const presetOrder = CHANNEL_PRESETS.map((p) => p.id);
  const unique = ids.filter((id, idx, arr) => id.trim().length > 0 && arr.indexOf(id) === idx);
  return unique.sort((a, b) => {
    const ia = presetOrder.indexOf(a);
    const ib = presetOrder.indexOf(b);
    if (ia !== -1 && ib !== -1) return ia - ib;
    if (ia !== -1) return -1;
    if (ib !== -1) return 1;
    return a.localeCompare(b);
  });
}

function ChannelServiceBadge({ provider }: { provider: ProviderId }) {
  return (
    <span
      aria-hidden="true"
      className="flex h-[18px] w-[18px] shrink-0 items-center justify-center rounded-[5px] border border-[var(--border-hairline)] bg-[var(--bg-card)] text-[var(--ink-secondary)]"
    >
      {provider === "anthropic" ? (
        <MarginaliaIcon size={11} className="text-[var(--accent)]" />
      ) : provider === "gemini" ? (
        <DiamondIcon size={11} />
      ) : provider === "deepseek" ? (
        <DeepSeekIcon size={11} />
      ) : provider === "google_web" ? (
        <GlobeIcon size={11} />
      ) : (
        <PlugIcon size={11} />
      )}
    </span>
  );
}

export function MainPopover({
  config,
  initialView = "main",
  onConfigChange,
  onPreviewTheme,
}: MainPopoverProps) {
  const [view, setView] = useState<PanelView>(initialView);
  const [settingsProviderTab, setSettingsProviderTab] = useState<ProviderId>(
    config.provider
  );
  const [sourceText, setSourceText] = useState("");
  const [channelStates, setChannelStates] = useState<Record<string, ChannelCardState>>({});
  const [historyChannelOrder, setHistoryChannelOrder] = useState<string[] | null>(null);
  const [collapsedChannels, setCollapsedChannels] = useState<Record<string, boolean>>({});
  const [expandedChannels, setExpandedChannels] = useState<Record<string, boolean>>({});
  const [overflowingChannels, setOverflowingChannels] = useState<Record<string, boolean>>({});
  const [copiedChannelId, setCopiedChannelId] = useState<string | null>(null);
  const [globalError, setGlobalError] = useState<string | null>(null);
  const [channelMenuOpen, setChannelMenuOpen] = useState(false);
  const [langMenuOpen, setLangMenuOpen] = useState(false);

  const configRef = useRef(config);
  configRef.current = config;

  const activeChannelReqIdsRef = useRef<Record<string, string>>({});
  const textareaRef = useRef<HTMLTextAreaElement | null>(null);
  const channelMenuRef = useRef<HTMLDivElement | null>(null);
  const langMenuRef = useRef<HTMLDivElement | null>(null);
  const copyTimerRef = useRef<number | null>(null);

  const inTauri = isTauriRuntime();
  const enabledChannels = getEffectiveChannels(config);
  const displayedChannelIds =
    historyChannelOrder && historyChannelOrder.length > 0
      ? historyChannelOrder
      : enabledChannels;

  const channelSummary = formatChannelSummary(enabledChannels, config);
  const channelTooltip = enabledChannels
    .map((id) => resolveChannelMeta(id, config).label)
    .join(" + ");

  const activeLangOption =
    TARGET_LANG_OPTIONS.find((opt) => opt.value === config.target_lang) ??
    TARGET_LANG_OPTIONS[0];

  const isAnyStreaming = displayedChannelIds.some(
    (id) => channelStates[id]?.status === "streaming"
  );
  const hasAnyResult = displayedChannelIds.some((id) => {
    const st = channelStates[id];
    return Boolean(st && (st.text.length > 0 || st.error !== null || st.status === "streaming"));
  });

  // Auto-grow source textarea within compact bounds
  useEffect(() => {
    const el = textareaRef.current;
    if (!el) return;
    el.style.height = "auto";
    const clamped = Math.min(Math.max(el.scrollHeight, 42), 96);
    el.style.height = `${clamped}px`;
  }, [sourceText, view]);

  // Close popovers on outside pointer down
  useEffect(() => {
    if (!channelMenuOpen && !langMenuOpen) return;
    const handlePointerDown = (event: MouseEvent) => {
      const target = event.target as Node;
      if (
        channelMenuOpen &&
        channelMenuRef.current &&
        !channelMenuRef.current.contains(target)
      ) {
        setChannelMenuOpen(false);
      }
      if (
        langMenuOpen &&
        langMenuRef.current &&
        !langMenuRef.current.contains(target)
      ) {
        setLangMenuOpen(false);
      }
    };
    window.addEventListener("mousedown", handlePointerDown);
    return () => window.removeEventListener("mousedown", handlePointerDown);
  }, [channelMenuOpen, langMenuOpen]);

  useEffect(() => {
    return () => {
      if (copyTimerRef.current !== null) {
        window.clearTimeout(copyTimerRef.current);
      }
    };
  }, []);

  const executeTranslation = useCallback(
    async (
      rawText: string,
      overrideCfg?: AppConfig,
      options?: { channels?: string[]; bypassCache?: boolean }
    ) => {
      const text = rawText.trim();
      if (!text) return;

      const cfg = overrideCfg ?? configRef.current;
      const targetChannels =
        options?.channels && options.channels.length > 0
          ? options.channels
          : getEffectiveChannels(cfg);

      setHistoryChannelOrder(null);
      setExpandedChannels({});
      setOverflowingChannels({});
      setGlobalError(null);

      const configuredChannels = targetChannels.filter(
        (id) => resolveChannelMeta(id, cfg).configured
      );

      // Prepare initial per-card states: unconfigured channels stay calmly idle without firing doomed requests
      const batchReqId = createRequestId();
      const nextReqMap: Record<string, string> = {};
      const nextStates: Record<string, ChannelCardState> = {};

      for (const chId of targetChannels) {
        const meta = resolveChannelMeta(chId, cfg);
        if (meta.configured) {
          nextReqMap[meta.channelId] = batchReqId;
          nextStates[meta.channelId] = {
            channel_id: meta.channelId,
            provider: meta.provider,
            model: meta.model,
            label: meta.label,
            status: "streaming",
            text: "",
            ttft_ms: null,
            total_ms: null,
            from_cache: false,
            error: null,
          };
        } else {
          nextStates[meta.channelId] = createIdleCardState(meta.channelId, cfg);
        }
      }

      activeChannelReqIdsRef.current = nextReqMap;
      setChannelStates(nextStates);

      // Expand any collapsed configured channel so incoming stream is visible
      setCollapsedChannels((prev) => {
        const next = { ...prev };
        for (const chId of configuredChannels) {
          if (next[chId]) delete next[chId];
        }
        return next;
      });

      if (configuredChannels.length === 0) {
        return;
      }

      try {
        await startTranslation({
          request_id: batchReqId,
          text,
          target_lang: cfg.target_lang,
          mode: cfg.mode,
          channels: configuredChannels,
          bypass_cache: options?.bypassCache ?? false,
        });
      } catch (err) {
        const msg = formatErrorMessage(err);
        setChannelStates((prev) => {
          const updated = { ...prev };
          for (const chId of configuredChannels) {
            if (activeChannelReqIdsRef.current[chId] === batchReqId && updated[chId]) {
              updated[chId] = {
                ...updated[chId],
                status: "error",
                error: msg,
              };
            }
          }
          return updated;
        });
      }
    },
    []
  );

  const executeSingleChannelRetry = useCallback(
    async (channelId: string, rawText: string, overrideCfg?: AppConfig) => {
      const text = rawText.trim();
      if (!text) return;

      const cfg = overrideCfg ?? configRef.current;
      const meta = resolveChannelMeta(channelId, cfg);
      if (!meta.configured) {
        return;
      }

      const retryReqId = createRequestId();
      activeChannelReqIdsRef.current = {
        ...activeChannelReqIdsRef.current,
        [meta.channelId]: retryReqId,
      };

      setGlobalError(null);
      setCollapsedChannels((prev) => {
        if (!prev[meta.channelId]) return prev;
        const next = { ...prev };
        delete next[meta.channelId];
        return next;
      });

      setChannelStates((prev) => ({
        ...prev,
        [meta.channelId]: {
          channel_id: meta.channelId,
          provider: meta.provider,
          model: meta.model,
          label: meta.label,
          status: "streaming",
          text: "",
          ttft_ms: null,
          total_ms: null,
          from_cache: false,
          error: null,
        },
      }));

      try {
        await retryChannel({
          request_id: retryReqId,
          channel_id: meta.channelId,
          text,
          target_lang: cfg.target_lang,
          mode: cfg.mode,
        });
      } catch (err) {
        if (activeChannelReqIdsRef.current[meta.channelId] === retryReqId) {
          const msg = formatErrorMessage(err);
          setChannelStates((prev) => {
            const existing = prev[meta.channelId] ?? createIdleCardState(meta.channelId, cfg);
            return {
              ...prev,
              [meta.channelId]: {
                ...existing,
                status: "error",
                error: msg,
              },
            };
          });
        }
      }
    },
    []
  );

  const handleStopAll = useCallback(async () => {
    activeChannelReqIdsRef.current = {};
    setChannelStates((prev) => {
      const next: Record<string, ChannelCardState> = {};
      for (const [id, card] of Object.entries(prev)) {
        if (card.status === "streaming") {
          next[id] = {
            ...card,
            status: card.text.trim().length > 0 ? "done" : "idle",
          };
        } else {
          next[id] = card;
        }
      }
      return next;
    });
    try {
      await cancelTranslation();
    } catch {
      // Ignore cancel race if backend already finished
    }
  }, []);

  // Subscribe to Tauri streaming & window events
  useEffect(() => {
    let active = true;
    const unlisteners: Array<() => void> = [];

    const setup = async () => {
      const fns = await Promise.all([
        onSelection((payload) => {
          if (!active) return;
          setView("main");
          setChannelMenuOpen(false);
          setLangMenuOpen(false);
          setHistoryChannelOrder(null);
          setSourceText(payload.text);
          if (payload.auto_translate && payload.text.trim().length > 0) {
            void executeTranslation(payload.text);
          } else {
            setGlobalError(null);
          }
          requestAnimationFrame(() => {
            textareaRef.current?.focus();
          });
        }),
        onChunk((payload) => {
          if (!active) return;
          if (activeChannelReqIdsRef.current[payload.channel_id] !== payload.request_id) {
            return;
          }
          setChannelStates((prev) => {
            const base =
              prev[payload.channel_id] ??
              createIdleCardState(payload.channel_id, configRef.current);
            return {
              ...prev,
              [payload.channel_id]: {
                ...base,
                provider: normalizeProviderId(payload.provider),
                model: payload.model || base.model,
                status: "streaming",
                text: base.text + payload.delta,
                ttft_ms:
                  payload.ttft_ms != null
                    ? (base.ttft_ms ?? payload.ttft_ms)
                    : base.ttft_ms,
                error: null,
              },
            };
          });
        }),
        onDone((payload) => {
          if (!active) return;
          if (activeChannelReqIdsRef.current[payload.channel_id] !== payload.request_id) {
            return;
          }
          setChannelStates((prev) => {
            const base =
              prev[payload.channel_id] ??
              createIdleCardState(payload.channel_id, configRef.current);
            return {
              ...prev,
              [payload.channel_id]: {
                ...base,
                provider: normalizeProviderId(payload.provider),
                model: payload.model || base.model,
                label: payload.label || base.label,
                status: "done",
                text: payload.full_text,
                ttft_ms: payload.ttft_ms ?? base.ttft_ms,
                total_ms: payload.total_ms,
                from_cache: Boolean(payload.from_cache),
                error: null,
              },
            };
          });
        }),
        onError((payload) => {
          if (!active) return;
          if (activeChannelReqIdsRef.current[payload.channel_id] !== payload.request_id) {
            return;
          }
          setChannelStates((prev) => {
            const base =
              prev[payload.channel_id] ??
              createIdleCardState(payload.channel_id, configRef.current);
            return {
              ...prev,
              [payload.channel_id]: {
                ...base,
                provider: normalizeProviderId(payload.provider),
                model: payload.model || base.model,
                status: "error",
                error: payload.message,
              },
            };
          });
        }),
        onOpenSettings(() => {
          if (!active) return;
          setSettingsProviderTab(configRef.current.provider);
          setChannelMenuOpen(false);
          setLangMenuOpen(false);
          setView("settings");
        }),
      ]);

      if (!active) {
        for (const fn of fns) fn();
      } else {
        unlisteners.push(...fns);
      }
    };

    void setup();
    return () => {
      active = false;
      for (const fn of unlisteners) fn();
    };
  }, [executeTranslation]);

  // Global Escape handling on main view
  useEffect(() => {
    if (view !== "main") return;
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key !== "Escape") return;
      event.preventDefault();
      if (channelMenuOpen || langMenuOpen) {
        setChannelMenuOpen(false);
        setLangMenuOpen(false);
        return;
      }
      if (isAnyStreaming) {
        void handleStopAll();
        return;
      }
      void hideMainWindow();
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [view, channelMenuOpen, langMenuOpen, isAnyStreaming, handleStopAll]);

  const persistPatch = async (patch: Partial<AppConfig>): Promise<AppConfig> => {
    const optimistic: AppConfig = { ...configRef.current, ...patch };
    onConfigChange(optimistic);
    try {
      const saved = await saveConfig(optimistic);
      onConfigChange(saved);
      return saved;
    } catch (err) {
      setGlobalError(`保存配置失败：${formatErrorMessage(err)}`);
      return optimistic;
    }
  };

  const handleToggleChannel = async (preset: ChannelPreset) => {
    const current = getEffectiveChannels(configRef.current);
    const exists = current.includes(preset.id);

    if (exists && current.length <= 1) {
      return;
    }

    const nextChannels = exists
      ? current.filter((id) => id !== preset.id)
      : orderChannelsCanonically([...current, preset.id]);

    setHistoryChannelOrder(null);
    const patch: Partial<AppConfig> = { enabled_channels: nextChannels };
    const firstMeta = resolveChannelMeta(nextChannels[0], configRef.current);
    if (firstMeta.provider !== "google_web") {
      patch.provider = firstMeta.provider;
    }

    const nextCfg = await persistPatch(patch);

    // If newly added while source text is present, translate just that channel seamlessly
    if (!exists && sourceText.trim().length > 0) {
      const addedMeta = resolveChannelMeta(preset.id, nextCfg);
      if (addedMeta.configured) {
        void executeSingleChannelRetry(preset.id, sourceText, nextCfg);
      }
    }
  };

  const handleUseOnlyChannel = async (preset: ChannelPreset) => {
    setChannelMenuOpen(false);
    setHistoryChannelOrder(null);

    const patch: Partial<AppConfig> = {
      enabled_channels: [preset.id],
      provider: preset.provider,
    };
    if (preset.provider === "anthropic" && preset.model) {
      patch.anthropic_model = preset.model;
    } else if (preset.provider === "gemini" && preset.model) {
      patch.gemini_model = preset.model;
    } else if (preset.provider === "deepseek" && preset.model) {
      patch.deepseek_model = preset.model;
    }

    const nextCfg = await persistPatch(patch);

    if (sourceText.trim().length > 0) {
      const existing = channelStates[preset.id];
      const alreadyReady =
        existing &&
        (existing.status === "done" || existing.status === "history") &&
        existing.text.trim().length > 0;
      if (!alreadyReady) {
        void executeTranslation(sourceText, nextCfg, { channels: [preset.id] });
      }
    }
  };

  const handleTogglePin = async () => {
    const nextPinned = !config.always_on_top;
    try {
      await setAlwaysOnTop(nextPinned);
      onConfigChange({ ...configRef.current, always_on_top: nextPinned });
    } catch (err) {
      setGlobalError(formatErrorMessage(err));
    }
  };

  const handleCycleTheme = async () => {
    const nextTheme = nextThemeMode(config.theme);
    onPreviewTheme(nextTheme);
    await persistPatch({ theme: nextTheme });
  };

  const handleSelectLang = async (lang: TargetLang) => {
    setLangMenuOpen(false);
    if (lang === config.target_lang) return;
    const nextCfg = await persistPatch({ target_lang: lang });
    if (sourceText.trim().length > 0) {
      void executeTranslation(sourceText, nextCfg);
    }
  };

  const handleSelectMode = async (mode: TranslateMode) => {
    if (mode === config.mode) return;
    const nextCfg = await persistPatch({ mode });
    if (sourceText.trim().length > 0) {
      void executeTranslation(sourceText, nextCfg);
    }
  };

  const handleClear = () => {
    if (isAnyStreaming) {
      void handleStopAll();
    }
    activeChannelReqIdsRef.current = {};
    setSourceText("");
    setChannelStates({});
    setHistoryChannelOrder(null);
    setExpandedChannels({});
    setOverflowingChannels({});
    setGlobalError(null);
    requestAnimationFrame(() => textareaRef.current?.focus());
  };

  const handleToggleExpand = (channelId: string) => {
    setExpandedChannels((prev) => ({
      ...prev,
      [channelId]: !prev[channelId],
    }));
  };

  const handleCardOverflowChange = useCallback(
    (channelId: string, overflowing: boolean) => {
      setOverflowingChannels((prev) => {
        if (Boolean(prev[channelId]) === overflowing) return prev;
        return { ...prev, [channelId]: overflowing };
      });
    },
    []
  );

  const handleCopyChannel = async (channelId: string, text: string) => {
    if (!text) return;
    try {
      await navigator.clipboard.writeText(text);
      setCopiedChannelId(channelId);
      if (copyTimerRef.current !== null) {
        window.clearTimeout(copyTimerRef.current);
      }
      copyTimerRef.current = window.setTimeout(() => {
        setCopiedChannelId((prev) => (prev === channelId ? null : prev));
        copyTimerRef.current = null;
      }, 1200);
    } catch (err) {
      setGlobalError(`复制失败：${formatErrorMessage(err)}`);
    }
  };

  const handleToggleCollapse = (channelId: string) => {
    setCollapsedChannels((prev) => ({
      ...prev,
      [channelId]: !prev[channelId],
    }));
  };

  const handleSelectHistoryRecord = (record: HistoryRecord) => {
    if (isAnyStreaming) {
      void handleStopAll();
    }
    activeChannelReqIdsRef.current = {};
    setGlobalError(null);
    setSourceText(record.source_text);

    const restoredStates: Record<string, ChannelCardState> = {};
    const order: string[] = [];

    for (const entry of record.channels) {
      const provider = normalizeProviderId(entry.provider);
      restoredStates[entry.channel_id] = {
        channel_id: entry.channel_id,
        provider,
        model: entry.model,
        label: entry.label || resolveChannelMeta(entry.channel_id, configRef.current).label,
        status: "history",
        text: entry.translated_text,
        ttft_ms: entry.ttft_ms ?? null,
        total_ms: entry.total_ms,
        from_cache: false,
        error: null,
      };
      order.push(entry.channel_id);
    }

    setChannelStates(restoredStates);
    setHistoryChannelOrder(order.length > 0 ? order : null);
    setCollapsedChannels({});
    setExpandedChannels({});
    setOverflowingChannels({});
    setView("main");
  };

  const openSettings = (providerTab: ProviderId = config.provider) => {
    setChannelMenuOpen(false);
    setLangMenuOpen(false);
    setSettingsProviderTab(providerTab);
    setView("settings");
  };

  const openHistory = () => {
    setChannelMenuOpen(false);
    setLangMenuOpen(false);
    setView("history");
  };

  const renderCardStatusBadge = (
    card: ChannelCardState,
    configured: boolean
  ) => {
    if (card.status === "streaming") {
      return (
        <span className="gloss-tabular inline-flex items-center gap-1.5 font-mono text-[10.5px] text-[var(--accent)]">
          <span
            aria-hidden="true"
            className="gloss-pulse-dot h-1.5 w-1.5 rounded-full bg-[var(--accent)]"
          />
          <span>{card.ttft_ms != null ? `TTFT ${card.ttft_ms}ms` : "生成中"}</span>
        </span>
      );
    }
    if (card.status === "error") {
      return (
        <span className="rounded-[4px] bg-[var(--danger-soft)] px-1.5 py-[0.5px] font-mono text-[10.5px] font-medium text-[var(--danger)]">
          失败
        </span>
      );
    }
    if (card.status === "history") {
      return (
        <span className="rounded-[4px] bg-[var(--bg-card)] px-1.5 py-[0.5px] font-mono text-[10.5px] text-[var(--ink-secondary)]">
          历史记录
        </span>
      );
    }
    if (card.status === "done") {
      if (card.from_cache) {
        return (
          <span className="gloss-tabular rounded-[4px] bg-[var(--success-soft)] px-1.5 py-[0.5px] font-mono text-[10.5px] font-medium text-[var(--success)]">
            缓存 · 0ms
          </span>
        );
      }
      const total = card.total_ms ?? 0;
      const metrics =
        card.ttft_ms != null
          ? `TTFT ${card.ttft_ms}ms · ${total}ms`
          : `${total}ms`;
      return (
        <span className="gloss-tabular font-mono text-[10.5px] text-[var(--ink-secondary)]">
          {metrics}
        </span>
      );
    }
    if (!configured) {
      return (
        <span className="rounded-[4px] bg-[var(--bg-card)] px-1.5 py-[0.5px] text-[10.5px] text-[var(--ink-tertiary)]">
          未配密钥
        </span>
      );
    }
    if (!inTauri) {
      return (
        <span className="font-mono text-[10.5px] text-[var(--ink-tertiary)]">
          预览模式
        </span>
      );
    }
    return (
      <span className="font-mono text-[10.5px] text-[var(--ink-tertiary)]">
        就绪
      </span>
    );
  };

  const isSingleCard = displayedChannelIds.length === 1;

  return (
    <div className="gloss-card flex h-full w-full flex-col overflow-hidden rounded-[15px] text-[var(--ink-primary)]">
      {view === "settings" ? (
        <SettingsView
          config={config}
          initialProviderTab={settingsProviderTab}
          onConfigSaved={(saved) => {
            onConfigChange(saved);
            onPreviewTheme(saved.theme);
          }}
          onPreviewTheme={onPreviewTheme}
          onBack={() => setView("main")}
        />
      ) : view === "history" ? (
        <HistoryView
          historyEnabled={config.history_enabled}
          onSelectRecord={handleSelectHistoryRecord}
          onBack={() => setView("main")}
        />
      ) : (
        <>
          {/* 38px Draggable Title Bar */}
          <header
            data-tauri-drag-region
            className="flex h-[38px] shrink-0 items-center justify-between gap-1.5 border-b border-[var(--border-hairline)] px-2.5 select-none"
          >
            <div className="flex min-w-0 items-center gap-2">
              <div
                data-tauri-drag-region
                className="flex shrink-0 items-center gap-1.5 pl-0.5"
              >
                <MarginaliaIcon
                  size={15}
                  className="pointer-events-none text-[var(--accent)]"
                />
                <span className="pointer-events-none text-[13px] font-semibold tracking-[-0.015em] text-[var(--ink-primary)]">
                  Gloss
                </span>
              </div>

              <span
                aria-hidden="true"
                className="h-3.5 w-px shrink-0 bg-[var(--border-hairline)]"
              />

              {/* Multi-Channel Selector Pill */}
              <div ref={channelMenuRef} className="relative min-w-0">
                <button
                  type="button"
                  aria-haspopup="menu"
                  aria-expanded={channelMenuOpen}
                  onClick={() => {
                    setChannelMenuOpen((open) => !open);
                    setLangMenuOpen(false);
                  }}
                  title={`当前启用渠道：${channelTooltip}`}
                  className="gloss-transition gloss-focus inline-flex h-[24px] max-w-[168px] cursor-pointer items-center gap-1 rounded-[7px] border border-[var(--border-hairline)] bg-[var(--bg-well)] px-2 text-[11.5px] font-medium text-[var(--ink-primary)] hover:border-[var(--border-strong)] hover:bg-[var(--bg-hover)]"
                >
                  <span className="truncate">{channelSummary}</span>
                  <ChevronDownIcon
                    size={12}
                    className={`gloss-transition shrink-0 text-[var(--ink-secondary)] ${
                      channelMenuOpen ? "rotate-180" : ""
                    }`}
                  />
                </button>

                {channelMenuOpen && (
                  <div
                    role="menu"
                    aria-label="勾选对比翻译渠道"
                    className="gloss-popover-menu gloss-menu-enter gloss-scroll absolute left-0 top-[30px] z-30 max-h-[436px] w-[264px] overflow-y-auto rounded-[11px] p-1.5"
                  >
                    <div className="flex items-center justify-between px-2 pt-0.5 pb-1.5 text-[10.5px] text-[var(--ink-tertiary)]">
                      <span>多渠道并行对比（至少选 1 项）</span>
                      <span className="font-mono">
                        {enabledChannels.length}/{CHANNEL_PRESETS.length}
                      </span>
                    </div>

                    <div className="space-y-0.5">
                      {CHANNEL_PRESETS.map((preset) => {
                        const checked = enabledChannels.includes(preset.id);
                        const isSoleEnabled = checked && enabledChannels.length === 1;
                        const hasKey = isProviderConfigured(config, preset.provider);
                        const resolvedModel =
                          preset.model ?? getActiveModelId(config, preset.provider);

                        return (
                          <div
                            key={preset.id}
                            className={`gloss-transition group flex items-center justify-between gap-1.5 rounded-[8px] px-2 py-1.5 ${
                              checked
                                ? "bg-[var(--accent-soft)]/70"
                                : "hover:bg-[var(--bg-hover)]"
                            }`}
                          >
                            <button
                              type="button"
                              role="menuitemcheckbox"
                              aria-checked={checked}
                              disabled={isSoleEnabled}
                              onClick={() => void handleToggleChannel(preset)}
                              className={`gloss-focus flex min-w-0 flex-1 items-center gap-2 text-left ${
                                isSoleEnabled ? "cursor-default" : "cursor-pointer"
                              }`}
                            >
                              <span
                                aria-hidden="true"
                                className={`gloss-transition flex h-[15px] w-[15px] shrink-0 items-center justify-center rounded-[4px] border ${
                                  checked
                                    ? "border-[var(--accent)] bg-[var(--accent)] text-[var(--accent-ink)]"
                                    : "border-[var(--border-strong)] bg-[var(--bg-card)] text-transparent"
                                }`}
                              >
                                <CheckIcon size={10} strokeWidth={2.3} />
                              </span>

                              <div className="min-w-0 flex-1">
                                <div className="flex items-center gap-1.5">
                                  <span
                                    className={`truncate text-[12.5px] font-medium ${
                                      checked
                                        ? "text-[var(--ink-primary)]"
                                        : "text-[var(--ink-primary)]/90"
                                    }`}
                                  >
                                    {preset.label}
                                  </span>
                                  {!hasKey && (
                                    <span className="shrink-0 rounded-[4px] bg-[var(--bg-card)] px-1 py-[0.5px] text-[10px] text-[var(--ink-tertiary)]">
                                      未配密钥
                                    </span>
                                  )}
                                </div>
                                <div className="truncate font-mono text-[10.5px] text-[var(--ink-secondary)]">
                                  {preset.provider === "google_web"
                                    ? preset.subtitle
                                    : resolvedModel}
                                </div>
                              </div>
                            </button>

                            <button
                              type="button"
                              onClick={(e) => {
                                e.stopPropagation();
                                void handleUseOnlyChannel(preset);
                              }}
                              title={`仅使用 ${preset.label}`}
                              className="gloss-transition gloss-focus shrink-0 cursor-pointer rounded-[5px] border border-transparent px-1.5 py-0.5 text-[10.5px] font-medium text-[var(--ink-secondary)] opacity-75 hover:border-[var(--border-hairline)] hover:bg-[var(--bg-card)] hover:text-[var(--ink-primary)] hover:opacity-100"
                            >
                              仅用
                            </button>
                          </div>
                        );
                      })}
                    </div>
                  </div>
                )}
              </div>
            </div>

            {/* Draggable Spacer */}
            <div data-tauri-drag-region className="h-full flex-1" />

            {/* Right Window Action Controls */}
            <div className="flex shrink-0 items-center gap-0.5">
              <button
                type="button"
                onClick={openHistory}
                aria-label="翻译历史"
                title="翻译历史"
                className="gloss-transition gloss-focus flex h-[26px] w-[26px] cursor-pointer items-center justify-center rounded-[7px] text-[var(--ink-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--ink-primary)]"
              >
                <HistoryIcon size={14} />
              </button>

              <button
                type="button"
                onClick={() => void handleTogglePin()}
                aria-pressed={config.always_on_top}
                aria-label={config.always_on_top ? "取消置顶" : "窗口置顶"}
                title={config.always_on_top ? "已置顶（点击取消）" : "窗口置顶"}
                className={`gloss-transition gloss-focus flex h-[26px] w-[26px] cursor-pointer items-center justify-center rounded-[7px] ${
                  config.always_on_top
                    ? "bg-[var(--accent-soft)] text-[var(--accent)]"
                    : "text-[var(--ink-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--ink-primary)]"
                }`}
              >
                <PinIcon size={14} pinned={config.always_on_top} />
              </button>

              <button
                type="button"
                onClick={() => void handleCycleTheme()}
                aria-label={themeLabel(config.theme)}
                title={themeLabel(config.theme)}
                className="gloss-transition gloss-focus flex h-[26px] w-[26px] cursor-pointer items-center justify-center rounded-[7px] text-[var(--ink-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--ink-primary)]"
              >
                {config.theme === "light" ? (
                  <SunIcon size={14} />
                ) : config.theme === "dark" ? (
                  <MoonIcon size={14} />
                ) : (
                  <MonitorIcon size={14} />
                )}
              </button>

              <button
                type="button"
                onClick={() => openSettings(config.provider)}
                aria-label="打开设置"
                title="设置"
                className="gloss-transition gloss-focus flex h-[26px] w-[26px] cursor-pointer items-center justify-center rounded-[7px] text-[var(--ink-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--ink-primary)]"
              >
                <SettingsIcon size={14} />
              </button>

              <button
                type="button"
                onClick={() => void hideMainWindow()}
                aria-label="隐藏窗口"
                title="隐藏（Esc）"
                className="gloss-transition gloss-focus flex h-[26px] w-[26px] cursor-pointer items-center justify-center rounded-[7px] text-[var(--ink-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--ink-primary)]"
              >
                <CloseIcon size={14} />
              </button>
            </div>
          </header>

          {/* Compact Source Input Well */}
          <div className="shrink-0 px-3 pt-2.5 pb-2">
            <div className="gloss-transition rounded-[11px] border border-[var(--border-hairline)] bg-[var(--bg-well)] focus-within:border-[var(--border-strong)]">
              <textarea
                ref={textareaRef}
                rows={1}
                value={sourceText}
                onChange={(e) => setSourceText(e.target.value)}
                onKeyDown={(e) => {
                  if (
                    e.key === "Enter" &&
                    !e.shiftKey &&
                    !e.nativeEvent.isComposing
                  ) {
                    e.preventDefault();
                    void executeTranslation(sourceText);
                  }
                }}
                placeholder="输入或粘贴文本，Enter 翻译，Shift+Enter 换行…"
                spellCheck={false}
                className="gloss-scroll block w-full resize-none bg-transparent px-3 pt-2 pb-1.5 text-[13.5px] leading-[1.6] text-[var(--ink-primary)]/90 placeholder:text-[var(--ink-tertiary)] focus:outline-none"
                style={{ minHeight: "42px", maxHeight: "96px" }}
              />

              {/* Inline Language Pill + Mode Pill + Actions */}
              <div className="flex items-center justify-between gap-2 px-2 pb-1.5 pt-0.5">
                <div className="flex items-center gap-1.5">
                  {/* Language Dropdown Pill */}
                  <div ref={langMenuRef} className="relative">
                    <button
                      type="button"
                      aria-haspopup="listbox"
                      aria-expanded={langMenuOpen}
                      onClick={() => {
                        setLangMenuOpen((open) => !open);
                        setChannelMenuOpen(false);
                      }}
                      title="目标语言"
                      className="gloss-transition gloss-focus inline-flex h-[24px] cursor-pointer items-center gap-1 rounded-[6px] border border-[var(--border-hairline)] bg-[var(--bg-card)] px-2 text-[11.5px] font-medium text-[var(--ink-secondary)] hover:border-[var(--border-strong)] hover:text-[var(--ink-primary)]"
                    >
                      <span>{activeLangOption.short}</span>
                      <ChevronDownIcon
                        size={11}
                        className={`gloss-transition ${
                          langMenuOpen ? "rotate-180" : ""
                        }`}
                      />
                    </button>

                    {langMenuOpen && (
                      <div
                        role="listbox"
                        aria-label="选择目标语言"
                        className="gloss-popover-menu gloss-menu-enter absolute left-0 top-[29px] z-30 w-[124px] rounded-[10px] p-1"
                      >
                        {TARGET_LANG_OPTIONS.map((opt) => {
                          const selected = opt.value === config.target_lang;
                          return (
                            <button
                              key={opt.value}
                              type="button"
                              role="option"
                              aria-selected={selected}
                              onClick={() => void handleSelectLang(opt.value)}
                              className={`gloss-transition gloss-focus flex w-full cursor-pointer items-center justify-between rounded-[7px] px-2 py-1 text-[12px] ${
                                selected
                                  ? "bg-[var(--accent-soft)] font-medium text-[var(--accent)]"
                                  : "text-[var(--ink-primary)] hover:bg-[var(--bg-hover)]"
                              }`}
                            >
                              <span>{opt.label}</span>
                              {selected && <CheckIcon size={12} />}
                            </button>
                          );
                        })}
                      </div>
                    )}
                  </div>

                  {/* Mode Micro-Segmented Pill */}
                  <div
                    role="group"
                    aria-label="处理模式"
                    className="inline-flex h-[24px] items-center rounded-[6px] border border-[var(--border-hairline)] bg-[var(--bg-card)] p-[2px]"
                  >
                    {MODE_OPTIONS.map((opt) => {
                      const active = config.mode === opt.value;
                      return (
                        <button
                          key={opt.value}
                          type="button"
                          aria-pressed={active}
                          onClick={() => void handleSelectMode(opt.value)}
                          className={`gloss-transition gloss-focus h-full cursor-pointer rounded-[4px] px-2 text-[11.5px] font-medium ${
                            active
                              ? "bg-[var(--accent-soft)] text-[var(--accent)]"
                              : "text-[var(--ink-secondary)] hover:text-[var(--ink-primary)]"
                          }`}
                        >
                          {opt.label}
                        </button>
                      );
                    })}
                  </div>
                </div>

                {/* Clear + Translate Trigger */}
                <div className="flex items-center gap-1">
                  {(sourceText.length > 0 || hasAnyResult || globalError) && (
                    <button
                      type="button"
                      onClick={handleClear}
                      aria-label="清空"
                      title="清空"
                      className="gloss-transition gloss-focus inline-flex h-[24px] cursor-pointer items-center rounded-[6px] px-1.5 text-[11.5px] text-[var(--ink-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--ink-primary)]"
                    >
                      清空
                    </button>
                  )}

                  <button
                    type="button"
                    disabled={sourceText.trim().length === 0 || isAnyStreaming}
                    onClick={() => void executeTranslation(sourceText)}
                    aria-label="立即翻译"
                    title="翻译（Enter）"
                    className="gloss-transition gloss-focus inline-flex h-[24px] cursor-pointer items-center gap-1 rounded-[6px] bg-[var(--accent)] px-2 text-[11.5px] font-medium text-[var(--accent-ink)] hover:bg-[var(--accent-hover)] disabled:cursor-not-allowed disabled:bg-[var(--bg-hover)] disabled:text-[var(--ink-tertiary)]"
                  >
                    <ReturnIcon size={12} />
                  </button>
                </div>
              </div>
            </div>
          </div>

          {/* Multi-Channel Comparison Stack */}
          <main className="gloss-scroll flex min-h-0 flex-1 flex-col overflow-y-auto px-3 pb-2.5">
            {globalError && (
              <div
                role="alert"
                className="mb-2 flex shrink-0 items-start justify-between gap-2 rounded-[10px] border border-[var(--danger-border)] bg-[var(--danger-soft)] px-3 py-2 text-[12px] text-[var(--danger)]"
              >
                <div className="flex min-w-0 items-start gap-1.5">
                  <AlertCircleIcon size={14} className="mt-0.5 shrink-0" />
                  <span className="break-words font-mono text-[11.5px]">
                    {globalError}
                  </span>
                </div>
                <button
                  type="button"
                  onClick={() => setGlobalError(null)}
                  aria-label="关闭提示"
                  className="shrink-0 cursor-pointer rounded-[4px] p-0.5 hover:bg-[var(--danger-soft)]"
                >
                  <CloseIcon size={12} />
                </button>
              </div>
            )}

            <div
              className={
                isSingleCard ? "flex min-h-0 flex-1 flex-col" : "space-y-2.5"
              }
            >
              {displayedChannelIds.map((channelId) => {
                const meta = resolveChannelMeta(channelId, config);
                const card =
                  channelStates[channelId] ?? createIdleCardState(channelId, config);
                const configured = meta.configured;
                const isCollapsed = Boolean(collapsedChannels[channelId]);
                const isExpanded = Boolean(expandedChannels[channelId]);
                const isOverflowing = Boolean(overflowingChannels[channelId]);
                const isCopied = copiedChannelId === channelId;
                const isCardStreaming = card.status === "streaming";
                const hasResultContent = isCardStreaming || card.text.length > 0;
                const showExpandToggle =
                  !isSingleCard && !isCollapsed && hasResultContent && (isOverflowing || isExpanded);

                return (
                  <section
                    key={channelId}
                    aria-label={`${card.label} 译文卡片`}
                    className={`flex flex-col overflow-hidden rounded-[11px] border border-[var(--border-hairline)] bg-[var(--bg-card)] ${
                      isSingleCard && !isCollapsed ? "min-h-0 flex-1" : ""
                    }`}
                  >
                    {/* 32px Card Header */}
                    <div
                      className={`flex h-[32px] shrink-0 items-center justify-between gap-2 bg-[var(--bg-well)]/55 px-2.5 select-none ${
                        isCollapsed
                          ? ""
                          : "border-b border-[var(--border-hairline)]"
                      }`}
                    >
                      <div className="flex min-w-0 items-center gap-1.5">
                        <ChannelServiceBadge provider={card.provider} />
                        <span
                          title={card.model}
                          className="truncate text-[12px] font-semibold text-[var(--ink-primary)]"
                        >
                          {card.label}
                        </span>
                        <div className="min-w-0 truncate">
                          {renderCardStatusBadge(card, configured)}
                        </div>
                      </div>

                      <div className="flex shrink-0 items-center gap-0.5">
                        {card.text.length > 0 && (
                          <button
                            type="button"
                            onClick={() => void handleCopyChannel(channelId, card.text)}
                            aria-label={`复制 ${card.label} 译文`}
                            title={isCopied ? "已复制" : "复制"}
                            className={`gloss-transition gloss-focus flex h-[22px] items-center justify-center gap-1 rounded-[5px] px-1.5 text-[11px] font-medium cursor-pointer ${
                              isCopied
                                ? "bg-[var(--success-soft)] text-[var(--success)]"
                                : "text-[var(--ink-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--ink-primary)]"
                            }`}
                          >
                            {isCopied ? (
                              <CheckIcon size={12} />
                            ) : (
                              <CopyIcon size={12} />
                            )}
                            {isCopied && <span>已复制</span>}
                          </button>
                        )}

                        {sourceText.trim().length > 0 && configured && (
                          <button
                            type="button"
                            disabled={isCardStreaming}
                            onClick={() =>
                              void executeSingleChannelRetry(channelId, sourceText)
                            }
                            aria-label={`重试 ${card.label}`}
                            title="跳过缓存重新翻译此渠道"
                            className="gloss-transition gloss-focus flex h-[22px] w-[22px] cursor-pointer items-center justify-center rounded-[5px] text-[var(--ink-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--ink-primary)] disabled:cursor-not-allowed disabled:opacity-40"
                          >
                            <RefreshIcon size={12} />
                          </button>
                        )}

                        {showExpandToggle && (
                          <button
                            type="button"
                            onClick={() => handleToggleExpand(channelId)}
                            aria-pressed={isExpanded}
                            aria-label={
                              isExpanded
                                ? `恢复 ${card.label} 限高滚动`
                                : `展开 ${card.label} 完整译文`
                            }
                            title={isExpanded ? "恢复限高滚动" : "展开完整译文"}
                            className={`gloss-transition gloss-focus flex h-[22px] w-[22px] cursor-pointer items-center justify-center rounded-[5px] ${
                              isExpanded
                                ? "bg-[var(--accent-soft)] text-[var(--accent)]"
                                : "text-[var(--ink-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--ink-primary)]"
                            }`}
                          >
                            {isExpanded ? (
                              <CompressHeightIcon size={12.5} />
                            ) : (
                              <ExpandHeightIcon size={12.5} />
                            )}
                          </button>
                        )}

                        <button
                          type="button"
                          onClick={() => handleToggleCollapse(channelId)}
                          aria-expanded={!isCollapsed}
                          aria-label={isCollapsed ? `展开 ${card.label}` : `折叠 ${card.label}`}
                          title={isCollapsed ? "展开" : "折叠"}
                          className="gloss-transition gloss-focus flex h-[22px] w-[22px] cursor-pointer items-center justify-center rounded-[5px] text-[var(--ink-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--ink-primary)]"
                        >
                          <ChevronDownIcon
                            size={12.5}
                            className={`gloss-transition ${
                              isCollapsed ? "-rotate-90" : ""
                            }`}
                          />
                        </button>
                      </div>
                    </div>

                    {/* Card Body */}
                    {!isCollapsed &&
                      (card.status === "error" && card.error ? (
                        <div className="px-3 py-2.5">
                          <div
                            role="alert"
                            className="space-y-2 rounded-[8px] border border-[var(--danger-border)] bg-[var(--danger-soft)] p-2.5 text-[var(--danger)]"
                          >
                            <div className="flex items-start gap-2">
                              <AlertCircleIcon
                                size={14}
                                className="mt-0.5 shrink-0"
                              />
                              <p className="m-0 min-w-0 flex-1 break-words text-[12px] leading-[1.55] select-text">
                                {card.error}
                              </p>
                            </div>
                            <div className="flex items-center gap-2 pl-5">
                              {sourceText.trim().length > 0 && (
                                <button
                                  type="button"
                                  onClick={() =>
                                    void executeSingleChannelRetry(
                                      channelId,
                                      sourceText
                                    )
                                  }
                                  className="gloss-transition gloss-focus inline-flex h-6 cursor-pointer items-center gap-1 rounded-[6px] border border-[var(--danger-border)] bg-[var(--bg-card)] px-2 text-[11.5px] font-medium text-[var(--ink-primary)] hover:bg-[var(--bg-hover)]"
                                >
                                  <RefreshIcon size={11} />
                                  <span>重试</span>
                                </button>
                              )}
                              {card.provider !== "google_web" && (
                                <button
                                  type="button"
                                  onClick={() => openSettings(card.provider)}
                                  className="gloss-transition gloss-focus inline-flex h-6 cursor-pointer items-center rounded-[6px] px-1.5 text-[11.5px] font-medium text-[var(--danger)] hover:bg-[var(--danger-soft)]"
                                >
                                  检查设置
                                </button>
                              )}
                            </div>
                          </div>
                        </div>
                      ) : !configured &&
                        card.status === "idle" &&
                        card.text.length === 0 ? (
                        <div className={isSingleCard ? "flex flex-1 flex-col px-3.5 py-3" : "px-3.5 py-2.5"}>
                          {isSingleCard ? (
                            <div className="flex flex-1 flex-col items-start justify-center py-2">
                              <div className="mb-2 flex h-7 w-7 items-center justify-center rounded-[8px] border border-[var(--border-hairline)] bg-[var(--bg-well)] text-[var(--accent)]">
                                <KeyIcon size={14} />
                              </div>
                              <div className="text-[13px] font-semibold text-[var(--ink-primary)]">
                                尚未配置 {PROVIDER_LABELS[card.provider]} API Key
                              </div>
                              <p className="mt-1 mb-2.5 text-[12px] leading-[1.55] text-[var(--ink-secondary)]">
                                填入本机 API 密钥后即可启用实时流式翻译，密钥仅存储在你的电脑上。
                              </p>
                              <button
                                type="button"
                                onClick={() => openSettings(card.provider)}
                                className="gloss-transition gloss-focus inline-flex h-7 cursor-pointer items-center gap-1.5 rounded-[7px] bg-[var(--accent)] px-2.5 text-[12px] font-medium text-[var(--accent-ink)] hover:bg-[var(--accent-hover)]"
                              >
                                <SettingsIcon size={12.5} />
                                <span>前往设置填写密钥</span>
                              </button>
                            </div>
                          ) : (
                            <div className="flex items-center justify-between gap-2.5 py-0.5">
                              <div className="flex min-w-0 items-center gap-2 text-[12px] text-[var(--ink-secondary)]">
                                <KeyIcon
                                  size={13.5}
                                  className="shrink-0 text-[var(--accent)]"
                                />
                                <span className="truncate">
                                  尚未配置 {PROVIDER_LABELS[card.provider]} API Key
                                </span>
                              </div>
                              <button
                                type="button"
                                onClick={() => openSettings(card.provider)}
                                className="gloss-transition gloss-focus shrink-0 cursor-pointer rounded-[6px] border border-[var(--accent-border)] bg-[var(--accent-soft)] px-2 py-0.5 text-[11.5px] font-medium text-[var(--accent)] hover:bg-[var(--accent)] hover:text-[var(--accent-ink)]"
                              >
                                前往设置填写密钥
                              </button>
                            </div>
                          )}
                        </div>
                      ) : hasResultContent ? (
                        <ChannelResultBody
                          channelId={channelId}
                          content={card.text}
                          isStreaming={isCardStreaming}
                          isSingleCard={isSingleCard}
                          isExpanded={isExpanded}
                          maxHeightPx={MULTI_CHANNEL_CARD_MAX_HEIGHT_PX}
                          onOverflowChange={handleCardOverflowChange}
                        />
                      ) : isSingleCard ? (
                        <div className="flex flex-1 flex-col items-start justify-center px-3.5 py-3 text-[12.5px] text-[var(--ink-secondary)]">
                          <div className="space-y-1.5">
                            <div className="flex items-center gap-2">
                              <kbd className="rounded-[5px] border border-[var(--border-hairline)] bg-[var(--bg-well)] px-1.5 py-0.5 font-mono text-[11px] text-[var(--ink-primary)]">
                                {config.hotkey_translate.trim() || "未设置"}
                              </kbd>
                              <span>任意应用内划词即时翻译</span>
                            </div>
                            <div className="flex items-center gap-2">
                              <kbd className="rounded-[5px] border border-[var(--border-hairline)] bg-[var(--bg-well)] px-1.5 py-0.5 font-mono text-[11px] text-[var(--ink-primary)]">
                                {config.hotkey_toggle.trim() || "未设置"}
                              </kbd>
                              <span>随时呼出或收起 Gloss 窗口</span>
                            </div>
                          </div>
                        </div>
                      ) : (
                        <div className="flex items-center justify-between gap-2 px-3.5 py-2.5 text-[12px] text-[var(--ink-secondary)]">
                          <span>
                            {inTauri
                              ? `按 Enter 或 ${config.hotkey_translate.trim() || "划词"} 即时对比译文`
                              : "免密钥可用 · 桌面端自动实时返回译文"}
                          </span>
                        </div>
                      ))}
                  </section>
                );
              })}
            </div>
          </main>

          {/* Bottom Status & Action Bar */}
          <footer className="flex h-[32px] shrink-0 items-center justify-between gap-2 border-t border-[var(--border-hairline)] px-3 select-none">
            <div className="flex min-w-0 items-center gap-1.5 font-mono text-[11px] text-[var(--ink-secondary)]">
              <span className="truncate">
                {historyChannelOrder
                  ? `历史回看 · ${displayedChannelIds.length} 个渠道`
                  : `${displayedChannelIds.length} 个渠道`}
              </span>
              <span aria-hidden="true" className="text-[var(--ink-tertiary)]">
                ·
              </span>
              <span className="truncate text-[var(--ink-tertiary)]">
                {!inTauri
                  ? "浏览器预览"
                  : config.cache_enabled
                    ? "本地缓存开"
                    : "本地缓存关"}
              </span>
            </div>

            <div className="flex shrink-0 items-center gap-1">
              {isAnyStreaming ? (
                <button
                  type="button"
                  onClick={() => void handleStopAll()}
                  className="gloss-transition gloss-focus inline-flex h-[22px] cursor-pointer items-center gap-1 rounded-[6px] border border-[var(--danger-border)] bg-[var(--danger-soft)] px-2 text-[11px] font-medium text-[var(--danger)] hover:opacity-90"
                >
                  <StopIcon size={11} />
                  <span>停止全部</span>
                </button>
              ) : sourceText.trim().length > 0 ? (
                <button
                  type="button"
                  onClick={() =>
                    void executeTranslation(sourceText, undefined, {
                      bypassCache: true,
                    })
                  }
                  title="跳过缓存重新翻译所有已启用渠道"
                  className="gloss-transition gloss-focus inline-flex h-[22px] cursor-pointer items-center gap-1 rounded-[6px] px-2 text-[11px] font-medium text-[var(--ink-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--ink-primary)]"
                >
                  <RefreshIcon size={11.5} />
                  <span>全部重翻</span>
                </button>
              ) : (
                <span className="font-mono text-[10.5px] text-[var(--ink-tertiary)]">
                  {config.hotkey_translate.trim() || "Alt+D"}
                </span>
              )}
            </div>
          </footer>
        </>
      )}
    </div>
  );
}
