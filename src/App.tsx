import { useCallback, useEffect, useState } from "react";
import { MainPopover, type PanelView } from "./components/MainPopover";
import { TriggerPill } from "./components/TriggerPill";
import { getConfig, isTauriRuntime } from "./lib/tauri";
import { DEFAULT_CONFIG, type AppConfig, type ThemeMode } from "./lib/types";

type RouteKind = "main" | "trigger";

function readHashRoute(): RouteKind {
  if (typeof window === "undefined") return "main";
  const hash = window.location.hash.replace(/^#/, "").trim().toLowerCase();
  return hash === "trigger" ? "trigger" : "main";
}

function readPreviewQueryTheme(): ThemeMode | null {
  if (typeof window === "undefined" || isTauriRuntime()) return null;
  const theme = new URLSearchParams(window.location.search).get("theme");
  if (theme === "light" || theme === "dark" || theme === "system") {
    return theme;
  }
  return null;
}

function readPreviewInitialView(): PanelView {
  if (typeof window === "undefined" || isTauriRuntime()) return "main";
  const view = new URLSearchParams(window.location.search).get("view");
  if (view === "settings" || view === "history") {
    return view;
  }
  return "main";
}

function resolveTheme(mode: ThemeMode, systemPrefersDark: boolean): "light" | "dark" {
  if (mode === "light") return "light";
  if (mode === "dark") return "dark";
  return systemPrefersDark ? "dark" : "light";
}

export function App() {
  const inTauri = isTauriRuntime();
  const [route, setRoute] = useState<RouteKind>(() => readHashRoute());
  const [config, setConfig] = useState<AppConfig>(() => {
    const queryTheme = readPreviewQueryTheme();
    return queryTheme ? { ...DEFAULT_CONFIG, theme: queryTheme } : DEFAULT_CONFIG;
  });
  const [themeOverride, setThemeOverride] = useState<ThemeMode | null>(() =>
    readPreviewQueryTheme()
  );
  const [previewInitialView] = useState<PanelView>(() =>
    readPreviewInitialView()
  );

  // Listen to hash changes (#main / #trigger)
  useEffect(() => {
    const onHashChange = () => setRoute(readHashRoute());
    window.addEventListener("hashchange", onHashChange);
    return () => window.removeEventListener("hashchange", onHashChange);
  }, []);

  // Load persisted config on startup
  useEffect(() => {
    let active = true;
    void getConfig()
      .then((loaded) => {
        if (!active) return;
        const queryTheme = readPreviewQueryTheme();
        setConfig(queryTheme ? { ...loaded, theme: queryTheme } : loaded);
      })
      .catch(() => {
        // Keep safe defaults if config load fails
      });
    return () => {
      active = false;
    };
  }, []);

  // Apply equal-class Light / Dark / System theme to document root
  const effectiveThemeMode: ThemeMode = themeOverride ?? config.theme;

  useEffect(() => {
    const media = window.matchMedia("(prefers-color-scheme: dark)");
    const apply = () => {
      const resolved = resolveTheme(effectiveThemeMode, media.matches);
      document.documentElement.dataset.theme = resolved;
      document.documentElement.style.colorScheme = resolved;
    };
    apply();
    media.addEventListener("change", apply);
    return () => media.removeEventListener("change", apply);
  }, [effectiveThemeMode]);

  const handleConfigChange = useCallback((next: AppConfig) => {
    setConfig(next);
    setThemeOverride(null);
  }, []);

  const handlePreviewTheme = useCallback((theme: ThemeMode) => {
    setThemeOverride(theme);
  }, []);

  // Native Tauri frameless transparent windows
  if (inTauri) {
    if (route === "trigger") {
      return <TriggerPill />;
    }
    return (
      <div className="h-full w-full bg-transparent p-[7px]">
        <MainPopover
          config={config}
          onConfigChange={handleConfigChange}
          onPreviewTheme={handlePreviewTheme}
        />
      </div>
    );
  }

  // Standalone browser preview mode for visual QA (outside Tauri)
  return (
    <div className="gloss-preview-stage flex h-full w-full flex-col items-center justify-center gap-4 p-6">
      {route === "trigger" ? (
        <div className="flex flex-col items-center gap-3">
          <div className="flex h-[40px] w-[40px] items-center justify-center rounded-[12px] border border-dashed border-[var(--border-strong)]">
            <TriggerPill />
          </div>
          <span className="font-mono text-[11px] text-[var(--ink-secondary)]">
            #trigger · 40×40px 透明窗口预览
          </span>
        </div>
      ) : (
        <div className="h-[520px] w-full max-w-[464px] p-[7px]">
          <MainPopover
            config={config}
            initialView={previewInitialView}
            onConfigChange={handleConfigChange}
            onPreviewTheme={handlePreviewTheme}
          />
        </div>
      )}

      {/* Honest Browser Preview Strip (only rendered outside Tauri) */}
      <div className="flex flex-wrap items-center justify-center gap-2 rounded-full border border-[var(--border-hairline)] bg-[var(--bg-card)] px-3 py-1 text-[11.5px] text-[var(--ink-secondary)] shadow-xs select-none">
        <span className="font-mono text-[11px]">浏览器预览 · 未连接 Tauri 后端</span>
        <span aria-hidden="true" className="text-[var(--border-strong)]">
          |
        </span>
        <div className="flex items-center gap-1">
          <button
            type="button"
            onClick={() => {
              window.location.hash = "#main";
            }}
            className={`gloss-transition cursor-pointer rounded-full px-2 py-0.5 text-[11px] font-medium ${
              route === "main"
                ? "bg-[var(--accent-soft)] text-[var(--accent)]"
                : "hover:bg-[var(--bg-hover)] hover:text-[var(--ink-primary)]"
            }`}
          >
            #main
          </button>
          <button
            type="button"
            onClick={() => {
              window.location.hash = "#trigger";
            }}
            className={`gloss-transition cursor-pointer rounded-full px-2 py-0.5 text-[11px] font-medium ${
              route === "trigger"
                ? "bg-[var(--accent-soft)] text-[var(--accent)]"
                : "hover:bg-[var(--bg-hover)] hover:text-[var(--ink-primary)]"
            }`}
          >
            #trigger
          </button>
        </div>
        <span aria-hidden="true" className="text-[var(--border-strong)]">
          |
        </span>
        <div className="flex items-center gap-1">
          {(
            [
              { value: "light", label: "浅色" },
              { value: "dark", label: "深色" },
              { value: "system", label: "跟随系统" },
            ] as const
          ).map((item) => {
            const active = effectiveThemeMode === item.value;
            return (
              <button
                key={item.value}
                type="button"
                onClick={() => {
                  setThemeOverride(item.value);
                  setConfig((prev) => ({ ...prev, theme: item.value }));
                }}
                className={`gloss-transition cursor-pointer rounded-full px-2 py-0.5 text-[11px] font-medium ${
                  active
                    ? "bg-[var(--accent-soft)] text-[var(--accent)]"
                    : "hover:bg-[var(--bg-hover)] hover:text-[var(--ink-primary)]"
                }`}
              >
                {item.label}
              </button>
            );
          })}
        </div>
      </div>
    </div>
  );
}

export default App;
