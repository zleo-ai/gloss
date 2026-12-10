pub mod config;
pub mod history;
pub mod logger;
pub mod providers;
pub mod selection;

use std::collections::HashMap;
use std::sync::{
    atomic::{AtomicBool, AtomicU64, Ordering},
    Arc, Mutex, RwLock,
};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::Serialize;
use tauri::{
    image::Image,
    menu::{Menu, MenuItem, PredefinedMenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Emitter, Manager, Position, State, WebviewWindow, WindowEvent,
};
#[cfg(target_os = "macos")]
use tauri::{menu::Submenu, ActivationPolicy, LogicalPosition, RunEvent};
#[cfg(not(target_os = "macos"))]
use tauri::PhysicalPosition;
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

use crate::config::{
    active_model_for, detect_target_lang, load_config, parse_channel_spec,
    save_config as persist_config, AppConfig,
};
use crate::history::{ChannelEntry, HistoryRecord, HistoryStore};
use crate::providers::{stream_translate, test_provider_connection, TranslateInput};

const MAIN_WINDOW_LABEL: &str = "main";
const TRIGGER_WINDOW_LABEL: &str = "trigger";
const TRIGGER_AUTO_HIDE_MS: u64 = 3500;
const TRIGGER_CLICK_DEDUP_MS: u64 = 350;
const MAIN_DEFAULT_WIDTH: f64 = 464.0;
const MAIN_DEFAULT_HEIGHT: f64 = 560.0;
const TRIGGER_DEFAULT_SIZE: f64 = 40.0;
const DEFAULT_HISTORY_LIMIT: usize = 100;

#[derive(Debug, Clone, Serialize)]
struct SelectionEventPayload {
    text: String,
    auto_translate: bool,
}

#[derive(Debug, Clone, Serialize)]
struct ChunkEventPayload {
    request_id: String,
    channel_id: String,
    provider: String,
    model: String,
    delta: String,
    ttft_ms: Option<u64>,
}

#[derive(Debug, Clone, Serialize)]
struct DoneEventPayload {
    request_id: String,
    channel_id: String,
    provider: String,
    model: String,
    label: String,
    full_text: String,
    ttft_ms: Option<u64>,
    total_ms: u64,
    from_cache: bool,
}

#[derive(Debug, Clone, Serialize)]
struct ErrorEventPayload {
    request_id: String,
    channel_id: String,
    provider: String,
    model: String,
    message: String,
}

#[derive(Debug, Clone, Serialize)]
struct EmptyPayload {}

#[derive(Debug, Default, Clone)]
struct RegisteredHotkeys {
    translate: String,
    toggle: String,
}

pub struct AppState {
    pub config: RwLock<AppConfig>,
    pub http: reqwest::Client,
    pub history: Mutex<HistoryStore>,
    pub active_tasks: Mutex<HashMap<String, tauri::async_runtime::JoinHandle<()>>>,
    pub mouse_enabled: Arc<AtomicBool>,
    channel_gens: Arc<Mutex<HashMap<String, u64>>>,
    next_gen: AtomicU64,
    trigger_timer: Mutex<Option<tauri::async_runtime::JoinHandle<()>>>,
    trigger_gen: Arc<AtomicU64>,
    trigger_visible: AtomicBool,
    last_trigger_run_ms: AtomicU64,
    hotkeys: Mutex<RegisteredHotkeys>,
}

impl AppState {
    fn new(initial_config: AppConfig) -> Self {
        let mouse_enabled = Arc::new(AtomicBool::new(initial_config.mouse_selection_enabled));
        let http = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(15))
            .timeout(Duration::from_secs(120))
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());

        Self {
            config: RwLock::new(initial_config),
            http,
            history: Mutex::new(HistoryStore::load_default()),
            active_tasks: Mutex::new(HashMap::new()),
            mouse_enabled,
            channel_gens: Arc::new(Mutex::new(HashMap::new())),
            next_gen: AtomicU64::new(0),
            trigger_timer: Mutex::new(None),
            trigger_gen: Arc::new(AtomicU64::new(0)),
            trigger_visible: AtomicBool::new(false),
            last_trigger_run_ms: AtomicU64::new(0),
            hotkeys: Mutex::new(RegisteredHotkeys::default()),
        }
    }
}

/// Atomically claims a trigger-translate execution slot if at least `window_ms`
/// milliseconds have elapsed since the previous claimed execution.
///
/// Prevents double execution when both the native mouse hook (`LeftUp`) and the
/// WebView DOM `onClick` handler fire for the same click on the floating trigger pill.
pub fn try_claim_trigger_run(last_ms: &AtomicU64, now_ms: u64, window_ms: u64) -> bool {
    let mut prev = last_ms.load(Ordering::SeqCst);
    loop {
        if prev != 0 && now_ms.saturating_sub(prev) < window_ms {
            return false;
        }
        let next = now_ms.max(1);
        match last_ms.compare_exchange_weak(prev, next, Ordering::SeqCst, Ordering::SeqCst) {
            Ok(_) => return true,
            Err(actual) => prev = actual,
        }
    }
}

fn now_epoch_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn is_channel_gen_current(
    channel_gens: &Mutex<HashMap<String, u64>>,
    channel_id: &str,
    expected_gen: u64,
) -> bool {
    channel_gens
        .lock()
        .map(|map| map.get(channel_id).copied() == Some(expected_gen))
        .unwrap_or(false)
}

fn cancel_all_channel_tasks(state: &AppState) {
    if let Ok(mut gens) = state.channel_gens.lock() {
        gens.clear();
    }
    if let Ok(mut tasks) = state.active_tasks.lock() {
        for (_, handle) in tasks.drain() {
            handle.abort();
        }
    }
}

fn push_unique_trimmed(target: &mut Vec<String>, raw: &str) {
    let trimmed = raw.trim();
    if !trimmed.is_empty() && !target.iter().any(|existing| existing == trimmed) {
        target.push(trimmed.to_string());
    }
}

fn resolve_channels(
    cfg: &AppConfig,
    channels: Option<&[String]>,
    provider: Option<&str>,
    model: Option<&str>,
) -> Vec<String> {
    let mut resolved = Vec::new();

    if let Some(list) = channels {
        for ch in list {
            push_unique_trimmed(&mut resolved, ch);
        }
        if !resolved.is_empty() {
            return resolved;
        }
    }

    if let Some(p) = provider.map(str::trim).filter(|s| !s.is_empty()) {
        let m = model
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| active_model_for(cfg, p));
        if m.is_empty() {
            resolved.push(p.to_string());
        } else {
            resolved.push(format!("{p}:{m}"));
        }
        return resolved;
    }

    for ch in &cfg.enabled_channels {
        push_unique_trimmed(&mut resolved, ch);
    }
    if !resolved.is_empty() {
        return resolved;
    }

    let primary_provider = cfg.provider.trim();
    let primary_model = active_model_for(cfg, primary_provider);
    if primary_model.is_empty() {
        resolved.push(primary_provider.to_string());
    } else {
        resolved.push(format!("{primary_provider}:{primary_model}"));
    }
    resolved
}

struct ChannelRunParams {
    request_id: String,
    channel_id: String,
    text: String,
    configured_target_lang: String,
    resolved_target_lang: &'static str,
    resolved_mode: String,
    bypass_cache: bool,
    cfg: AppConfig,
    http: reqwest::Client,
}

fn spawn_channel_task(app: &AppHandle, state: &AppState, params: ChannelRunParams) {
    let channel_id = params.channel_id.clone();
    let my_gen = state.next_gen.fetch_add(1, Ordering::SeqCst) + 1;

    if let Ok(mut gens) = state.channel_gens.lock() {
        gens.insert(channel_id.clone(), my_gen);
    }
    if let Ok(mut tasks) = state.active_tasks.lock() {
        if let Some(prev) = tasks.remove(&channel_id) {
            prev.abort();
        }
    }

    let channel_gens = Arc::clone(&state.channel_gens);
    let app_for_task = app.clone();

    let handle = tauri::async_runtime::spawn(async move {
        let (provider, model, label) = parse_channel_spec(&params.channel_id, &params.cfg);

        if !params.bypass_cache && params.cfg.cache_enabled && !params.text.trim().is_empty() {
            let cached = app_for_task.try_state::<AppState>().and_then(|st| {
                st.history.lock().ok().and_then(|h| {
                    h.lookup_cache(
                        &params.text,
                        params.resolved_target_lang,
                        &params.resolved_mode,
                        &provider,
                        &model,
                    )
                })
            });

            if let Some(entry) = cached {
                if is_channel_gen_current(&channel_gens, &params.channel_id, my_gen) {
                    let effective_label = if label.is_empty() { entry.label } else { label };
                    let _ = app_for_task.emit(
                        "gloss://done",
                        DoneEventPayload {
                            request_id: params.request_id,
                            channel_id: params.channel_id,
                            provider: entry.provider,
                            model: entry.model,
                            label: effective_label,
                            full_text: entry.translated_text,
                            ttft_ms: Some(0),
                            total_ms: 0,
                            from_cache: true,
                        },
                    );
                }
                return;
            }
        }

        let input = TranslateInput {
            text: params.text.clone(),
            image_base64: None,
            image_mime: None,
            target_lang: Some(params.configured_target_lang.clone()),
            mode: Some(params.resolved_mode.clone()),
            provider_override: Some(provider.clone()),
            model_override: if model.is_empty() {
                None
            } else {
                Some(model.clone())
            },
        };

        let app_for_chunk = app_for_task.clone();
        let req_id_for_chunk = params.request_id.clone();
        let ch_id_for_chunk = params.channel_id.clone();
        let provider_for_chunk = provider.clone();
        let model_for_chunk = model.clone();
        let gens_for_chunk = Arc::clone(&channel_gens);

        let result = stream_translate(&params.http, &params.cfg, &input, move |delta, ttft_ms| {
            if !is_channel_gen_current(&gens_for_chunk, &ch_id_for_chunk, my_gen) {
                return;
            }
            let _ = app_for_chunk.emit(
                "gloss://chunk",
                ChunkEventPayload {
                    request_id: req_id_for_chunk.clone(),
                    channel_id: ch_id_for_chunk.clone(),
                    provider: provider_for_chunk.clone(),
                    model: model_for_chunk.clone(),
                    delta: delta.to_string(),
                    ttft_ms,
                },
            );
        })
        .await;

        if !is_channel_gen_current(&channel_gens, &params.channel_id, my_gen) {
            return;
        }

        match result {
            Ok(done) => {
                if params.cfg.history_enabled && !params.text.trim().is_empty() {
                    if let Some(st) = app_for_task.try_state::<AppState>() {
                        if let Ok(mut history) = st.history.lock() {
                            let entry = ChannelEntry {
                                channel_id: params.channel_id.clone(),
                                provider: done.provider.clone(),
                                model: done.model.clone(),
                                label: label.clone(),
                                translated_text: done.full_text.clone(),
                                ttft_ms: done.ttft_ms,
                                total_ms: done.total_ms,
                                updated_at_ms: now_epoch_ms(),
                            };
                            if let Err(err) = history.upsert_result(
                                &params.text,
                                params.resolved_target_lang,
                                &params.resolved_mode,
                                entry,
                            ) {
                                eprintln!("[gloss] warning: failed to save history entry: {err}");
                            }
                        }
                    }
                }

                let _ = app_for_task.emit(
                    "gloss://done",
                    DoneEventPayload {
                        request_id: params.request_id,
                        channel_id: params.channel_id,
                        provider: done.provider,
                        model: done.model,
                        label,
                        full_text: done.full_text,
                        ttft_ms: done.ttft_ms,
                        total_ms: done.total_ms,
                        from_cache: false,
                    },
                );
            }
            Err(message) => {
                let _ = app_for_task.emit(
                    "gloss://error",
                    ErrorEventPayload {
                        request_id: params.request_id,
                        channel_id: params.channel_id,
                        provider,
                        model,
                        message,
                    },
                );
            }
        }
    });

    if let Ok(mut tasks) = state.active_tasks.lock() {
        tasks.insert(channel_id, handle);
    }
}

fn apply_trigger_no_activate(win: &WebviewWindow) {
    #[cfg(windows)]
    if let Ok(hwnd) = win.hwnd() {
        selection::apply_no_activate_style(hwnd.0 as isize);
    }
    #[cfg(target_os = "macos")]
    {
        let w = win.clone();
        let _ = win.run_on_main_thread(move || {
            if let Ok(ns_win) = w.ns_window() {
                selection::apply_no_activate_style(ns_win as isize);
            }
        });
    }
}

fn show_trigger_no_activate(win: &WebviewWindow) {
    #[cfg(windows)]
    if let Ok(hwnd) = win.hwnd() {
        let hwnd_isize = hwnd.0 as isize;
        selection::apply_no_activate_style(hwnd_isize);
        selection::show_window_no_activate(hwnd_isize);
        return;
    }
    #[cfg(target_os = "macos")]
    {
        let w = win.clone();
        let _ = win.run_on_main_thread(move || {
            if let Ok(ns_win) = w.ns_window() {
                let ptr = ns_win as isize;
                selection::apply_no_activate_style(ptr);
                selection::show_window_no_activate(ptr);
            }
        });
        return;
    }
    #[cfg(all(not(windows), not(target_os = "macos")))]
    let _ = win.show();
}

fn hide_trigger_win32_and_tauri(win: &WebviewWindow) {
    #[cfg(windows)]
    if let Ok(hwnd) = win.hwnd() {
        selection::hide_window_no_activate(hwnd.0 as isize);
    }
    #[cfg(target_os = "macos")]
    {
        let w = win.clone();
        let _ = win.run_on_main_thread(move || {
            if let Ok(ns_win) = w.ns_window() {
                selection::hide_window_no_activate(ns_win as isize);
            }
        });
    }
    #[cfg(not(target_os = "macos"))]
    let _ = win.hide();
}

#[cfg(target_os = "macos")]
fn activate_main_window_macos(win: &WebviewWindow) {
    let _ = win.run_on_main_thread(move || {
        selection::activate_app_macos();
    });
}

#[cfg(target_os = "macos")]
fn setup_macos_app_menu(app: &tauri::App) -> tauri::Result<()> {
    let app_submenu = Submenu::with_items(
        app,
        "Gloss",
        true,
        &[
            &PredefinedMenuItem::hide(app, None)?,
            &PredefinedMenuItem::hide_others(app, None)?,
            &PredefinedMenuItem::show_all(app, None)?,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::quit(app, None)?,
        ],
    )?;
    let edit_submenu = Submenu::with_items(
        app,
        "Edit",
        true,
        &[
            &PredefinedMenuItem::undo(app, None)?,
            &PredefinedMenuItem::redo(app, None)?,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::cut(app, None)?,
            &PredefinedMenuItem::copy(app, None)?,
            &PredefinedMenuItem::paste(app, None)?,
            &PredefinedMenuItem::select_all(app, None)?,
        ],
    )?;
    let menu = Menu::with_items(app, &[&app_submenu, &edit_submenu])?;
    app.set_menu(menu)?;
    Ok(())
}

fn pause_trigger_auto_hide(app: &AppHandle) {
    if let Some(state) = app.try_state::<AppState>() {
        state.trigger_gen.fetch_add(1, Ordering::SeqCst);
        if let Ok(mut guard) = state.trigger_timer.lock() {
            if let Some(handle) = guard.take() {
                handle.abort();
            }
        }
    }
}

fn cancel_and_hide_trigger(app: &AppHandle, reason: &'static str, force_hide: bool) {
    let was_visible = app
        .try_state::<AppState>()
        .map(|state| state.trigger_visible.swap(false, Ordering::SeqCst))
        .unwrap_or(false);

    if !was_visible && !force_hide {
        return;
    }

    pause_trigger_auto_hide(app);
    logger::log_info(
        "trigger",
        &format!("hide reason={reason} was_visible={was_visible}"),
    );
    if let Some(trigger) = app.get_webview_window(TRIGGER_WINDOW_LABEL) {
        hide_trigger_win32_and_tauri(&trigger);
    }
}

fn show_trigger_near(app: &AppHandle, cursor_x: i32, cursor_y: i32) {
    let Some(trigger) = app.get_webview_window(TRIGGER_WINDOW_LABEL) else {
        return;
    };

    if let Some(state) = app.try_state::<AppState>() {
        state.trigger_visible.store(true, Ordering::SeqCst);
    }

    #[cfg(target_os = "macos")]
    {
        let scale = trigger.scale_factor().unwrap_or(2.0);
        let (width, height) = match trigger.outer_size() {
            Ok(size) if size.width > 0 && size.height > 0 => (
                (f64::from(size.width) / scale).round() as i32,
                (f64::from(size.height) / scale).round() as i32,
            ),
            _ => (TRIGGER_DEFAULT_SIZE as i32, TRIGGER_DEFAULT_SIZE as i32),
        };
        let (px, py) =
            selection::clamp_window_to_monitor(cursor_x + 12, cursor_y - 42, width, height);
        apply_trigger_no_activate(&trigger);
        let _ = trigger.set_position(Position::Logical(LogicalPosition::new(
            f64::from(px),
            f64::from(py),
        )));
        show_trigger_no_activate(&trigger);
        logger::log_info(
            "trigger",
            &format!(
                "show cursor=({cursor_x},{cursor_y}) pos=({px},{py}) size=({width},{height})"
            ),
        );
    }

    #[cfg(not(target_os = "macos"))]
    {
        let scale = trigger.scale_factor().unwrap_or(1.0);
        let (width, height) = match trigger.outer_size() {
            Ok(size) if size.width > 0 && size.height > 0 => (size.width as i32, size.height as i32),
            _ => {
                let s = (TRIGGER_DEFAULT_SIZE * scale).round() as i32;
                (s.max(40), s.max(40))
            }
        };

        let offset_x = (12.0 * scale).round() as i32;
        let offset_y = (42.0 * scale).round() as i32;
        let (px, py) =
            selection::clamp_window_to_monitor(cursor_x + offset_x, cursor_y - offset_y, width, height);

        apply_trigger_no_activate(&trigger);
        let _ = trigger.set_position(Position::Physical(PhysicalPosition::new(px, py)));
        show_trigger_no_activate(&trigger);
        logger::log_info(
            "trigger",
            &format!(
                "show cursor=({cursor_x},{cursor_y}) pos=({px},{py}) size=({width},{height})"
            ),
        );
    }

    if let Some(state) = app.try_state::<AppState>() {
        let gen_id = state.trigger_gen.fetch_add(1, Ordering::SeqCst) + 1;
        let gen_ref = Arc::clone(&state.trigger_gen);
        let app_clone = app.clone();

        let timer_handle = tauri::async_runtime::spawn(async move {
            tokio::time::sleep(Duration::from_millis(TRIGGER_AUTO_HIDE_MS)).await;
            if gen_ref.load(Ordering::SeqCst) == gen_id {
                cancel_and_hide_trigger(&app_clone, "auto_hide_timeout", false);
            }
        });

        if let Ok(mut guard) = state.trigger_timer.lock() {
            if let Some(prev) = guard.replace(timer_handle) {
                prev.abort();
            }
        }
    }
}

fn position_and_show_main_near(app: &AppHandle, cursor_x: i32, cursor_y: i32) -> Result<(), String> {
    let main_win = app
        .get_webview_window(MAIN_WINDOW_LABEL)
        .ok_or_else(|| "Main window not found".to_string())?;

    #[cfg(target_os = "macos")]
    {
        let scale = main_win.scale_factor().unwrap_or(2.0);
        let (width, height) = match main_win.outer_size() {
            Ok(size) if size.width > 0 && size.height > 0 => (
                (f64::from(size.width) / scale).round() as i32,
                (f64::from(size.height) / scale).round() as i32,
            ),
            _ => (MAIN_DEFAULT_WIDTH as i32, MAIN_DEFAULT_HEIGHT as i32),
        };
        let (px, py) =
            selection::clamp_window_to_monitor(cursor_x + 12, cursor_y + 16, width, height);
        let _ = main_win.set_position(Position::Logical(LogicalPosition::new(
            f64::from(px),
            f64::from(py),
        )));
    }

    #[cfg(not(target_os = "macos"))]
    {
        let scale = main_win.scale_factor().unwrap_or(1.0);
        let (width, height) = match main_win.outer_size() {
            Ok(size) if size.width > 0 && size.height > 0 => (size.width as i32, size.height as i32),
            _ => (
                (MAIN_DEFAULT_WIDTH * scale).round() as i32,
                (MAIN_DEFAULT_HEIGHT * scale).round() as i32,
            ),
        };

        let offset_x = (12.0 * scale).round() as i32;
        let offset_y = (16.0 * scale).round() as i32;
        let (px, py) =
            selection::clamp_window_to_monitor(cursor_x + offset_x, cursor_y + offset_y, width, height);

        let _ = main_win.set_position(Position::Physical(PhysicalPosition::new(px, py)));
    }

    let _ = main_win.unminimize();
    main_win.show().map_err(|e| e.to_string())?;
    #[cfg(target_os = "macos")]
    activate_main_window_macos(&main_win);
    let _ = main_win.set_focus();
    Ok(())
}

fn toggle_main_window(app: &AppHandle) {
    let Some(main_win) = app.get_webview_window(MAIN_WINDOW_LABEL) else {
        return;
    };

    match main_win.is_visible() {
        Ok(true) => {
            let _ = main_win.hide();
        }
        _ => {
            let _ = main_win.unminimize();
            let _ = main_win.show();
            #[cfg(target_os = "macos")]
            activate_main_window_macos(&main_win);
            let _ = main_win.set_focus();
        }
    }
}

fn open_settings_view(app: &AppHandle) {
    if let Some(main_win) = app.get_webview_window(MAIN_WINDOW_LABEL) {
        let _ = main_win.unminimize();
        let _ = main_win.show();
        #[cfg(target_os = "macos")]
        activate_main_window_macos(&main_win);
        let _ = main_win.set_focus();
    }
    let _ = app.emit("gloss://open-settings", EmptyPayload {});
}

async fn run_selection_translate_flow(app: AppHandle, source: &'static str) -> Result<(), String> {
    if source != "hotkey" {
        if let Some(state) = app.try_state::<AppState>() {
            if !try_claim_trigger_run(
                &state.last_trigger_run_ms,
                now_epoch_ms(),
                TRIGGER_CLICK_DEDUP_MS,
            ) {
                logger::log_info(
                    "trigger",
                    &format!("translate_dedup_skipped source={source}"),
                );
                return Ok(());
            }
        }
    }

    logger::log_info("trigger", &format!("translate_start source={source}"));
    cancel_and_hide_trigger(&app, "trigger_clicked", true);
    let (cursor_x, cursor_y) = selection::get_cursor_pos();

    let captured = tauri::async_runtime::spawn_blocking(selection::capture_selected_text)
        .await
        .map_err(|e| format!("Selection capture task failed: {e}"))?;

    position_and_show_main_near(&app, cursor_x, cursor_y)?;

    let (text, auto_translate) = match captured {
        Some(t) if !t.trim().is_empty() => (t, true),
        _ => (String::new(), false),
    };

    logger::log_info(
        "trigger",
        &format!(
            "translate_emit source={source} cursor=({cursor_x},{cursor_y}) auto_translate={auto_translate} chars={}",
            text.chars().count()
        ),
    );

    app.emit(
        "gloss://selection",
        SelectionEventPayload {
            text,
            auto_translate,
        },
    )
    .map_err(|e| e.to_string())?;

    Ok(())
}

fn parse_optional_shortcut(raw: &str) -> Result<Option<Shortcut>, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    trimmed
        .parse::<Shortcut>()
        .map(Some)
        .map_err(|e| format!("Invalid shortcut '{trimmed}': {e}"))
}

fn apply_global_shortcuts(
    app: &AppHandle,
    translate_raw: &str,
    toggle_raw: &str,
) -> Result<(), String> {
    let translate_shortcut = parse_optional_shortcut(translate_raw)?;
    let toggle_shortcut = parse_optional_shortcut(toggle_raw)?;

    if let (Some(a), Some(b)) = (translate_shortcut, toggle_shortcut) {
        if a == b {
            return Err("Translate and toggle shortcuts cannot be identical".to_string());
        }
    }

    let gs = app.global_shortcut();
    gs.unregister_all()
        .map_err(|e| format!("Failed to clear existing shortcuts: {e}"))?;

    let mut register_err: Option<String> = None;

    if let Some(sc) = translate_shortcut {
        if let Err(e) = gs.on_shortcut(sc, |app_handle, _shortcut, event| {
            if event.state() == ShortcutState::Pressed {
                let handle = app_handle.clone();
                tauri::async_runtime::spawn(async move {
                    if let Err(err) = run_selection_translate_flow(handle, "hotkey").await {
                        logger::log_info("trigger", &format!("hotkey_flow_error={err}"));
                    }
                });
            }
        }) {
            register_err = Some(format!(
                "Failed to register translate shortcut '{}': {e}",
                translate_raw.trim()
            ));
        }
    }

    if register_err.is_none() {
        if let Some(sc) = toggle_shortcut {
            if let Err(e) = gs.on_shortcut(sc, |app_handle, _shortcut, event| {
                if event.state() == ShortcutState::Pressed {
                    toggle_main_window(app_handle);
                }
            }) {
                register_err = Some(format!(
                    "Failed to register toggle shortcut '{}': {e}",
                    toggle_raw.trim()
                ));
            }
        }
    }

    if let Some(err) = register_err {
        let _ = gs.unregister_all();
        return Err(err);
    }

    if let Some(state) = app.try_state::<AppState>() {
        if let Ok(mut guard) = state.hotkeys.lock() {
            guard.translate = translate_raw.trim().to_string();
            guard.toggle = toggle_raw.trim().to_string();
        }
    }

    Ok(())
}

fn setup_system_tray(app: &tauri::App) -> tauri::Result<()> {
    let show_hide_item = MenuItem::with_id(app, "show_hide", "显示 / 隐藏", true, None::<&str>)?;
    let settings_item = MenuItem::with_id(app, "settings", "设置", true, None::<&str>)?;
    let separator = PredefinedMenuItem::separator(app)?;
    let quit_item = MenuItem::with_id(app, "quit", "退出 Gloss", true, None::<&str>)?;

    let menu = Menu::with_items(app, &[&show_hide_item, &settings_item, &separator, &quit_item])?;

    #[cfg(target_os = "macos")]
    let icon = Image::from_bytes(include_bytes!("../icons/tray-template.png"))?;
    #[cfg(not(target_os = "macos"))]
    let icon = Image::from_bytes(include_bytes!("../icons/32x32.png"))?;

    let builder = TrayIconBuilder::with_id("gloss-tray")
        .icon(icon)
        .tooltip("Gloss")
        .menu(&menu)
        .show_menu_on_left_click(false);

    #[cfg(target_os = "macos")]
    let builder = builder.icon_as_template(true);

    builder
        .on_menu_event(|app_handle, event| match event.id().as_ref() {
            "show_hide" => toggle_main_window(app_handle),
            "settings" => open_settings_view(app_handle),
            "quit" => app_handle.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                toggle_main_window(tray.app_handle());
            }
        })
        .build(app)?;

    Ok(())
}

#[tauri::command]
fn get_config(state: State<'_, AppState>) -> Result<AppConfig, String> {
    let guard = state
        .config
        .read()
        .map_err(|_| "Config state lock poisoned".to_string())?;
    Ok(guard.clone())
}

#[tauri::command]
fn save_config(
    app: AppHandle,
    state: State<'_, AppState>,
    config: AppConfig,
) -> Result<AppConfig, String> {
    let (prev_cfg_translate, prev_cfg_toggle) = {
        let guard = state
            .config
            .read()
            .map_err(|_| "Config state lock poisoned".to_string())?;
        (
            guard.hotkey_translate.trim().to_string(),
            guard.hotkey_toggle.trim().to_string(),
        )
    };

    let hotkeys_changed = config.hotkey_translate.trim() != prev_cfg_translate
        || config.hotkey_toggle.trim() != prev_cfg_toggle;

    if hotkeys_changed {
        let (prev_reg_translate, prev_reg_toggle) = state
            .hotkeys
            .lock()
            .map(|g| (g.translate.clone(), g.toggle.clone()))
            .unwrap_or_default();

        if let Err(err) =
            apply_global_shortcuts(&app, &config.hotkey_translate, &config.hotkey_toggle)
        {
            // Restore previously registered shortcuts so the user is never left without hotkeys.
            let _ = apply_global_shortcuts(&app, &prev_reg_translate, &prev_reg_toggle);
            return Err(err);
        }
    }

    persist_config(&config)?;

    state
        .mouse_enabled
        .store(config.mouse_selection_enabled, Ordering::Relaxed);
    if !config.mouse_selection_enabled {
        cancel_and_hide_trigger(&app, "config_disabled", true);
    }

    if let Some(main_win) = app.get_webview_window(MAIN_WINDOW_LABEL) {
        let _ = main_win.set_always_on_top(config.always_on_top);
    }

    if let Ok(mut guard) = state.config.write() {
        *guard = config.clone();
    } else {
        return Err("Config state lock poisoned".to_string());
    }

    Ok(config)
}

#[tauri::command(rename_all = "snake_case")]
#[allow(clippy::too_many_arguments)]
fn start_translation(
    app: AppHandle,
    state: State<'_, AppState>,
    request_id: String,
    text: String,
    target_lang: Option<String>,
    mode: Option<String>,
    channels: Option<Vec<String>>,
    bypass_cache: Option<bool>,
    provider: Option<String>,
    model: Option<String>,
) -> Result<(), String> {
    cancel_all_channel_tasks(&state);

    let cfg = state
        .config
        .read()
        .map_err(|_| "Config state lock poisoned".to_string())?
        .clone();
    let http = state.http.clone();

    let configured_target_lang = target_lang
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(cfg.target_lang.as_str())
        .to_string();
    let resolved_target_lang = detect_target_lang(&text, &configured_target_lang);

    let resolved_mode = mode
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(cfg.mode.as_str())
        .to_string();

    let resolved_channels = resolve_channels(
        &cfg,
        channels.as_deref(),
        provider.as_deref(),
        model.as_deref(),
    );
    let bypass = bypass_cache.unwrap_or(false);

    for channel_id in resolved_channels {
        spawn_channel_task(
            &app,
            &state,
            ChannelRunParams {
                request_id: request_id.clone(),
                channel_id,
                text: text.clone(),
                configured_target_lang: configured_target_lang.clone(),
                resolved_target_lang,
                resolved_mode: resolved_mode.clone(),
                bypass_cache: bypass,
                cfg: cfg.clone(),
                http: http.clone(),
            },
        );
    }

    Ok(())
}

#[tauri::command(rename_all = "snake_case")]
fn retry_channel(
    app: AppHandle,
    state: State<'_, AppState>,
    request_id: String,
    channel_id: String,
    text: String,
    target_lang: Option<String>,
    mode: Option<String>,
) -> Result<(), String> {
    let channel_id = channel_id.trim().to_string();
    if channel_id.is_empty() {
        return Err("Channel ID cannot be empty".to_string());
    }

    let cfg = state
        .config
        .read()
        .map_err(|_| "Config state lock poisoned".to_string())?
        .clone();
    let http = state.http.clone();

    let configured_target_lang = target_lang
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(cfg.target_lang.as_str())
        .to_string();
    let resolved_target_lang = detect_target_lang(&text, &configured_target_lang);

    let resolved_mode = mode
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(cfg.mode.as_str())
        .to_string();

    spawn_channel_task(
        &app,
        &state,
        ChannelRunParams {
            request_id,
            channel_id,
            text,
            configured_target_lang,
            resolved_target_lang,
            resolved_mode,
            bypass_cache: true,
            cfg,
            http,
        },
    );

    Ok(())
}

#[tauri::command]
fn cancel_translation(state: State<'_, AppState>) -> Result<(), String> {
    cancel_all_channel_tasks(&state);
    Ok(())
}

#[tauri::command(rename_all = "snake_case")]
fn list_history(
    state: State<'_, AppState>,
    query: Option<String>,
    limit: Option<usize>,
) -> Result<Vec<HistoryRecord>, String> {
    let guard = state
        .history
        .lock()
        .map_err(|_| "History state lock poisoned".to_string())?;
    Ok(guard.list(query.as_deref(), limit.unwrap_or(DEFAULT_HISTORY_LIMIT)))
}

#[tauri::command(rename_all = "snake_case")]
fn toggle_history_pin(
    state: State<'_, AppState>,
    id: String,
) -> Result<Option<HistoryRecord>, String> {
    let mut guard = state
        .history
        .lock()
        .map_err(|_| "History state lock poisoned".to_string())?;
    guard.toggle_pin(&id)
}

#[tauri::command(rename_all = "snake_case")]
fn delete_history_item(state: State<'_, AppState>, id: String) -> Result<bool, String> {
    let mut guard = state
        .history
        .lock()
        .map_err(|_| "History state lock poisoned".to_string())?;
    guard.delete(&id)
}

#[tauri::command(rename_all = "snake_case")]
fn clear_history(state: State<'_, AppState>, keep_pinned: Option<bool>) -> Result<(), String> {
    let mut guard = state
        .history
        .lock()
        .map_err(|_| "History state lock poisoned".to_string())?;
    guard.clear(keep_pinned.unwrap_or(true))
}

#[tauri::command]
async fn trigger_selection_translate(app: AppHandle) -> Result<(), String> {
    run_selection_translate_flow(app, "webview_ipc").await
}

#[tauri::command]
fn hide_main_window(app: AppHandle) -> Result<(), String> {
    if let Some(main_win) = app.get_webview_window(MAIN_WINDOW_LABEL) {
        main_win.hide().map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[tauri::command]
fn hide_trigger_window(app: AppHandle) -> Result<(), String> {
    cancel_and_hide_trigger(&app, "webview_ipc", true);
    Ok(())
}

#[tauri::command]
fn set_always_on_top(
    app: AppHandle,
    state: State<'_, AppState>,
    pinned: bool,
) -> Result<(), String> {
    if let Some(main_win) = app.get_webview_window(MAIN_WINDOW_LABEL) {
        main_win
            .set_always_on_top(pinned)
            .map_err(|e| e.to_string())?;
    }

    let updated = {
        let mut guard = state
            .config
            .write()
            .map_err(|_| "Config state lock poisoned".to_string())?;
        guard.always_on_top = pinned;
        guard.clone()
    };

    let _ = persist_config(&updated);
    Ok(())
}

#[tauri::command]
async fn test_connection(
    state: State<'_, AppState>,
    provider: Option<String>,
) -> Result<String, String> {
    let cfg = state
        .config
        .read()
        .map_err(|_| "Config state lock poisoned".to_string())?
        .clone();
    let http = state.http.clone();

    test_provider_connection(&http, &cfg, provider.as_deref()).await
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let initial_config = load_config();
    let state = AppState::new(initial_config.clone());

    let app = tauri::Builder::default()
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .manage(state)
        .setup(move |app| {
            logger::log_info(
                "app",
                &format!(
                    "startup version={} pid={} mouse_enabled={} log_path={}",
                    env!("CARGO_PKG_VERSION"),
                    std::process::id(),
                    initial_config.mouse_selection_enabled,
                    logger::log_path().display()
                ),
            );

            #[cfg(target_os = "macos")]
            {
                app.set_activation_policy(ActivationPolicy::Accessory);
                setup_macos_app_menu(app)?;
            }

            setup_system_tray(app)?;

            #[allow(unused_mut)]
            let mut main_native_handle: isize = 0;
            #[allow(unused_mut)]
            let mut trigger_native_handle: isize = 0;

            if let Some(main_win) = app.get_webview_window(MAIN_WINDOW_LABEL) {
                let _ = main_win.set_always_on_top(initial_config.always_on_top);
                #[cfg(windows)]
                if let Ok(hwnd) = main_win.hwnd() {
                    main_native_handle = hwnd.0 as isize;
                }
                #[cfg(target_os = "macos")]
                if let Ok(ns_win) = main_win.ns_window() {
                    main_native_handle = ns_win as isize;
                    selection::configure_main_window_macos(main_native_handle);
                }
                let main_for_close = main_win.clone();
                main_win.on_window_event(move |event| {
                    if let WindowEvent::CloseRequested { api, .. } = event {
                        api.prevent_close();
                        let _ = main_for_close.hide();
                    }
                });
            }

            if let Some(trigger_win) = app.get_webview_window(TRIGGER_WINDOW_LABEL) {
                #[cfg(windows)]
                if let Ok(hwnd) = trigger_win.hwnd() {
                    trigger_native_handle = hwnd.0 as isize;
                }
                #[cfg(target_os = "macos")]
                if let Ok(ns_win) = trigger_win.ns_window() {
                    trigger_native_handle = ns_win as isize;
                }
                apply_trigger_no_activate(&trigger_win);
            }

            selection::register_own_windows(main_native_handle, trigger_native_handle);

            if let Err(err) = apply_global_shortcuts(
                app.handle(),
                &initial_config.hotkey_translate,
                &initial_config.hotkey_toggle,
            ) {
                logger::log_info("hotkey", &format!("initial_registration_failed={err}"));
                eprintln!("[gloss] warning: initial shortcut registration failed: {err}");
            }

            let mouse_enabled = Arc::clone(&app.state::<AppState>().mouse_enabled);
            let app_for_select = app.handle().clone();
            let app_for_hold = app.handle().clone();
            let app_for_click = app.handle().clone();
            let app_for_dismiss = app.handle().clone();
            selection::start_mouse_selection_watcher(
                mouse_enabled,
                selection::MouseWatcherCallbacks {
                    on_select: Box::new(move |x, y| {
                        show_trigger_near(&app_for_select, x, y);
                    }),
                    on_trigger_hold: Box::new(move || {
                        pause_trigger_auto_hide(&app_for_hold);
                    }),
                    on_trigger_click: Box::new(move || {
                        let handle = app_for_click.clone();
                        tauri::async_runtime::spawn(async move {
                            if let Err(err) =
                                run_selection_translate_flow(handle, "native_hook").await
                            {
                                logger::log_info(
                                    "trigger",
                                    &format!("native_hook_flow_error={err}"),
                                );
                            }
                        });
                    }),
                    on_dismiss: Box::new(move |reason| {
                        cancel_and_hide_trigger(&app_for_dismiss, reason, false);
                    }),
                },
            );

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_config,
            save_config,
            start_translation,
            retry_channel,
            cancel_translation,
            list_history,
            toggle_history_pin,
            delete_history_item,
            clear_history,
            trigger_selection_translate,
            hide_main_window,
            hide_trigger_window,
            set_always_on_top,
            test_connection,
        ])
        .build(tauri::generate_context!())
        .expect("error while building Gloss Tauri application");

    app.run(|_app_handle, _event| {
        #[cfg(target_os = "macos")]
        if let RunEvent::Reopen { .. } = _event {
            if let Some(main_win) = _app_handle.get_webview_window(MAIN_WINDOW_LABEL) {
                let _ = main_win.unminimize();
                let _ = main_win.show();
                activate_main_window_macos(&main_win);
                let _ = main_win.set_focus();
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolve_channels_prefers_explicit_and_deduplicates() {
        let cfg = AppConfig::default();
        let explicit = vec![
            " anthropic:claude-haiku-5-5 ".to_string(),
            "google_web:google-web".to_string(),
            "anthropic:claude-haiku-5-5".to_string(),
            "   ".to_string(),
        ];
        let out = resolve_channels(&cfg, Some(&explicit), Some("gemini"), Some("gemini-4-hydrogen"));
        assert_eq!(
            out,
            vec![
                "anthropic:claude-haiku-5-5".to_string(),
                "google_web:google-web".to_string(),
            ]
        );
    }

    #[test]
    fn resolve_channels_falls_back_to_provider_override_then_enabled_then_primary() {
        let mut cfg = AppConfig::default();

        // Provider override takes precedence when channels is None or empty.
        let via_provider = resolve_channels(&cfg, Some(&[]), Some("gemini"), Some("gemini-4-hydrogen"));
        assert_eq!(via_provider, vec!["gemini:gemini-4-hydrogen".to_string()]);

        // Enabled channels used when neither channels nor provider is given.
        cfg.enabled_channels = vec![
            "anthropic:claude-haiku-5-5".to_string(),
            "google_web:google-web".to_string(),
        ];
        let via_enabled = resolve_channels(&cfg, None, None, None);
        assert_eq!(
            via_enabled,
            vec![
                "anthropic:claude-haiku-5-5".to_string(),
                "google_web:google-web".to_string(),
            ]
        );

        // Falls back to primary provider + model when enabled_channels is empty.
        cfg.enabled_channels.clear();
        cfg.provider = "anthropic".to_string();
        cfg.anthropic_model = "claude-haiku-5-5".to_string();
        let via_primary = resolve_channels(&cfg, None, None, None);
        assert_eq!(via_primary, vec!["anthropic:claude-haiku-5-5".to_string()]);
    }
}
