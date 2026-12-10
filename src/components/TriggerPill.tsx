import { useEffect } from "react";
import { MarginaliaIcon } from "./Icons";
import { hideTriggerWindow, triggerSelectionTranslate } from "../lib/tauri";

export function TriggerPill() {
  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        void hideTriggerWindow();
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, []);

  return (
    <div
      className="flex h-full w-full items-center justify-center bg-transparent select-none"
      onContextMenu={(event) => {
        event.preventDefault();
        void hideTriggerWindow();
      }}
    >
      <button
        type="button"
        onMouseDown={(event) => {
          // Prevent stealing keyboard focus from the source application while pressing.
          event.preventDefault();
        }}
        onClick={(event) => {
          if (event.button !== 0) return;
          void triggerSelectionTranslate();
        }}
        title="用 Gloss 翻译选中文本"
        aria-label="翻译选中文本"
        className="gloss-transition gloss-focus flex h-[34px] w-[34px] cursor-pointer items-center justify-center rounded-[10px] border border-[var(--trigger-ring)] bg-[var(--trigger-bg)] text-[var(--trigger-ink)] shadow-[var(--trigger-shadow)] hover:scale-[1.03] hover:bg-[var(--trigger-bg-hover)] active:scale-[0.95]"
      >
        <MarginaliaIcon size={17} />
      </button>
    </div>
  );
}
