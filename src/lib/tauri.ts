import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import {
  DEFAULT_CONFIG,
  DEFAULT_ENABLED_CHANNELS,
  DEFAULT_SELECTION_EXCLUDED_LANGUAGES,
  getEffectiveChannels,
  normalizeExcludedLanguages,
  resolveChannelMeta,
  type AppConfig,
  type ChunkEventPayload,
  type DoneEventPayload,
  type ErrorEventPayload,
  type HistoryRecord,
  type ProviderId,
  type RetryChannelParams,
  type SelectionEventPayload,
  type StartTranslationParams,
} from "./types";

export const EVENT_SELECTION = "gloss://selection";
export const EVENT_CHUNK = "gloss://chunk";
export const EVENT_DONE = "gloss://done";
export const EVENT_ERROR = "gloss://error";
export const EVENT_OPEN_SETTINGS = "gloss://open-settings";

type PreviewListener<T> = (payload: T) => void;

const previewListeners = new Map<string, Set<PreviewListener<unknown>>>();
let previewConfig: AppConfig = {
  ...DEFAULT_CONFIG,
  enabled_channels: [...DEFAULT_ENABLED_CHANNELS],
  selection_excluded_languages: [...DEFAULT_SELECTION_EXCLUDED_LANGUAGES],
};
let previewHistory: HistoryRecord[] = [];

export function isTauriRuntime(): boolean {
  return (
    typeof window !== "undefined" &&
    ("__TAURI_INTERNALS__" in window || "__TAURI__" in window)
  );
}

function normalizeLoadedConfig(loaded: Partial<AppConfig>): AppConfig {
  const merged: AppConfig = { ...DEFAULT_CONFIG, ...loaded };
  if (!Array.isArray(merged.enabled_channels) || merged.enabled_channels.length === 0) {
    merged.enabled_channels = [...DEFAULT_ENABLED_CHANNELS];
  }
  merged.selection_excluded_languages = Array.isArray(loaded.selection_excluded_languages)
    ? normalizeExcludedLanguages(loaded.selection_excluded_languages)
    : [...DEFAULT_SELECTION_EXCLUDED_LANGUAGES];
  return merged;
}

function emitPreviewEvent<T>(eventName: string, payload: T): void {
  const listeners = previewListeners.get(eventName);
  if (!listeners) return;
  for (const listener of listeners) {
    listener(payload);
  }
}

function listenPreviewEvent<T>(
  eventName: string,
  handler: PreviewListener<T>
): Promise<UnlistenFn> {
  let set = previewListeners.get(eventName);
  if (!set) {
    set = new Set();
    previewListeners.set(eventName, set);
  }
  const wrapped = handler as PreviewListener<unknown>;
  set.add(wrapped);
  return Promise.resolve(() => {
    set?.delete(wrapped);
  });
}

export async function getConfig(): Promise<AppConfig> {
  if (!isTauriRuntime()) {
    return {
      ...previewConfig,
      enabled_channels: [...previewConfig.enabled_channels],
      selection_excluded_languages: [...previewConfig.selection_excluded_languages],
    };
  }
  const loaded = await invoke<Partial<AppConfig>>("get_config");
  return normalizeLoadedConfig(loaded);
}

export async function saveConfig(config: AppConfig): Promise<AppConfig> {
  if (!isTauriRuntime()) {
    previewConfig = {
      ...config,
      enabled_channels: [...getEffectiveChannels(config)],
      selection_excluded_languages: normalizeExcludedLanguages(
        config.selection_excluded_languages
      ),
    };
    return {
      ...previewConfig,
      enabled_channels: [...previewConfig.enabled_channels],
      selection_excluded_languages: [...previewConfig.selection_excluded_languages],
    };
  }
  const saved = await invoke<Partial<AppConfig>>("save_config", { config });
  return normalizeLoadedConfig(saved);
}

export async function startTranslation(params: StartTranslationParams): Promise<void> {
  if (!isTauriRuntime()) {
    const channelIds =
      params.channels && params.channels.length > 0
        ? params.channels
        : getEffectiveChannels(previewConfig);

    queueMicrotask(() => {
      for (const channelId of channelIds) {
        const meta = resolveChannelMeta(channelId, previewConfig);
        emitPreviewEvent<ErrorEventPayload>(EVENT_ERROR, {
          request_id: params.request_id,
          channel_id: meta.channelId,
          provider: meta.provider,
          model: meta.model,
          message:
            "当前处于浏览器预览模式（未连接 Tauri 桌面后端），不会发起真实翻译请求。请在 Gloss 桌面客户端中使用。",
        });
      }
    });
    return;
  }

  await invoke<void>("start_translation", {
    request_id: params.request_id,
    text: params.text,
    target_lang: params.target_lang ?? null,
    mode: params.mode ?? null,
    channels: params.channels ?? null,
    bypass_cache: params.bypass_cache ?? null,
    provider: params.provider ?? null,
    model: params.model ?? null,
  });
}

export async function retryChannel(params: RetryChannelParams): Promise<void> {
  if (!isTauriRuntime()) {
    const meta = resolveChannelMeta(params.channel_id, previewConfig);
    queueMicrotask(() => {
      emitPreviewEvent<ErrorEventPayload>(EVENT_ERROR, {
        request_id: params.request_id,
        channel_id: meta.channelId,
        provider: meta.provider,
        model: meta.model,
        message:
          "当前处于浏览器预览模式（未连接 Tauri 桌面后端），无法重跑真实渠道请求。",
      });
    });
    return;
  }

  await invoke<void>("retry_channel", {
    request_id: params.request_id,
    channel_id: params.channel_id,
    text: params.text,
    target_lang: params.target_lang ?? null,
    mode: params.mode ?? null,
  });
}

export async function cancelTranslation(): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke<void>("cancel_translation");
}

export async function triggerSelectionTranslate(): Promise<void> {
  if (!isTauriRuntime()) {
    if (typeof window !== "undefined") {
      window.location.hash = "#main";
    }
    return;
  }
  await invoke<void>("trigger_selection_translate");
}

export async function hideMainWindow(): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke<void>("hide_main_window");
}

export async function hideTriggerWindow(): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke<void>("hide_trigger_window");
}

export async function setAlwaysOnTop(pinned: boolean): Promise<void> {
  if (!isTauriRuntime()) {
    previewConfig = { ...previewConfig, always_on_top: pinned };
    return;
  }
  await invoke<void>("set_always_on_top", { pinned });
}

export async function testConnection(provider?: ProviderId | null): Promise<string> {
  if (!isTauriRuntime()) {
    throw new Error(
      "当前处于浏览器预览模式（未连接 Tauri 桌面后端），无法执行真实连接测试。"
    );
  }
  return invoke<string>("test_connection", { provider: provider ?? null });
}

export async function listHistory(
  query?: string | null,
  limit?: number | null
): Promise<HistoryRecord[]> {
  if (!isTauriRuntime()) {
    const q = (query ?? "").trim().toLowerCase();
    const filtered = q
      ? previewHistory.filter(
          (rec) =>
            rec.source_text.toLowerCase().includes(q) ||
            rec.channels.some((ch) =>
              ch.translated_text.toLowerCase().includes(q)
            )
        )
      : previewHistory;
    const sorted = [...filtered].sort((a, b) => {
      if (a.pinned !== b.pinned) return a.pinned ? -1 : 1;
      return b.updated_at_ms - a.updated_at_ms;
    });
    return limit ? sorted.slice(0, limit) : sorted;
  }

  return invoke<HistoryRecord[]>("list_history", {
    query: query ?? null,
    limit: limit ?? null,
  });
}

export async function toggleHistoryPin(id: string): Promise<HistoryRecord | null> {
  if (!isTauriRuntime()) {
    const idx = previewHistory.findIndex((item) => item.id === id);
    if (idx === -1) return null;
    const updated = { ...previewHistory[idx], pinned: !previewHistory[idx].pinned };
    previewHistory = [
      ...previewHistory.slice(0, idx),
      updated,
      ...previewHistory.slice(idx + 1),
    ];
    return updated;
  }

  return invoke<HistoryRecord | null>("toggle_history_pin", { id });
}

export async function deleteHistoryItem(id: string): Promise<boolean> {
  if (!isTauriRuntime()) {
    const before = previewHistory.length;
    previewHistory = previewHistory.filter((item) => item.id !== id);
    return previewHistory.length < before;
  }

  return invoke<boolean>("delete_history_item", { id });
}

export async function clearHistory(keepPinned = true): Promise<void> {
  if (!isTauriRuntime()) {
    previewHistory = keepPinned
      ? previewHistory.filter((item) => item.pinned)
      : [];
    return;
  }

  await invoke<void>("clear_history", { keep_pinned: keepPinned });
}

export function onSelection(
  handler: (payload: SelectionEventPayload) => void
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) {
    return listenPreviewEvent(EVENT_SELECTION, handler);
  }
  return listen<SelectionEventPayload>(EVENT_SELECTION, (event) => {
    handler(event.payload);
  });
}

export function onChunk(
  handler: (payload: ChunkEventPayload) => void
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) {
    return listenPreviewEvent(EVENT_CHUNK, handler);
  }
  return listen<ChunkEventPayload>(EVENT_CHUNK, (event) => {
    handler(event.payload);
  });
}

export function onDone(
  handler: (payload: DoneEventPayload) => void
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) {
    return listenPreviewEvent(EVENT_DONE, handler);
  }
  return listen<DoneEventPayload>(EVENT_DONE, (event) => {
    handler(event.payload);
  });
}

export function onError(
  handler: (payload: ErrorEventPayload) => void
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) {
    return listenPreviewEvent(EVENT_ERROR, handler);
  }
  return listen<ErrorEventPayload>(EVENT_ERROR, (event) => {
    handler(event.payload);
  });
}

export function onOpenSettings(handler: () => void): Promise<UnlistenFn> {
  if (!isTauriRuntime()) {
    return listenPreviewEvent(EVENT_OPEN_SETTINGS, () => handler());
  }
  return listen<Record<string, never>>(EVENT_OPEN_SETTINGS, () => {
    handler();
  });
}
