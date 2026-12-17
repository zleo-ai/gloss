<div align="center">

<img src="./src-tauri/icons/128x128.png" alt="Gloss icon" width="84" />

# Gloss

**A minimalist Windows AI selection translator and multi-channel lookup popover.**

Built with **Tauri 2**, **Rust**, and **React** — fast native text selection, parallel streaming comparison across LLMs and Google Translate, local cache, and searchable history in a ~5 MB binary.

[English](./README.md) · [简体中文](./README_ZH.md)

[![CI](https://github.com/zleo-ai/gloss/actions/workflows/ci.yml/badge.svg)](https://github.com/zleo-ai/gloss/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](./LICENSE)
[![Platform: Windows](https://img.shields.io/badge/Platform-Windows%2010%2F11-0078D6.svg)](#requirements)

</div>

---

## Screenshots

| Light — Multi-Channel Compare | Dark — 3-Engine Stack |
| :---: | :---: |
| ![Gloss Light Multi-Channel](./docs/screenshots/multichannel-light.png) | ![Gloss Dark 3-Channel](./docs/screenshots/multichannel-dark.png) |

| Quick Channel Selector | Searchable Translation History |
| :---: | :---: |
| ![Channel Selector](./docs/screenshots/channel-menu-light.png) | ![History View](./docs/screenshots/history-dark.png) |

---

## Why Gloss

Desktop translators tend to grow heavy over time — bundling local OCR models, bloated toolbars, and slow Electron runtimes. **Gloss** focuses on doing the highest-frequency workflow well on Windows:

- **Native Windows selection capture**: reads selected text via Windows UI Automation (`IUIAutomation`) first without touching the clipboard, falling back to a lossless snapshot/restore `Ctrl+C` capture when an app does not expose UIA text patterns.
- **Non-intrusive floating trigger**: optional `WH_MOUSE_LL` drag/double-click detection shows a non-activating (`WS_EX_NOACTIVATE`) floating button beside the cursor without stealing window focus, and dismisses automatically on click, outside click/scroll, or idle timeout.
- **Parallel multi-channel comparison**: run **Claude Haiku 5.5 / Sonnet 5.5**, **Gemini 4 Hydrogen / 3.5 Flash-Lite**, **DeepSeek V4.1 Flash / V4 Pro (official API)**, **Google Translate (free, no key)**, and any **OpenAI-compatible endpoint** concurrently in stacked collapsible cards with per-card streaming, copy, and retry.
- **Zero-thinking fast path**: explicitly sends `thinking: { "type": "disabled" }` + `output_config.effort: "low"` for Claude Haiku 5.5, `thinking: { "type": "disabled" }` for DeepSeek V4.1 Flash (`deepseek-flash`), and valid `thinkingLevel` settings for Gemini 3.x/4.x, with collision-safe `<source_text>` data boundaries to prevent LLMs from mistaking selected text for instructions.
- **Local cache & searchable history**: persists multi-channel results locally (`%APPDATA%\zleo\gloss\data\history.json`) for instant 0 ms cache hits on repeat lookups, full-text search across source and translations, pinning, and single-card force refresh.
- **Equal-class Light, Dark & System themes**: restrained Paper-Ink palette in OKLCH semantic tokens, HiDPI multi-monitor clamping, and a ~5 MB standalone Windows binary.

---

## Supported Providers

| Provider | Models / Mode | API Key Required | Streaming |
| :--- | :--- | :---: | :---: |
| **Anthropic Messages API** | `claude-haiku-5-5` (default, thinking disabled), `claude-sonnet-5-5` | Yes | Direct SSE |
| **Google AI Studio (Gemini)** | `gemini-4-hydrogen` (`LOW`+), `gemini-3.5-flash-lite` (`MINIMAL` / 0 thought tokens) | Yes | Direct SSE |
| **DeepSeek Official API** | `deepseek-flash` (DeepSeek V4.1 Flash, default no-thinking `thinking.type = "disabled"`), `deepseek-v4-pro` | Yes | Direct SSE |
| **Google Translate Web** | `google-web` (sentences + short-word IPA & dictionary POS) | **No** | Instant |
| **OpenAI-Compatible** | Any `/v1/chat/completions` endpoint (OpenAI, Ollama, local gateways) | Optional for localhost | Direct SSE |

---

## Default Shortcuts

| Shortcut | Action |
| :--- | :--- |
| `Alt + D` | Capture selected text in any app and open Gloss near the cursor |
| `Alt + T` | Show or hide the Gloss window |
| `Enter` | Translate input immediately (`Shift + Enter` for newline) |
| `Esc` | Cancel active stream or hide to system tray |

Shortcuts, theme, cache/history persistence, and mouse-selection floating trigger can all be customized inside **Settings**. Closing the window hides Gloss to the system tray.

---

## Privacy & Local Storage

Gloss talks directly from your machine to the API endpoints you configure — there is no telemetry, no analytics, and no proxy server.

- Configuration & API keys: `%APPDATA%\zleo\gloss\config\config.json` (keys are redacted in debug logs and never committed).
- Translation cache & history: `%APPDATA%\zleo\gloss\data\history.json` (up to 500 unpinned entries, plus unlimited pinned entries; can be disabled or cleared in Settings/History).

---

## Build from Source

### Requirements

- Windows 10 (2004+) or Windows 11 (x64) with Microsoft Edge WebView2 Runtime (pre-installed on Windows 11)
- [Node.js](https://nodejs.org/) 20+
- [Rust](https://rustup.rs/) stable toolchain (`x86_64-pc-windows-msvc`) + Visual Studio Build Tools (C++ workload)

### Development & Production Build

```powershell
# 1. Install frontend dependencies
npm install

# 2. Run frontend typecheck + production bundle
npm run build

# 3. Run Rust unit tests
cargo test --manifest-path src-tauri/Cargo.toml --lib

# 4. Build standalone Release executable (embeds dist/ via custom-protocol)
cargo build --manifest-path src-tauri/Cargo.toml --release --features custom-protocol
# Output: src-tauri\target\release\gloss.exe
```

To build an NSIS installer bundle with Tauri CLI:

```powershell
npm run tauri build
```

---

## Architecture Overview

```text
src/                             # React 19 + TypeScript + Tailwind CSS v4
  components/
    MainPopover.tsx              # Frameless multi-channel streaming cards & quick bar
    HistoryView.tsx              # Real-time search, pin, restore & clear history
    SettingsView.tsx             # Provider keys, thinking controls, hotkeys, cache toggles
    TriggerPill.tsx              # Non-activating 40x40 floating selection button
    MarkdownText.tsx             # Lightweight dictionary & translation Markdown renderer
  lib/
    tauri.ts                     # Typed Tauri v2 IPC commands, events & browser preview fallback
    types.ts                     # Shared snake_case config, channel & history contracts

src-tauri/src/                   # Rust + Tauri 2 native Windows backend
  lib.rs                         # System tray, global hotkeys, multi-channel concurrent runner & IPC
  selection.rs                   # Win32 UIA + lossless clipboard capture, WH_MOUSE_LL hook, SW_SHOWNOACTIVATE/SW_HIDE
  config.rs                      # Backward-compatible config persistence & channel spec parser
  history.rs                     # Atomic JSON history store & per-channel cache lookup
  providers/
    prompt.rs                    # Collision-safe <source_text> boundary & anti-injection prompts
    anthropic.rs                 # Anthropic Messages SSE (Haiku 5.5 zero-thinking support)
    deepseek.rs                  # DeepSeek Official API SSE (V4.1 Flash no-thinking support)
    gemini.rs                    # Google AI Studio SSE (header auth, Gemini 3/4 thinkingLevel)
    google_web.rs                # Free Google Translate Web (POST form + word dictionary parsing)
    openai_compat.rs             # Generic OpenAI-compatible SSE client
```

---

## License

[MIT](./LICENSE) © 2026 Maple (`zleo-ai`)
