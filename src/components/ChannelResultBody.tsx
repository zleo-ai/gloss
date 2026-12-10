import { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { MarkdownText } from "./MarkdownText";

interface ChannelResultBodyProps {
  channelId: string;
  content: string;
  isStreaming: boolean;
  isSingleCard: boolean;
  isExpanded: boolean;
  maxHeightPx?: number;
  onOverflowChange?: (channelId: string, overflowing: boolean) => void;
}

export const MULTI_CHANNEL_CARD_MAX_HEIGHT_PX = 180;

export function ChannelResultBody({
  channelId,
  content,
  isStreaming,
  isSingleCard,
  isExpanded,
  maxHeightPx = MULTI_CHANNEL_CARD_MAX_HEIGHT_PX,
  onOverflowChange,
}: ChannelResultBodyProps) {
  const scrollRef = useRef<HTMLDivElement | null>(null);
  const contentRef = useRef<HTMLDivElement | null>(null);
  const stickToBottomRef = useRef(true);
  const lastOverflowRef = useRef<boolean | null>(null);

  const [hasMoreBelow, setHasMoreBelow] = useState(false);

  const measureScrollState = useCallback(() => {
    const el = scrollRef.current;
    if (!el) return;

    const overflow = el.scrollHeight > el.clientHeight + 4;
    const distanceFromBottom = el.scrollHeight - el.scrollTop - el.clientHeight;

    if (lastOverflowRef.current !== overflow) {
      lastOverflowRef.current = overflow;
      onOverflowChange?.(channelId, overflow);
    }

    setHasMoreBelow(overflow && distanceFromBottom > 6);
  }, [channelId, onOverflowChange]);

  // Reset stick-to-bottom when a new streaming response begins.
  useEffect(() => {
    if (isStreaming && content.length === 0) {
      stickToBottomRef.current = true;
    }
  }, [isStreaming, content.length]);

  // Re-measure whenever content, layout mode, or expansion state changes.
  useLayoutEffect(() => {
    const el = scrollRef.current;
    if (el && isStreaming && stickToBottomRef.current) {
      el.scrollTop = el.scrollHeight;
    }
    measureScrollState();
  }, [content, isStreaming, isSingleCard, isExpanded, maxHeightPx, measureScrollState]);

  // Observe container & content resizes (e.g. window resized by user).
  useEffect(() => {
    const el = scrollRef.current;
    const inner = contentRef.current;
    if (!el || typeof ResizeObserver === "undefined") return;

    const observer = new ResizeObserver(() => {
      measureScrollState();
    });
    observer.observe(el);
    if (inner) {
      observer.observe(inner);
    }
    return () => observer.disconnect();
  }, [measureScrollState]);

  const handleScroll = () => {
    const el = scrollRef.current;
    if (!el) return;
    const distanceFromBottom = el.scrollHeight - el.scrollTop - el.clientHeight;
    stickToBottomRef.current = distanceFromBottom < 28;
    setHasMoreBelow(el.scrollHeight > el.clientHeight + 4 && distanceFromBottom > 6);
  };

  const applyHeightCap = !isSingleCard && !isExpanded;

  return (
    <div
      className={`relative flex flex-col ${
        isSingleCard ? "min-h-0 flex-1" : ""
      }`}
    >
      <div
        ref={scrollRef}
        onScroll={handleScroll}
        className={`gloss-scroll select-text overflow-y-auto ${
          isSingleCard ? "min-h-0 flex-1 px-3.5 py-3" : "px-3.5 py-2.5"
        }`}
        style={applyHeightCap ? { maxHeight: `${maxHeightPx}px` } : undefined}
      >
        <div ref={contentRef}>
          <MarkdownText content={content} isStreaming={isStreaming} />
        </div>
      </div>

      {hasMoreBelow && (
        <div
          aria-hidden="true"
          className="gloss-fade-bottom pointer-events-none absolute inset-x-0 bottom-0 h-7"
        />
      )}
    </div>
  );
}
