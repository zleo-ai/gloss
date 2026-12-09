<div align="center">

<img src="./src-tauri/icons/128x128.png" alt="Gloss 图标" width="84" />

# Gloss · 译笺

**面向 Windows 的极简 AI 划词翻译与多渠道对比工具。**

基于 **Tauri 2 + Rust + React** 打造：原生划词取词、大模型与谷歌翻译并发对照、本地 0ms 缓存、可搜索历史回看，独立发布版仅约 5 MB。

[English](./README.md) · [简体中文](./README_ZH.md)

[![CI](https://github.com/zleo-ai/gloss/actions/workflows/ci.yml/badge.svg)](https://github.com/zleo-ai/gloss/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](./LICENSE)
[![Platform: Windows](https://img.shields.io/badge/Platform-Windows%2010%2F11-0078D6.svg)](#从源码构建)

</div>

---

## 界面预览

| 浅色主题 · 多渠道并行对比 | 深色主题 · 三渠道堆叠对照 |
| :---: | :---: |
| ![Gloss 浅色多渠道](./docs/screenshots/multichannel-light.png) | ![Gloss 深色三渠道](./docs/screenshots/multichannel-dark.png) |

| 顶栏多渠道勾选菜单 | 可搜索翻译历史面板 |
| :---: | :---: |
| ![渠道选择菜单](./docs/screenshots/channel-menu-light.png) | ![翻译历史面板](./docs/screenshots/history-dark.png) |

---

## 核心特性

- **Windows 原生划词捕获**：优先通过 Windows UI Automation（`IUIAutomation`）直接读取焦点选区，不污染剪贴板；不支持 UIA 的应用自动回退到快照/还原式无损 `Ctrl+C` 取词。
- **不抢焦点的划词悬浮球**：可选开启鼠标拖拽/双击检测（`WH_MOUSE_LL`），在光标旁无焦点弹出（`WS_EX_NOACTIVATE`）轻巧浮标；点击触发、点外部或滚轮滚动、空闲超时均自动收起。
- **Easydict 风格多渠道并发对比**：可同时勾选 **Claude Haiku 5.5 / Sonnet 5.5**、**Gemini 4 Hydrogen / 3.5 Flash-Lite**、**DeepSeek 官方 V4.1 Flash / V4 Pro**、**免费 Google 网页翻译** 与 **自定义 OpenAI 兼容接口**，多张可折叠卡片独立并发流式出字、互不阻塞、各自独立复制与重试。
- **防提示词注入 + 零思考低延迟**：使用防碰撞 `<source_text>` 数据边界包裹待译原文，杜绝模型把英文邮件、PR 留言或指令误当成对话来回复；针对 `claude-haiku-5-5` 显式关闭自适应思考（`thinking.type = "disabled"` + `output_config.effort = "low"`），针对 DeepSeek 官方 `deepseek-flash`（V4.1 Flash）显式发送 `thinking.type = "disabled"` 走无思考直出，针对 Gemini 3.x / 4.x 精准匹配 `thinkingLevel`。
- **本地缓存与历史记录回看**：按 `(原文, 目标语种, 模式)` 合并多渠道译文持久化到本地，相同文本 **0 ms 秒出缓存**（单卡重试可跳过缓存强制刷新）；历史面板支持全文实时搜索、收藏置顶、单条回填和清理。
- **浅色 / 深色 / 跟随系统**：克制的 Paper-Ink OKLCH 语义配色，支持多屏高 DPI 边缘夹紧，关闭窗口最小化至系统托盘常驻。

---

## 支持的翻译渠道

| 服务商 | 模型 / 形态 | 是否需要 API Key | 输出方式 |
| :--- | :--- | :---: | :---: |
| **Anthropic Messages API** | `claude-haiku-5-5`（默认，关闭思考）、`claude-sonnet-5-5` | 需要 | 直连 SSE 流式 |
| **Google AI Studio (Gemini)** | `gemini-4-hydrogen`（最低 `LOW`）、`gemini-3.5-flash-lite`（`MINIMAL` 零思考） | 需要 | 直连 SSE 流式 |
| **DeepSeek 官方 API** | `deepseek-flash`（DeepSeek V4.1 Flash，默认 `thinking.type = "disabled"` 无思考）、`deepseek-v4-pro` | 需要 | 直连 SSE 流式 |
| **Google 网页翻译** | `google-web`（支持长句与单词音标/词性释义） | **免密钥** | 即时返回 |
| **OpenAI 兼容接口** | 任意 `/v1/chat/completions` 端点（OpenAI、Ollama、本地网关等） | 本地地址可留空 | 直连 SSE 流式 |

---

## 默认快捷键

| 快捷键 | 功能 |
| :--- | :--- |
| `Alt + D` | 捕获任意应用内当前选中文本，在光标附近弹出 Gloss 翻译 |
| `Alt + T` | 显示或隐藏 Gloss 主窗口 |
| `Enter` | 立即翻译输入框内容（`Shift + Enter` 换行） |
| `Esc` | 取消当前流式翻译，或隐藏窗口至系统托盘 |

快捷键、主题、缓存/历史开关与划词悬浮按钮均可在**设置**页中调整。

---

## 隐私与本地数据

Gloss 所有请求均由本机直连你配置的官方或自定义端点，无任何遥测、统计或中转服务器。

- 配置与 API 密钥：`%APPDATA%\zleo\gloss\config\config.json`（仅存本机，调试日志自动脱敏）。
- 翻译缓存与历史：`%APPDATA%\zleo\gloss\data\history.json`（默认保留最近 500 条非收藏记录，收藏项不受淘汰限制，可随时在设置中关闭或清空）。

---

## 从源码构建

### 环境要求

- Windows 10（2004+）或 Windows 11（x64），已安装 Edge WebView2 运行时（Windows 11 默认自带）
- [Node.js](https://nodejs.org/) 20+
- [Rust](https://rustup.rs/) stable 工具链（`x86_64-pc-windows-msvc`）与 Visual Studio Build Tools（C++ 桌面生成工具）

### 编译与测试

```powershell
# 1. 安装前端依赖
npm install

# 2. 类型检查与前端构建
npm run build

# 3. 运行 Rust 单元测试
cargo test --manifest-path src-tauri/Cargo.toml --lib

# 4. 编译独立发布版（通过 custom-protocol 将 dist/ 打入 exe）
cargo build --manifest-path src-tauri/Cargo.toml --release --features custom-protocol
# 输出路径：src-tauri\target\release\gloss.exe
```

如需打包 NSIS 安装程序：

```powershell
npm run tauri build
```

---

## 许可证

[MIT](./LICENSE) © 2026 Maple (`zleo-ai`)
