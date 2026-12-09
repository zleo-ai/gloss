import { useCallback, useEffect, useRef, useState } from "react";
import {
  AlertCircleIcon,
  ArrowLeftIcon,
  CloseIcon,
  HistoryIcon,
  LoaderIcon,
  SearchIcon,
  StarIcon,
  TrashIcon,
} from "./Icons";
import {
  clearHistory,
  deleteHistoryItem,
  hideMainWindow,
  isTauriRuntime,
  listHistory,
  toggleHistoryPin,
} from "../lib/tauri";
import {
  formatErrorMessage,
  getLangDisplayLabel,
  getModeDisplayLabel,
  type HistoryRecord,
} from "../lib/types";

interface HistoryViewProps {
  historyEnabled: boolean;
  onSelectRecord: (record: HistoryRecord) => void;
  onBack: () => void;
}

function formatRelativeTime(timestampMs: number): string {
  const diffMs = Math.max(0, Date.now() - timestampMs);
  const diffSec = Math.floor(diffMs / 1000);
  if (diffSec < 60) return "刚刚";
  const diffMin = Math.floor(diffSec / 60);
  if (diffMin < 60) return `${diffMin} 分钟前`;
  const diffHour = Math.floor(diffMin / 60);
  if (diffHour < 24) return `${diffHour} 小时前`;
  const diffDay = Math.floor(diffHour / 24);
  if (diffDay === 1) return "昨天";
  if (diffDay < 7) return `${diffDay} 天前`;

  const date = new Date(timestampMs);
  const now = new Date();
  const month = String(date.getMonth() + 1).padStart(2, "0");
  const day = String(date.getDate()).padStart(2, "0");
  if (date.getFullYear() === now.getFullYear()) {
    return `${month}/${day}`;
  }
  return `${date.getFullYear()}/${month}/${day}`;
}

function toPlainPreview(markdown: string): string {
  return markdown
    .replace(/```[\s\S]*?```/g, " [代码] ")
    .replace(/`([^`]+)`/g, "$1")
    .replace(/\*\*([^*]+)\*\*/g, "$1")
    .replace(/\*([^*]+)\*/g, "$1")
    .replace(/^#{1,3}\s+/gm, "")
    .replace(/^[-*•>]\s+/gm, "")
    .replace(/\s+/g, " ")
    .trim();
}

export function HistoryView({
  historyEnabled,
  onSelectRecord,
  onBack,
}: HistoryViewProps) {
  const [query, setQuery] = useState("");
  const [records, setRecords] = useState<HistoryRecord[]>([]);
  const [isLoading, setIsLoading] = useState(true);
  const [errorMessage, setErrorMessage] = useState<string | null>(null);
  const [confirmClear, setConfirmClear] = useState(false);
  const [isClearing, setIsClearing] = useState(false);

  const searchInputRef = useRef<HTMLInputElement | null>(null);
  const inTauri = isTauriRuntime();

  const fetchRecords = useCallback(async (searchText: string) => {
    setErrorMessage(null);
    try {
      const items = await listHistory(searchText.trim() || null, 100);
      setRecords(items);
    } catch (err) {
      setErrorMessage(formatErrorMessage(err));
    } finally {
      setIsLoading(false);
    }
  }, []);

  // Debounced live search
  useEffect(() => {
    const timer = window.setTimeout(() => {
      void fetchRecords(query);
    }, query.length === 0 ? 0 : 150);
    return () => window.clearTimeout(timer);
  }, [query, fetchRecords]);

  // Escape clears search first, then returns to main view
  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key !== "Escape") return;
      event.preventDefault();
      if (confirmClear) {
        setConfirmClear(false);
        return;
      }
      if (query.trim().length > 0 && document.activeElement === searchInputRef.current) {
        setQuery("");
        return;
      }
      onBack();
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [confirmClear, query, onBack]);

  const unpinnedCount = records.filter((item) => !item.pinned).length;

  const handleTogglePin = async (id: string) => {
    setErrorMessage(null);
    try {
      await toggleHistoryPin(id);
      await fetchRecords(query);
    } catch (err) {
      setErrorMessage(formatErrorMessage(err));
    }
  };

  const handleDelete = async (id: string) => {
    setErrorMessage(null);
    try {
      const removed = await deleteHistoryItem(id);
      if (removed) {
        setRecords((prev) => prev.filter((item) => item.id !== id));
      }
    } catch (err) {
      setErrorMessage(formatErrorMessage(err));
    }
  };

  const handleClearUnpinned = async () => {
    if (isClearing) return;
    setIsClearing(true);
    setErrorMessage(null);
    try {
      await clearHistory(true);
      setConfirmClear(false);
      await fetchRecords(query);
    } catch (err) {
      setErrorMessage(formatErrorMessage(err));
    } finally {
      setIsClearing(false);
    }
  };

  return (
    <div className="flex h-full w-full flex-col overflow-hidden">
      {/* 38px Draggable History Header */}
      <header
        data-tauri-drag-region
        className="flex h-[38px] shrink-0 items-center justify-between gap-2 border-b border-[var(--border-hairline)] px-2.5 select-none"
      >
        <div className="flex min-w-0 items-center gap-1.5">
          <button
            type="button"
            onClick={onBack}
            aria-label="返回翻译界面"
            title="返回（Esc）"
            className="gloss-transition gloss-focus flex h-[26px] w-[26px] cursor-pointer items-center justify-center rounded-[7px] text-[var(--ink-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--ink-primary)]"
          >
            <ArrowLeftIcon size={15} />
          </button>
          <span className="pointer-events-none text-[13px] font-semibold tracking-[-0.01em] text-[var(--ink-primary)]">
            翻译历史
          </span>
          {!isLoading && records.length > 0 && (
            <span className="pointer-events-none rounded-[5px] bg-[var(--bg-well)] px-1.5 py-[1px] font-mono text-[10.5px] text-[var(--ink-secondary)]">
              {records.length}
            </span>
          )}
        </div>

        <div data-tauri-drag-region className="h-full flex-1" />

        <div className="flex shrink-0 items-center gap-1">
          {confirmClear ? (
            <div className="flex items-center gap-1">
              <button
                type="button"
                disabled={isClearing}
                onClick={() => void handleClearUnpinned()}
                className="gloss-transition gloss-focus inline-flex h-[24px] cursor-pointer items-center gap-1 rounded-[6px] border border-[var(--danger-border)] bg-[var(--danger-soft)] px-2 text-[11px] font-medium text-[var(--danger)] hover:opacity-90 disabled:opacity-50"
              >
                {isClearing ? <LoaderIcon size={11} className="gloss-spin" /> : null}
                <span>确认清空</span>
              </button>
              <button
                type="button"
                onClick={() => setConfirmClear(false)}
                className="gloss-transition gloss-focus inline-flex h-[24px] cursor-pointer items-center rounded-[6px] px-1.5 text-[11px] text-[var(--ink-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--ink-primary)]"
              >
                取消
              </button>
            </div>
          ) : (
            <button
              type="button"
              disabled={unpinnedCount === 0}
              onClick={() => setConfirmClear(true)}
              title={
                unpinnedCount > 0
                  ? "清空全部非收藏历史记录"
                  : "没有可清空的非收藏记录"
              }
              className="gloss-transition gloss-focus inline-flex h-[24px] cursor-pointer items-center gap-1 rounded-[6px] px-2 text-[11.5px] font-medium text-[var(--ink-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--ink-primary)] disabled:cursor-not-allowed disabled:opacity-40"
            >
              <TrashIcon size={12} />
              <span>清空非收藏</span>
            </button>
          )}

          <button
            type="button"
            onClick={() => void hideMainWindow()}
            aria-label="隐藏窗口"
            title="隐藏到托盘"
            className="gloss-transition gloss-focus flex h-[26px] w-[26px] cursor-pointer items-center justify-center rounded-[7px] text-[var(--ink-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--ink-primary)]"
          >
            <CloseIcon size={14} />
          </button>
        </div>
      </header>

      {/* Search Bar */}
      <div className="shrink-0 border-b border-[var(--border-hairline)] px-3 py-2">
        <div className="relative flex items-center">
          <SearchIcon
            size={14}
            className="pointer-events-none absolute left-2.5 text-[var(--ink-tertiary)]"
          />
          <input
            ref={searchInputRef}
            type="text"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder="搜索原文或译文关键词…"
            spellCheck={false}
            className="gloss-transition gloss-focus h-8 w-full rounded-[9px] border border-[var(--border-hairline)] bg-[var(--bg-well)] pl-8 pr-7 text-[12.5px] text-[var(--ink-primary)] placeholder:text-[var(--ink-tertiary)] focus:border-[var(--border-strong)] focus:bg-[var(--bg-card)] focus:outline-none"
          />
          {query.length > 0 && (
            <button
              type="button"
              onClick={() => {
                setQuery("");
                searchInputRef.current?.focus();
              }}
              aria-label="清除搜索词"
              className="gloss-transition gloss-focus absolute right-1.5 flex h-5 w-5 cursor-pointer items-center justify-center rounded-[5px] text-[var(--ink-tertiary)] hover:bg-[var(--bg-hover)] hover:text-[var(--ink-primary)]"
            >
              <CloseIcon size={12} />
            </button>
          )}
        </div>

        {!historyEnabled && (
          <div className="mt-1.5 text-[11px] text-[var(--ink-secondary)]">
            历史记录自动保存已在设置中关闭，下方仅展示已存条目。
          </div>
        )}
      </div>

      {/* Scrollable History Records */}
      <div className="gloss-scroll flex-1 overflow-y-auto px-3 py-2.5">
        {errorMessage !== null && (
          <div
            role="alert"
            className="mb-2.5 flex items-start gap-2 rounded-[10px] border border-[var(--danger-border)] bg-[var(--danger-soft)] px-3 py-2 text-[12px] text-[var(--danger)]"
          >
            <AlertCircleIcon size={15} className="mt-0.5 shrink-0" />
            <span className="break-words font-mono text-[11.5px]">
              {errorMessage}
            </span>
          </div>
        )}

        {isLoading ? (
          <div className="flex h-full items-center justify-center gap-2 text-[12.5px] text-[var(--ink-secondary)]">
            <LoaderIcon size={14} className="gloss-spin" />
            <span>读取历史记录…</span>
          </div>
        ) : records.length === 0 ? (
          <div className="flex h-full flex-col items-center justify-center px-6 text-center">
            <div className="mb-2.5 flex h-9 w-9 items-center justify-center rounded-[10px] border border-[var(--border-hairline)] bg-[var(--bg-well)] text-[var(--ink-secondary)]">
              <HistoryIcon size={17} />
            </div>
            <div className="text-[13px] font-semibold text-[var(--ink-primary)]">
              {query.trim().length > 0 ? "未找到匹配记录" : "暂无翻译历史"}
            </div>
            <p className="mt-1 max-w-[260px] text-[12px] leading-[1.55] text-[var(--ink-secondary)]">
              {query.trim().length > 0
                ? `没有包含「${query.trim()}」的原文或译文。`
                : inTauri
                  ? "完成翻译后会自动保存在本机，重复划词可 0ms 缓存直出。"
                  : "当前为浏览器预览模式（无本机历史数据库），桌面端翻译后会自动留存记录。"}
            </p>
          </div>
        ) : (
          <div className="space-y-2">
            {records.map((record) => {
              const firstChannel = record.channels[0];
              const previewText = firstChannel
                ? toPlainPreview(firstChannel.translated_text)
                : "";
              const sourceCompact = record.source_text.replace(/\s+/g, " ").trim();

              return (
                <article
                  key={record.id}
                  onClick={() => onSelectRecord(record)}
                  onKeyDown={(e) => {
                    if (e.key === "Enter" || e.key === " ") {
                      e.preventDefault();
                      onSelectRecord(record);
                    }
                  }}
                  role="button"
                  tabIndex={0}
                  className="gloss-transition gloss-focus group cursor-pointer rounded-[11px] border border-[var(--border-hairline)] bg-[var(--bg-well)]/55 px-3 py-2.5 hover:border-[var(--border-strong)] hover:bg-[var(--bg-well)]"
                >
                  {/* Top Row: Source Summary + Timestamp + Star/Delete */}
                  <div className="flex items-start justify-between gap-2">
                    <div
                      title={record.source_text}
                      className="min-w-0 flex-1 text-[13px] font-medium leading-[1.45] text-[var(--ink-primary)] line-clamp-2"
                    >
                      {sourceCompact}
                    </div>

                    <div
                      className="flex shrink-0 items-center gap-0.5"
                      onClick={(e) => e.stopPropagation()}
                    >
                      <span className="mr-1 font-mono text-[10.5px] text-[var(--ink-tertiary)]">
                        {formatRelativeTime(record.updated_at_ms)}
                      </span>
                      <button
                        type="button"
                        onClick={() => void handleTogglePin(record.id)}
                        aria-pressed={record.pinned}
                        aria-label={record.pinned ? "取消收藏" : "收藏置顶"}
                        title={record.pinned ? "取消收藏" : "收藏置顶"}
                        className={`gloss-transition gloss-focus flex h-[22px] w-[22px] cursor-pointer items-center justify-center rounded-[6px] ${
                          record.pinned
                            ? "text-[var(--accent)] hover:bg-[var(--accent-soft)]"
                            : "text-[var(--ink-tertiary)] hover:bg-[var(--bg-hover)] hover:text-[var(--ink-primary)]"
                        }`}
                      >
                        <StarIcon size={13} filled={record.pinned} />
                      </button>
                      <button
                        type="button"
                        onClick={() => void handleDelete(record.id)}
                        aria-label="删除此条记录"
                        title="删除"
                        className="gloss-transition gloss-focus flex h-[22px] w-[22px] cursor-pointer items-center justify-center rounded-[6px] text-[var(--ink-tertiary)] hover:bg-[var(--danger-soft)] hover:text-[var(--danger)]"
                      >
                        <TrashIcon size={12.5} />
                      </button>
                    </div>
                  </div>

                  {/* Middle Row: First Channel Translation Preview */}
                  {previewText && (
                    <p className="mt-1 mb-0 text-[12.5px] leading-[1.5] text-[var(--ink-secondary)] line-clamp-2">
                      {previewText}
                    </p>
                  )}

                  {/* Bottom Row: Channel Chips + Lang/Mode Meta */}
                  <div className="mt-2 flex flex-wrap items-center justify-between gap-1.5">
                    <div className="flex flex-wrap items-center gap-1">
                      {record.channels.map((ch) => (
                        <span
                          key={ch.channel_id}
                          className="rounded-[5px] border border-[var(--border-hairline)] bg-[var(--bg-card)] px-1.5 py-[1px] text-[10.5px] font-medium text-[var(--ink-secondary)]"
                        >
                          {ch.label}
                        </span>
                      ))}
                    </div>

                    <span className="font-mono text-[10.5px] text-[var(--ink-tertiary)]">
                      {getLangDisplayLabel(record.target_lang)} ·{" "}
                      {getModeDisplayLabel(record.mode)}
                    </span>
                  </div>
                </article>
              );
            })}
          </div>
        )}
      </div>
    </div>
  );
}
