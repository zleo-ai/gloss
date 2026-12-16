use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};

/// Minimum drag distance (in physical pixels) to treat a pointer drag as text selection.
pub const DRAG_MIN_DISTANCE_PX: i32 = 16;
/// Minimum drag duration (in milliseconds) to avoid misfiring on quick flicks.
pub const DRAG_MIN_DURATION_MS: u64 = 100;
/// Maximum interval (in milliseconds) between two mouse-ups to recognize a double-click.
pub const DOUBLE_CLICK_MAX_INTERVAL_MS: u64 = 420;
/// Maximum pointer travel (in physical pixels) between two clicks of a double-click.
pub const DOUBLE_CLICK_MAX_DISTANCE_PX: i32 = 8;

/// Default safety margin (in pixels) when clamping popup windows to a monitor's work area.
pub const MONITOR_CLAMP_MARGIN_PX: i32 = 8;

/// Pure mouse event representation fed into [`SelectionGestureDetector`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MouseButtonEvent {
    LeftDown { x: i32, y: i32, tick_ms: u64 },
    LeftUp { x: i32, y: i32, tick_ms: u64 },
}

/// Detected text-selection gesture and its cursor coordinates.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SelectionGesture {
    Drag { x: i32, y: i32 },
    DoubleClick { x: i32, y: i32 },
}

impl SelectionGesture {
    pub fn pos(self) -> (i32, i32) {
        match self {
            SelectionGesture::Drag { x, y } | SelectionGesture::DoubleClick { x, y } => (x, y),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct PointerPoint {
    x: i32,
    y: i32,
    tick_ms: u64,
    root_window: isize,
}

/// Pure, Win32-free state machine that detects drag-selection and double-click-selection
/// gestures from a stream of left-button down/up events.
#[derive(Debug, Default, Clone)]
pub struct SelectionGestureDetector {
    down: Option<PointerPoint>,
    last_up: Option<PointerPoint>,
}

impl SelectionGestureDetector {
    pub fn new() -> Self {
        Self::default()
    }

    /// Clears any in-progress drag or pending first-click state.
    pub fn reset(&mut self) {
        self.down = None;
        self.last_up = None;
    }

    /// Feeds one mouse event without window identity (equivalent to root window `0`).
    pub fn feed(&mut self, event: MouseButtonEvent) -> Option<SelectionGesture> {
        self.feed_in_window(event, 0)
    }

    /// Feeds one mouse event tagged with its top-level root window handle and returns
    /// `Some(SelectionGesture)` when a same-window drag or double-click selection completes.
    pub fn feed_in_window(
        &mut self,
        event: MouseButtonEvent,
        root_window: isize,
    ) -> Option<SelectionGesture> {
        match event {
            MouseButtonEvent::LeftDown { x, y, tick_ms } => {
                if let Some(prev) = self.last_up {
                    if prev.root_window != root_window {
                        self.last_up = None;
                    }
                }
                self.down = Some(PointerPoint {
                    x,
                    y,
                    tick_ms,
                    root_window,
                });
                None
            }
            MouseButtonEvent::LeftUp { x, y, tick_ms } => {
                let min_drag_sq = i64::from(DRAG_MIN_DISTANCE_PX) * i64::from(DRAG_MIN_DISTANCE_PX);
                if let Some(down) = self.down.take() {
                    if down.root_window != root_window {
                        self.last_up = None;
                        return None;
                    }
                    let dt = tick_ms.saturating_sub(down.tick_ms);
                    let dist_sq = squared_distance(down.x, down.y, x, y);
                    if dist_sq >= min_drag_sq && dt >= DRAG_MIN_DURATION_MS {
                        self.last_up = None;
                        return Some(SelectionGesture::Drag { x, y });
                    }
                }

                let max_dbl_sq = i64::from(DOUBLE_CLICK_MAX_DISTANCE_PX)
                    * i64::from(DOUBLE_CLICK_MAX_DISTANCE_PX);
                if let Some(prev) = self.last_up {
                    if prev.root_window == root_window {
                        let dt = tick_ms.saturating_sub(prev.tick_ms);
                        let dist_sq = squared_distance(prev.x, prev.y, x, y);
                        if dt <= DOUBLE_CLICK_MAX_INTERVAL_MS && dist_sq <= max_dbl_sq {
                            self.last_up = None;
                            return Some(SelectionGesture::DoubleClick { x, y });
                        }
                    }
                }

                self.last_up = Some(PointerPoint {
                    x,
                    y,
                    tick_ms,
                    root_window,
                });
                None
            }
        }
    }
}

/// Snapshot of the target Win32 window hierarchy at a mouse gesture point.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WindowSurfaceInfo {
    pub process_name: String,
    pub target_class: String,
    pub root_class: String,
    pub ancestor_classes: Vec<String>,
    pub non_client_hit: bool,
}

/// Policy governing how selection detection treats a given Win32 window surface.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SurfacePolicy {
    /// Non-text surface (window chrome, taskbar, desktop icon list, Explorer/dialog file list or
    /// folder tree, classic buttons/toolbars/scrollbars). Never show floating trigger or send Ctrl+C.
    Blocked,
    /// Surface where only verified read-only selection (Win32 Edit EM_GETSEL or UIA TextPattern)
    /// is trusted; never fall back to synthetic Ctrl+C (e.g. Explorer XAML top bar / address bar /
    /// inline rename Edit, classic Win32 Edit/RichEdit controls, native console/terminal windows).
    RequireVerifiedTextSelection,
    /// Standard application client area: prefer UIA TextPattern / Win32 Edit, and allow lossless
    /// clipboard Ctrl+C fallback only when UIA TextPattern is unsupported by the app.
    StandardClient,
}

/// Semantic role of the UI Automation element directly under the cursor.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum UiaControlRole {
    #[default]
    Unknown,
    /// Selectable/editable text, document, hyperlink, group, pane, or custom content area.
    TextOrContent,
    /// Universal non-text chrome (ScrollBar, Thumb, Slider, TitleBar, Menu*, Separator).
    NonTextChrome,
    /// Discrete activation/row control (Button, SplitButton, CheckBox, RadioButton, TabItem,
    /// TreeItem, Tree, ToolBar, StatusBar, Header, HeaderItem, ListItem, DataItem).
    ActivationItem,
}

/// Read-only selection and control metadata collected via Win32 Edit messages and UI Automation.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ReadOnlySelectionProbe {
    pub selected_text: Option<String>,
    pub supports_text_selection_pattern: bool,
    pub point_control_role: UiaControlRole,
    pub is_terminal_input_proxy: bool,
    pub is_canvas_clipboard_proxy: bool,
}

/// Zero-side-effect outcome of evaluating a passive mouse selection gesture (`Drag` / `DoubleClick`).
///
/// Passive mouse gestures never send synthetic `Ctrl+C` or touch the system clipboard.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PassiveSelectionOutcome {
    /// Blocked surface, non-text control, authoritative empty UIA/Edit selection,
    /// or non-UIA terminal / remote-desktop / VM window: do not show floating trigger.
    Suppress,
    /// Read-only Win32 Edit or UIA TextPattern probe verified non-empty selected text:
    /// apply language exclusion gate and pre-cache text for 0ms click-to-translate.
    VerifiedText(String),
    /// Standard non-UIA client surface where read-only selection cannot be inspected
    /// (e.g. SumatraPDF or custom DirectUI canvas): show floating trigger without passive
    /// `Ctrl+C`; clipboard capture runs only if the user explicitly clicks the trigger.
    UnverifiedAllowTrigger,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClipboardFormatItem {
    pub format: u32,
    pub data: Vec<u8>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ClipboardSnapshot {
    pub items: Vec<ClipboardFormatItem>,
    pub complete: bool,
    pub fallback_unicode_text: Option<String>,
}

pub trait ClipboardBackend {
    fn sequence_number(&self) -> u32;
    fn snapshot(&mut self) -> ClipboardSnapshot;
    fn trigger_copy(&mut self);
    fn wait_next_tick(&mut self);
    fn has_file_drop(&mut self) -> bool;
    fn read_unicode_text(&mut self) -> Option<String>;
    fn restore(&mut self, snapshot: &ClipboardSnapshot);
}

/// Returns `true` when a `WM_NCHITTEST` code corresponds to non-client window chrome
/// (title bar, system menu, resize borders, min/max/close buttons, menu bar, or scrollbars).
pub fn is_non_client_hit_code(hit_code: isize) -> bool {
    matches!(hit_code, 2..=18 | 20..=21)
}

/// Returns `true` when a Win32 window class name represents a standard editable text control
/// (`Edit` or `RichEdit*`, such as Explorer's inline rename box, classic address/search box,
/// or a File Open/Save `"File name:"` input).
pub fn is_win32_text_edit_class(class_name: &str) -> bool {
    let lc = class_name.trim().to_ascii_lowercase();
    lc == "edit" || lc.starts_with("richedit")
}

fn eq_any_ignore_ascii_case(value: &str, candidates: &[&str]) -> bool {
    let trimmed = value.trim();
    candidates
        .iter()
        .any(|cand| trimmed.eq_ignore_ascii_case(cand))
}

/// Classifies a Win32 window hierarchy into [`SurfacePolicy`] layers so Shell non-text views
/// (Explorer file lists, Desktop icons, Taskbar, Common File Dialog folder lists, non-client
/// chrome, and non-text Win32 controls) never misfire or receive synthetic `Ctrl+C`, while
/// preserving real text inputs (Address Bar, Search Box, and `F2` inline rename `Edit` boxes).
pub fn classify_window_surface(surface: &WindowSurfaceInfo) -> SurfacePolicy {
    if surface.non_client_hit {
        return SurfacePolicy::Blocked;
    }

    const SHELL_CHROME_ROOTS: &[&str] = &[
        "Shell_TrayWnd",
        "Shell_SecondaryTrayWnd",
        "NotifyIconOverflowWindow",
        "TaskListThumbnailWnd",
        "MultitaskingViewFrame",
        "XamlExplorerHostIslandWindow",
    ];
    if eq_any_ignore_ascii_case(&surface.root_class, SHELL_CHROME_ROOTS) {
        return SurfacePolicy::Blocked;
    }

    // Real Win32 text inputs (including inline F2 rename `Edit` inside Explorer/Desktop/File Dialogs)
    // take precedence over their enclosing shell folder view container.
    if is_win32_text_edit_class(&surface.target_class) {
        return SurfacePolicy::RequireVerifiedTextSelection;
    }

    const NON_TEXT_WIN32_CONTROLS: &[&str] = &[
        "SysListView32",
        "SysTreeView32",
        "SysHeader32",
        "SysTabControl32",
        "ToolbarWindow32",
        "ReBarWindow32",
        "msctls_statusbar32",
        "msctls_trackbar32",
        "msctls_updown32",
        "msctls_progress32",
        "ScrollBar",
        "Button",
    ];
    if eq_any_ignore_ascii_case(&surface.target_class, NON_TEXT_WIN32_CONTROLS) {
        return SurfacePolicy::Blocked;
    }

    // Windows Desktop icon / wallpaper hosts (`Progman` / `WorkerW`) when not inside an inline `Edit`.
    if eq_any_ignore_ascii_case(&surface.root_class, &["Progman", "WorkerW"]) {
        return SurfacePolicy::Blocked;
    }

    // Windows Shell folder/file views & navigation hosts (both `explorer.exe` and `#32770` File Open/Save dialogs).
    const SHELL_VIEW_CONTAINERS: &[&str] = &[
        "SHELLDLL_DefView",
        "DUIViewWndClassName",
        "NamespaceTreeControl",
        "TravelBand",
        "Breadcrumb Parent",
        "ItemsView",
    ];
    if eq_any_ignore_ascii_case(&surface.target_class, SHELL_VIEW_CONTAINERS)
        || surface
            .ancestor_classes
            .iter()
            .any(|cls| eq_any_ignore_ascii_case(cls, SHELL_VIEW_CONTAINERS))
    {
        return SurfacePolicy::Blocked;
    }

    // Remaining `explorer.exe` / `CabinetWClass` surfaces (e.g. Win11 XAML Islands hosting
    // Address Bar, Search Box, Tabs, and Command Bar) require verified UIA TextPattern selection.
    if surface
        .process_name
        .trim()
        .eq_ignore_ascii_case("explorer.exe")
        || eq_any_ignore_ascii_case(&surface.root_class, &["CabinetWClass", "ExploreWClass"])
    {
        return SurfacePolicy::RequireVerifiedTextSelection;
    }

    // Native/GPU consoles, third-party terminals, and remote-desktop / VM / streaming clients
    // must never receive synthetic `Ctrl+C` (which sends `SIGINT` to foreground terminal jobs
    // or injects keystrokes into remote sessions). When they expose UIA TextPattern (e.g.
    // Windows Terminal or ConHost), verified non-empty text selections still work seamlessly.
    if is_terminal_or_remote_surface(surface) {
        return SurfacePolicy::RequireVerifiedTextSelection;
    }

    SurfacePolicy::StandardClient
}

fn is_terminal_or_remote_surface(surface: &WindowSurfaceInfo) -> bool {
    const TERMINAL_OR_REMOTE_CLASSES: &[&str] = &[
        "CASCADIA_HOSTING_WINDOW_CLASS",
        "ConsoleWindowClass",
        "VirtualConsoleClass",
        "mintty",
        "org.wezfurlong.wezterm",
        "TscShellContainerClass",
        "IHWindowClass",
        "RAIL_WINDOW",
    ];
    if eq_any_ignore_ascii_case(&surface.root_class, TERMINAL_OR_REMOTE_CLASSES)
        || eq_any_ignore_ascii_case(&surface.target_class, TERMINAL_OR_REMOTE_CLASSES)
    {
        return true;
    }

    let proc_lc = surface.process_name.trim().to_ascii_lowercase();
    if proc_lc.is_empty() {
        return false;
    }

    const EXACT_PROCESSES: &[&str] = &[
        "windowsterminal.exe",
        "conhost.exe",
        "openconsole.exe",
        "cmd.exe",
        "powershell.exe",
        "pwsh.exe",
        "mintty.exe",
        "alacritty.exe",
        "wezterm-gui.exe",
        "wezterm.exe",
        "kitty.exe",
        "kitty_portable.exe",
        "tabby.exe",
        "hyper.exe",
        "rio.exe",
        "warp.exe",
        "putty.exe",
        "conemu.exe",
        "conemu64.exe",
        "cmder.exe",
        "mstsc.exe",
        "msrdc.exe",
        "vmconnect.exe",
    ];
    if EXACT_PROCESSES.contains(&proc_lc.as_str()) {
        return true;
    }

    const PREFIX_FAMILIES: &[&str] = &[
        "vmware",
        "virtualbox",
        "parsec",
        "sunshine",
        "moonlight",
        "anydesk",
        "teamviewer",
        "rustdesk",
    ];
    PREFIX_FAMILIES
        .iter()
        .any(|prefix| proc_lc.starts_with(prefix))
}

/// Slices a UTF-16 buffer by `[sel_start, sel_end)` character indices reported by `EM_GETSEL`.
pub fn slice_utf16_selection(
    utf16_units: &[u16],
    sel_start: usize,
    sel_end: usize,
) -> Option<String> {
    let (lo, hi) = if sel_start <= sel_end {
        (sel_start, sel_end)
    } else {
        (sel_end, sel_start)
    };
    let hi = hi.min(utf16_units.len());
    let lo = lo.min(hi);
    if lo >= hi {
        return None;
    }
    let slice = &utf16_units[lo..hi];
    let len = slice.iter().position(|&c| c == 0).unwrap_or(slice.len());
    let decoded = String::from_utf16_lossy(&slice[..len]);
    let trimmed = decoded.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

/// Evaluates a completed passive mouse gesture (`Drag` or `DoubleClick`) using strictly
/// read-only, zero-side-effect signals (`Win32 Edit` and `UIA TextPattern`).
///
/// Never sends synthetic `Ctrl+C` or touches the system clipboard.
pub fn resolve_passive_selection(
    gesture: SelectionGesture,
    surface: &WindowSurfaceInfo,
    probe: &ReadOnlySelectionProbe,
) -> PassiveSelectionOutcome {
    let policy = classify_window_surface(surface);
    if policy == SurfacePolicy::Blocked {
        return PassiveSelectionOutcome::Suppress;
    }

    if probe.point_control_role == UiaControlRole::NonTextChrome {
        return PassiveSelectionOutcome::Suppress;
    }
    if matches!(gesture, SelectionGesture::DoubleClick { .. })
        && probe.point_control_role == UiaControlRole::ActivationItem
    {
        return PassiveSelectionOutcome::Suppress;
    }

    if let Some(text) = probe
        .selected_text
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        return PassiveSelectionOutcome::VerifiedText(text.to_string());
    }

    if policy == SurfacePolicy::RequireVerifiedTextSelection {
        return PassiveSelectionOutcome::Suppress;
    }
    if probe.is_terminal_input_proxy {
        return PassiveSelectionOutcome::Suppress;
    }
    if probe.supports_text_selection_pattern && !probe.is_canvas_clipboard_proxy {
        return PassiveSelectionOutcome::Suppress;
    }

    PassiveSelectionOutcome::UnverifiedAllowTrigger
}

/// Compatibility wrapper returning only verified read-only selection text on the passive path;
/// `_clipboard_fallback` is intentionally never invoked so passive gestures remain 100% side-effect-free.
pub fn resolve_passive_selection_with<F>(
    gesture: SelectionGesture,
    surface: &WindowSurfaceInfo,
    probe: &ReadOnlySelectionProbe,
    _clipboard_fallback: F,
) -> Option<String>
where
    F: FnOnce() -> Option<String>,
{
    match resolve_passive_selection(gesture, surface, probe) {
        PassiveSelectionOutcome::VerifiedText(text) => Some(text),
        PassiveSelectionOutcome::Suppress | PassiveSelectionOutcome::UnverifiedAllowTrigger => None,
    }
}

/// Performs lossless `Ctrl+C` clipboard selection capture (only on explicit user translation
/// actions) while aborting if the prior clipboard snapshot is incomplete/oversized, rejecting
/// `CF_HDROP` / shell file drops, and restoring the full prior clipboard snapshot.
pub fn capture_via_clipboard_with<B: ClipboardBackend>(backend: &mut B) -> Option<String> {
    let seq_before = backend.sequence_number();
    let snapshot = backend.snapshot();
    if !snapshot.complete {
        return None;
    }

    backend.trigger_copy();

    let mut changed = false;
    for _ in 0..12 {
        backend.wait_next_tick();
        if backend.sequence_number() != seq_before {
            changed = true;
            break;
        }
    }

    if !changed {
        return None;
    }

    let copied = if backend.has_file_drop() {
        None
    } else {
        backend.read_unicode_text()
    };

    backend.restore(&snapshot);

    copied
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

fn squared_distance(x1: i32, y1: i32, x2: i32, y2: i32) -> i64 {
    let dx = i64::from(x2) - i64::from(x1);
    let dy = i64::from(y2) - i64::from(y1);
    dx * dx + dy * dy
}

/// Pure rectangle-clamping helper used by [`clamp_window_to_monitor`].
///
/// Ensures a popup of size `(width, height)` remains completely within the monitor work area
/// `[work_left, work_right) x [work_top, work_bottom)` with optional padding `margin`, handling
/// negative multi-monitor coordinates and narrow screens without panicking.
#[allow(clippy::too_many_arguments)]
pub fn clamp_rect_to_work_area(
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    work_left: i32,
    work_top: i32,
    work_right: i32,
    work_bottom: i32,
    margin: i32,
) -> (i32, i32) {
    let width = width.max(0);
    let height = height.max(0);
    let margin = margin.max(0);

    let avail_w = work_right.saturating_sub(work_left).max(0);
    let avail_h = work_bottom.saturating_sub(work_top).max(0);

    let eff_margin_x = if avail_w >= width.saturating_add(margin.saturating_mul(2)) {
        margin
    } else {
        0
    };
    let eff_margin_y = if avail_h >= height.saturating_add(margin.saturating_mul(2)) {
        margin
    } else {
        0
    };

    let min_x = work_left.saturating_add(eff_margin_x);
    let max_x = work_right
        .saturating_sub(eff_margin_x)
        .saturating_sub(width)
        .max(min_x);

    let min_y = work_top.saturating_add(eff_margin_y);
    let max_y = work_bottom
        .saturating_sub(eff_margin_y)
        .saturating_sub(height)
        .max(min_y);

    (x.clamp(min_x, max_x), y.clamp(min_y, max_y))
}

#[cfg(windows)]
mod win_impl {
    use super::*;
    use std::ffi::c_void;
    use std::mem::size_of;
    use std::ptr::copy_nonoverlapping;
    use std::sync::{
        mpsc::{sync_channel, RecvTimeoutError, SyncSender},
        Mutex, OnceLock,
    };
    use std::thread;
    use std::time::Duration;

    use windows::core::{w, Interface, PWSTR};
    use windows::Win32::Foundation::{
        CloseHandle, GlobalFree, HANDLE, HGLOBAL, HWND, LPARAM, LRESULT, POINT, RPC_E_CHANGED_MODE,
        S_FALSE, S_OK, WPARAM,
    };
    use windows::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTONEAREST,
    };
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER,
        COINIT_MULTITHREADED,
    };
    use windows::Win32::System::DataExchange::{
        CloseClipboard, EmptyClipboard, EnumClipboardFormats, GetClipboardData,
        GetClipboardSequenceNumber, IsClipboardFormatAvailable, OpenClipboard,
        RegisterClipboardFormatW, SetClipboardData,
    };
    use windows::Win32::System::Memory::{
        GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE,
    };
    use windows::Win32::System::Ole::{
        CF_BITMAP, CF_ENHMETAFILE, CF_HDROP, CF_METAFILEPICT, CF_PALETTE, CF_UNICODETEXT,
    };
    use windows::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
        PROCESS_QUERY_LIMITED_INFORMATION,
    };
    use windows::Win32::UI::Accessibility::{
        CUIAutomation, CUIAutomation8, IUIAutomation, IUIAutomation2, IUIAutomationElement,
        IUIAutomationTextPattern, IUIAutomationTreeWalker, UIA_ButtonControlTypeId,
        UIA_CheckBoxControlTypeId, UIA_DataItemControlTypeId, UIA_HeaderControlTypeId,
        UIA_HeaderItemControlTypeId, UIA_ListItemControlTypeId, UIA_MenuBarControlTypeId,
        UIA_MenuControlTypeId, UIA_MenuItemControlTypeId, UIA_RadioButtonControlTypeId,
        UIA_ScrollBarControlTypeId, UIA_SeparatorControlTypeId, UIA_SliderControlTypeId,
        UIA_SplitButtonControlTypeId, UIA_StatusBarControlTypeId, UIA_TabItemControlTypeId,
        UIA_TextPatternId, UIA_ThumbControlTypeId, UIA_TitleBarControlTypeId,
        UIA_ToolBarControlTypeId, UIA_TreeControlTypeId, UIA_TreeItemControlTypeId,
        UIA_CONTROLTYPE_ID,
    };
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS,
        KEYEVENTF_KEYUP, VIRTUAL_KEY, VK_C, VK_CONTROL, VK_LBUTTON, VK_LMENU, VK_LSHIFT, VK_LWIN,
        VK_MBUTTON, VK_MENU, VK_RBUTTON, VK_RMENU, VK_RSHIFT, VK_RWIN, VK_SHIFT,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        CallNextHookEx, DispatchMessageW, GetAncestor, GetClassNameW, GetCursorPos,
        GetDesktopWindow, GetForegroundWindow, GetGUIThreadInfo, GetMessageW, GetWindowLongPtrW,
        GetWindowThreadProcessId, SendMessageTimeoutW, SetWindowLongPtrW, SetWindowPos,
        SetWindowsHookExW, ShowWindow, TranslateMessage, UnhookWindowsHookEx, WindowFromPoint,
        GA_PARENT, GA_ROOT, GUITHREADINFO, GWL_EXSTYLE, HHOOK, HWND_TOPMOST, MSG, MSLLHOOKSTRUCT,
        SMTO_ABORTIFHUNG, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER,
        SWP_SHOWWINDOW, SW_HIDE, SW_SHOWNOACTIVATE, WH_MOUSE_LL, WM_GETTEXT, WM_GETTEXTLENGTH,
        WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEWHEEL, WM_NCHITTEST, WM_RBUTTONDOWN, WS_EX_APPWINDOW,
        WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    };

    const EM_GETSEL_MSG: u32 = 0x00B0;
    const MAX_CLIPBOARD_SNAPSHOT_BYTES: usize = 16 * 1024 * 1024;
    const GESTURE_SETTLE_DELAY_MS: u64 = 25;

    /// Compact, Copy-only raw mouse event pushed from the WH_MOUSE_LL callback.
    #[derive(Clone, Copy)]
    struct RawMouseEvent {
        msg: u32,
        x: i32,
        y: i32,
        tick_ms: u32,
    }

    static MOUSE_SENDER: OnceLock<Mutex<Option<SyncSender<RawMouseEvent>>>> = OnceLock::new();

    struct HandleGuard(HANDLE);

    impl Drop for HandleGuard {
        fn drop(&mut self) {
            if !self.0.is_invalid() {
                unsafe {
                    let _ = CloseHandle(self.0);
                }
            }
        }
    }

    struct ComApartmentGuard {
        should_uninit: bool,
    }

    impl ComApartmentGuard {
        fn init() -> Result<Self, ()> {
            let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
            if hr == S_OK || hr == S_FALSE {
                Ok(Self {
                    should_uninit: true,
                })
            } else if hr == RPC_E_CHANGED_MODE {
                Ok(Self {
                    should_uninit: false,
                })
            } else {
                Err(())
            }
        }
    }

    impl Drop for ComApartmentGuard {
        fn drop(&mut self) {
            if self.should_uninit {
                unsafe {
                    CoUninitialize();
                }
            }
        }
    }

    struct ClipboardGuard;

    impl ClipboardGuard {
        fn open_with_retry() -> Option<Self> {
            for attempt in 0..6 {
                let opened = unsafe { OpenClipboard(HWND::default()) }.is_ok();
                if opened {
                    return Some(Self);
                }
                if attempt < 5 {
                    thread::sleep(Duration::from_millis(8));
                }
            }
            None
        }
    }

    impl Drop for ClipboardGuard {
        fn drop(&mut self) {
            unsafe {
                let _ = CloseClipboard();
            }
        }
    }

    struct GlobalLockGuard(HGLOBAL);

    impl Drop for GlobalLockGuard {
        fn drop(&mut self) {
            unsafe {
                let _ = GlobalUnlock(self.0);
            }
        }
    }

    pub fn get_cursor_pos() -> (i32, i32) {
        let mut pt = POINT::default();
        if unsafe { GetCursorPos(&mut pt) }.is_ok() {
            (pt.x, pt.y)
        } else {
            (0, 0)
        }
    }

    pub fn clamp_window_to_monitor(x: i32, y: i32, width: i32, height: i32) -> (i32, i32) {
        let hmon = unsafe { MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST) };
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if unsafe { GetMonitorInfoW(hmon, &mut info) }.as_bool() {
            let work = info.rcWork;
            clamp_rect_to_work_area(
                x,
                y,
                width,
                height,
                work.left,
                work.top,
                work.right,
                work.bottom,
                MONITOR_CLAMP_MARGIN_PX,
            )
        } else {
            (x, y)
        }
    }

    fn get_window_class_name(hwnd: HWND) -> String {
        if hwnd.0.is_null() {
            return String::new();
        }
        let mut buf = [0u16; 256];
        let len = unsafe { GetClassNameW(hwnd, &mut buf) };
        if len <= 0 {
            String::new()
        } else {
            String::from_utf16_lossy(&buf[..len as usize])
        }
    }

    fn get_window_process_name(hwnd: HWND) -> (u32, String) {
        if hwnd.0.is_null() {
            return (0, String::new());
        }
        let mut pid: u32 = 0;
        unsafe {
            let _ = GetWindowThreadProcessId(hwnd, Some(&mut pid));
        }
        if pid == 0 {
            return (0, String::new());
        }
        let Ok(handle) = (unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) })
        else {
            return (pid, String::new());
        };
        let _guard = HandleGuard(handle);

        let mut buf = [0u16; 512];
        let mut cap = buf.len() as u32;
        if unsafe {
            QueryFullProcessImageNameW(
                handle,
                PROCESS_NAME_WIN32,
                PWSTR(buf.as_mut_ptr()),
                &mut cap,
            )
        }
        .is_err()
            || cap == 0
        {
            return (pid, String::new());
        }

        let full_path = String::from_utf16_lossy(&buf[..cap as usize]);
        let basename = full_path
            .rsplit(['\\', '/'])
            .next()
            .unwrap_or(&full_path)
            .to_string();
        (pid, basename)
    }

    fn window_and_root_at_point(x: i32, y: i32) -> (HWND, HWND) {
        let hwnd = unsafe { WindowFromPoint(POINT { x, y }) };
        if hwnd.0.is_null() {
            return (HWND::default(), HWND::default());
        }
        let root = unsafe { GetAncestor(hwnd, GA_ROOT) };
        let effective_root = if root.0.is_null() { hwnd } else { root };
        (hwnd, effective_root)
    }

    fn is_hwnd_in_own_process(hwnd: HWND) -> bool {
        if hwnd.0.is_null() {
            return false;
        }
        let mut pid: u32 = 0;
        unsafe {
            let _ = GetWindowThreadProcessId(hwnd, Some(&mut pid));
        }
        pid != 0 && pid == std::process::id()
    }

    fn is_non_client_window_hit(hwnd: HWND, x: i32, y: i32) -> bool {
        if hwnd.0.is_null() {
            return false;
        }
        let lx = (x as i16 as u16) as usize;
        let ly = (y as i16 as u16) as usize;
        let packed_pt = LPARAM(((ly << 16) | lx) as isize);
        let mut hit_res: usize = 0;
        let ok = unsafe {
            SendMessageTimeoutW(
                hwnd,
                WM_NCHITTEST,
                WPARAM(0),
                packed_pt,
                SMTO_ABORTIFHUNG,
                25,
                Some(&mut hit_res),
            )
        };
        if ok.0 == 0 {
            return false;
        }
        is_non_client_hit_code(hit_res as isize)
    }

    fn collect_surface_for_hwnd(hwnd: HWND, non_client_hit: bool) -> WindowSurfaceInfo {
        if hwnd.0.is_null() {
            return WindowSurfaceInfo {
                non_client_hit,
                ..Default::default()
            };
        }

        let root = unsafe { GetAncestor(hwnd, GA_ROOT) };
        let effective_root = if root.0.is_null() { hwnd } else { root };
        let desktop = unsafe { GetDesktopWindow() };
        let (_, process_name) = get_window_process_name(hwnd);
        let target_class = get_window_class_name(hwnd);
        let root_class = get_window_class_name(effective_root);

        let mut ancestor_classes = Vec::new();
        let mut cur = hwnd;
        for _ in 0..16 {
            if cur == effective_root || cur.0.is_null() || cur == desktop {
                break;
            }
            let parent = unsafe { GetAncestor(cur, GA_PARENT) };
            if parent.0.is_null() || parent == cur || parent == desktop {
                break;
            }
            let cls = get_window_class_name(parent);
            if !cls.is_empty() {
                ancestor_classes.push(cls);
            }
            cur = parent;
        }

        WindowSurfaceInfo {
            process_name,
            target_class,
            root_class,
            ancestor_classes,
            non_client_hit,
        }
    }

    fn focused_or_foreground_hwnd() -> HWND {
        let fg = unsafe { GetForegroundWindow() };
        if fg.0.is_null() {
            return HWND::default();
        }
        let tid = unsafe { GetWindowThreadProcessId(fg, None) };
        if tid != 0 {
            let mut gui = GUITHREADINFO {
                cbSize: size_of::<GUITHREADINFO>() as u32,
                ..Default::default()
            };
            if unsafe { GetGUIThreadInfo(tid, &mut gui) }.is_ok() && !gui.hwndFocus.0.is_null() {
                return gui.hwndFocus;
            }
        }
        fg
    }

    pub(crate) fn capture_win32_edit_selection_from_hwnd(hwnd: HWND) -> Option<String> {
        if hwnd.0.is_null() {
            return None;
        }
        let cls = get_window_class_name(hwnd);
        if !cls.trim().eq_ignore_ascii_case("Edit") {
            return None;
        }

        let mut sel_start: u32 = 0;
        let mut sel_end: u32 = 0;
        let mut raw_sel: usize = 0;
        let ok = unsafe {
            SendMessageTimeoutW(
                hwnd,
                EM_GETSEL_MSG,
                WPARAM((&mut sel_start as *mut u32) as usize),
                LPARAM((&mut sel_end as *mut u32) as isize),
                SMTO_ABORTIFHUNG,
                30,
                Some(&mut raw_sel),
            )
        };
        if ok.0 == 0 {
            return None;
        }
        if sel_start == 0 && sel_end == 0 && raw_sel != 0 {
            sel_start = (raw_sel & 0xFFFF) as u32;
            sel_end = ((raw_sel >> 16) & 0xFFFF) as u32;
        }
        if sel_start == sel_end {
            return None;
        }

        let mut text_len: usize = 0;
        let len_ok = unsafe {
            SendMessageTimeoutW(
                hwnd,
                WM_GETTEXTLENGTH,
                WPARAM(0),
                LPARAM(0),
                SMTO_ABORTIFHUNG,
                30,
                Some(&mut text_len),
            )
        };
        if len_ok.0 == 0 || text_len == 0 {
            return None;
        }

        let capped_len = text_len.min(65_536);
        let mut buf = vec![0u16; capped_len + 1];
        let mut copied_units: usize = 0;
        let get_ok = unsafe {
            SendMessageTimeoutW(
                hwnd,
                WM_GETTEXT,
                WPARAM(buf.len()),
                LPARAM(buf.as_mut_ptr() as isize),
                SMTO_ABORTIFHUNG,
                50,
                Some(&mut copied_units),
            )
        };
        if get_ok.0 == 0 || copied_units == 0 {
            return None;
        }
        let valid_units = copied_units.min(buf.len());
        slice_utf16_selection(&buf[..valid_units], sel_start as usize, sel_end as usize)
    }

    fn classify_uia_control_type(control_type: UIA_CONTROLTYPE_ID) -> UiaControlRole {
        const NON_TEXT_CHROME: &[UIA_CONTROLTYPE_ID] = &[
            UIA_ScrollBarControlTypeId,
            UIA_ThumbControlTypeId,
            UIA_SliderControlTypeId,
            UIA_TitleBarControlTypeId,
            UIA_MenuBarControlTypeId,
            UIA_MenuControlTypeId,
            UIA_MenuItemControlTypeId,
            UIA_SeparatorControlTypeId,
        ];
        const ACTIVATION_ITEMS: &[UIA_CONTROLTYPE_ID] = &[
            UIA_ButtonControlTypeId,
            UIA_SplitButtonControlTypeId,
            UIA_CheckBoxControlTypeId,
            UIA_RadioButtonControlTypeId,
            UIA_TabItemControlTypeId,
            UIA_TreeItemControlTypeId,
            UIA_TreeControlTypeId,
            UIA_ToolBarControlTypeId,
            UIA_StatusBarControlTypeId,
            UIA_HeaderControlTypeId,
            UIA_HeaderItemControlTypeId,
            UIA_ListItemControlTypeId,
            UIA_DataItemControlTypeId,
        ];

        if NON_TEXT_CHROME.contains(&control_type) {
            UiaControlRole::NonTextChrome
        } else if ACTIVATION_ITEMS.contains(&control_type) {
            UiaControlRole::ActivationItem
        } else {
            UiaControlRole::TextOrContent
        }
    }

    fn inspect_uia_element_flags(elem: &IUIAutomationElement, probe: &mut ReadOnlySelectionProbe) {
        if let Ok(cls_bstr) = unsafe { elem.CurrentClassName() } {
            let cls = cls_bstr.to_string().to_ascii_lowercase();
            if cls.contains("xterm") {
                probe.is_terminal_input_proxy = true;
            }
            if cls.contains("docs-texteventtarget") {
                probe.is_canvas_clipboard_proxy = true;
            }
        }
    }

    /// Queries `UIA_TextPatternId` on `elem`. Returns:
    /// - `None` if `elem` does not implement `TextPattern`;
    /// - `Some(None)` if `elem` implements `TextPattern` and its current selection is empty;
    /// - `Some(Some(text))` if `elem` implements `TextPattern` with non-empty selected text.
    fn extract_text_pattern_from_element(elem: &IUIAutomationElement) -> Option<Option<String>> {
        let pattern_unk = unsafe { elem.GetCurrentPattern(UIA_TextPatternId) }.ok()?;
        let text_pattern: IUIAutomationTextPattern = pattern_unk.cast().ok()?;
        let ranges = unsafe { text_pattern.GetSelection() }.ok()?;
        let count = unsafe { ranges.Length() }.ok()?;
        if count <= 0 {
            return Some(None);
        }

        let mut parts = Vec::with_capacity(count as usize);
        for idx in 0..count {
            if let Ok(range) = unsafe { ranges.GetElement(idx) } {
                if let Ok(bstr) = unsafe { range.GetText(65_536) } {
                    let s = bstr.to_string();
                    if !s.is_empty() {
                        parts.push(s);
                    }
                }
            }
        }

        let joined = parts.join("\n");
        let trimmed = joined.trim();
        if trimmed.is_empty() {
            Some(None)
        } else {
            Some(Some(trimmed.to_string()))
        }
    }

    fn walk_uia_text_pattern(
        start: &IUIAutomationElement,
        walker: Option<&IUIAutomationTreeWalker>,
        probe: &mut ReadOnlySelectionProbe,
    ) {
        let origin_pid = unsafe { start.CurrentProcessId() }.ok();
        let mut current = start.clone();

        for depth in 0..7 {
            if depth > 0 {
                if let (Some(expected_pid), Ok(cur_pid)) =
                    (origin_pid, unsafe { current.CurrentProcessId() })
                {
                    if cur_pid != expected_pid {
                        break;
                    }
                }
                inspect_uia_element_flags(&current, probe);
            }

            if let Some(found) = extract_text_pattern_from_element(&current) {
                probe.supports_text_selection_pattern = true;
                if let Some(text) = found {
                    probe.selected_text = Some(text);
                    return;
                }
            }

            let Some(w) = walker else {
                break;
            };
            let Ok(parent) = (unsafe { w.GetParentElement(&current) }) else {
                break;
            };
            current = parent;
        }
    }

    fn run_uia_pass(
        automation: &IUIAutomation,
        point: Option<(i32, i32)>,
        probe: &mut ReadOnlySelectionProbe,
    ) {
        let walker = unsafe { automation.ControlViewWalker() }.ok();

        let point_elem =
            point.and_then(|(x, y)| unsafe { automation.ElementFromPoint(POINT { x, y }) }.ok());

        if let Some(ref elem) = point_elem {
            if let Ok(ct) = unsafe { elem.CurrentControlType() } {
                probe.point_control_role = classify_uia_control_type(ct);
            }
            inspect_uia_element_flags(elem, probe);
        }

        if let Ok(focused) = unsafe { automation.GetFocusedElement() } {
            inspect_uia_element_flags(&focused, probe);
            walk_uia_text_pattern(&focused, walker.as_ref(), probe);
            if probe.selected_text.is_some() {
                return;
            }
        }

        if let Some(ref elem) = point_elem {
            walk_uia_text_pattern(elem, walker.as_ref(), probe);
        }
    }

    fn probe_readonly_selection(
        point: Option<(i32, i32)>,
        target_hwnd: HWND,
        target_class: &str,
    ) -> ReadOnlySelectionProbe {
        let mut probe = ReadOnlySelectionProbe::default();

        if !target_hwnd.0.is_null() && target_class.trim().eq_ignore_ascii_case("Edit") {
            probe.supports_text_selection_pattern = true;
            probe.point_control_role = UiaControlRole::TextOrContent;
            if let Some(edit_text) = capture_win32_edit_selection_from_hwnd(target_hwnd) {
                probe.selected_text = Some(edit_text);
                return probe;
            }
        }

        let Ok(_com) = ComApartmentGuard::init() else {
            return probe;
        };
        let Ok(automation) = (unsafe {
            CoCreateInstance::<_, IUIAutomation>(&CUIAutomation8, None, CLSCTX_INPROC_SERVER)
                .or_else(|_| {
                    CoCreateInstance::<_, IUIAutomation>(&CUIAutomation, None, CLSCTX_INPROC_SERVER)
                })
        }) else {
            return probe;
        };

        // Bound cross-process UIA calls so an unresponsive target window cannot stall the consumer
        // thread for Windows' 20s default transaction timeout.
        if let Ok(uia2) = automation.cast::<IUIAutomation2>() {
            unsafe {
                let _ = uia2.SetConnectionTimeout(150);
                let _ = uia2.SetTransactionTimeout(250);
            }
        }

        run_uia_pass(&automation, point, &mut probe);

        // Chromium / Electron lazily initializes `AXMode::kWebContents` on the first UIA query;
        // retry once after a short 30ms warmup if a Chromium render host has not exposed patterns yet.
        if probe.selected_text.is_none()
            && !probe.supports_text_selection_pattern
            && target_class
                .trim()
                .eq_ignore_ascii_case("Chrome_RenderWidgetHostHWND")
        {
            thread::sleep(Duration::from_millis(30));
            run_uia_pass(&automation, point, &mut probe);
        }

        probe
    }

    pub fn capture_selected_text() -> Option<String> {
        let focus_hwnd = focused_or_foreground_hwnd();
        if !focus_hwnd.0.is_null() && is_hwnd_in_own_process(focus_hwnd) {
            return None;
        }
        let surface = collect_surface_for_hwnd(focus_hwnd, false);
        let policy = classify_window_surface(&surface);

        let cursor_pt = {
            let mut pt = POINT::default();
            if unsafe { GetCursorPos(&mut pt) }.is_ok() {
                Some((pt.x, pt.y))
            } else {
                None
            }
        };

        let probe = probe_readonly_selection(cursor_pt, focus_hwnd, &surface.target_class);
        if let Some(text) = probe
            .selected_text
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            return Some(text.to_string());
        }

        // Never send synthetic Ctrl+C to blocked Shell views, verified-only Explorer surfaces,
        // classic Win32 Edit boxes with an empty caret, or native Console/Terminal windows.
        if matches!(
            policy,
            SurfacePolicy::Blocked | SurfacePolicy::RequireVerifiedTextSelection
        ) {
            return None;
        }

        capture_via_clipboard_lossless()
    }

    fn capture_passive_selection_at(
        gesture: SelectionGesture,
        x: i32,
        y: i32,
    ) -> PassiveSelectionOutcome {
        let (target_hwnd, _) = window_and_root_at_point(x, y);
        if target_hwnd.0.is_null() || is_hwnd_in_own_process(target_hwnd) {
            return PassiveSelectionOutcome::Suppress;
        }
        let nc_hit = is_non_client_window_hit(target_hwnd, x, y);
        let surface = collect_surface_for_hwnd(target_hwnd, nc_hit);
        if classify_window_surface(&surface) == SurfacePolicy::Blocked {
            return PassiveSelectionOutcome::Suppress;
        }

        let probe = probe_readonly_selection(Some((x, y)), target_hwnd, &surface.target_class);
        resolve_passive_selection(gesture, &surface, &probe)
    }

    fn is_vk_down(vk: VIRTUAL_KEY) -> bool {
        let state = unsafe { GetAsyncKeyState(i32::from(vk.0)) };
        (state as u16 & 0x8000) != 0
    }

    fn key_input(vk: VIRTUAL_KEY, flags: KEYBD_EVENT_FLAGS) -> INPUT {
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: vk,
                    wScan: 0,
                    dwFlags: flags,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        }
    }

    fn send_ctrl_c() {
        // Skip synthetic Ctrl+C if a mouse button is currently held down.
        if is_vk_down(VK_LBUTTON) || is_vk_down(VK_RBUTTON) || is_vk_down(VK_MBUTTON) {
            return;
        }

        // Give user a short grace period if Alt/Win is physically still down (e.g. from Alt+D hotkey).
        if is_vk_down(VK_MENU)
            || is_vk_down(VK_LMENU)
            || is_vk_down(VK_RMENU)
            || is_vk_down(VK_LWIN)
            || is_vk_down(VK_RWIN)
        {
            thread::sleep(Duration::from_millis(40));
        }

        // Release any interfering modifier keys that are still logically held down.
        let mut release_inputs = Vec::with_capacity(6);
        for vk in [
            VK_LMENU, VK_RMENU, VK_LWIN, VK_RWIN, VK_LSHIFT, VK_RSHIFT, VK_SHIFT,
        ] {
            if is_vk_down(vk) {
                release_inputs.push(key_input(vk, KEYEVENTF_KEYUP));
            }
        }
        if !release_inputs.is_empty() {
            unsafe {
                let _ = SendInput(&release_inputs, size_of::<INPUT>() as i32);
            }
            thread::sleep(Duration::from_millis(8));
        }

        let copy_inputs = [
            key_input(VK_CONTROL, KEYBD_EVENT_FLAGS(0)),
            key_input(VK_C, KEYBD_EVENT_FLAGS(0)),
            key_input(VK_C, KEYEVENTF_KEYUP),
            key_input(VK_CONTROL, KEYEVENTF_KEYUP),
        ];
        unsafe {
            let _ = SendInput(&copy_inputs, size_of::<INPUT>() as i32);
        }
    }

    fn is_hglobal_snapshot_safe_format(format: u32) -> bool {
        if format == 0 {
            return false;
        }
        // Skip GDI/metafile handle formats and private/display owner formats whose handles are NOT
        // standalone HGLOBAL memory blocks; Windows automatically re-synthesizes CF_BITMAP from CF_DIB.
        if format == u32::from(CF_BITMAP.0)
            || format == u32::from(CF_METAFILEPICT.0)
            || format == u32::from(CF_ENHMETAFILE.0)
            || format == u32::from(CF_PALETTE.0)
        {
            return false;
        }
        if matches!(format, 0x0080..=0x008E | 0x0200..=0x02FF | 0x0300..=0x03FF) {
            return false;
        }
        true
    }

    fn read_unicode_from_open_clipboard() -> Option<String> {
        let format = u32::from(CF_UNICODETEXT.0);
        if unsafe { IsClipboardFormatAvailable(format) }.is_err() {
            return None;
        }
        let handle = unsafe { GetClipboardData(format) }.ok()?;
        let hglobal = HGLOBAL(handle.0);
        let ptr = unsafe { GlobalLock(hglobal) } as *const u16;
        if ptr.is_null() {
            return None;
        }
        let _lock = GlobalLockGuard(hglobal);

        let byte_size = unsafe { GlobalSize(hglobal) };
        let max_units = byte_size / size_of::<u16>();
        if max_units == 0 {
            return None;
        }
        let slice = unsafe { std::slice::from_raw_parts(ptr, max_units) };
        let len = slice.iter().position(|&c| c == 0).unwrap_or(slice.len());
        Some(String::from_utf16_lossy(&slice[..len]))
    }

    fn write_hglobal_format_to_open_clipboard(format: u32, bytes: &[u8]) {
        if bytes.is_empty() {
            return;
        }
        let Ok(hglobal) = (unsafe { GlobalAlloc(GMEM_MOVEABLE, bytes.len()) }) else {
            return;
        };
        let dst = unsafe { GlobalLock(hglobal) } as *mut u8;
        if dst.is_null() {
            unsafe {
                let _ = GlobalFree(hglobal);
            }
            return;
        }
        unsafe {
            copy_nonoverlapping(bytes.as_ptr(), dst, bytes.len());
            let _ = GlobalUnlock(hglobal);
        }
        if unsafe { SetClipboardData(format, HANDLE(hglobal.0)) }.is_err() {
            unsafe {
                let _ = GlobalFree(hglobal);
            }
        }
    }

    struct Win32ClipboardBackend {
        shell_idlist_fmt: u32,
        filename_w_fmt: u32,
        data_object_fmt: u32,
        ole_private_fmt: u32,
    }

    impl Win32ClipboardBackend {
        fn new() -> Self {
            let shell_idlist_fmt = unsafe { RegisterClipboardFormatW(w!("Shell IDList Array")) };
            let filename_w_fmt = unsafe { RegisterClipboardFormatW(w!("FileNameW")) };
            let data_object_fmt = unsafe { RegisterClipboardFormatW(w!("DataObject")) };
            let ole_private_fmt = unsafe { RegisterClipboardFormatW(w!("Ole Private Data")) };
            Self {
                shell_idlist_fmt,
                filename_w_fmt,
                data_object_fmt,
                ole_private_fmt,
            }
        }

        fn is_ole_transient_format(&self, fmt: u32) -> bool {
            (self.data_object_fmt != 0 && fmt == self.data_object_fmt)
                || (self.ole_private_fmt != 0 && fmt == self.ole_private_fmt)
        }
    }

    impl ClipboardBackend for Win32ClipboardBackend {
        fn sequence_number(&self) -> u32 {
            unsafe { GetClipboardSequenceNumber() }
        }

        fn snapshot(&mut self) -> ClipboardSnapshot {
            let Some(_guard) = ClipboardGuard::open_with_retry() else {
                return ClipboardSnapshot::default();
            };

            let fallback_unicode_text = read_unicode_from_open_clipboard();
            let mut items = Vec::new();
            let mut total_bytes: usize = 0;
            let mut complete = true;

            let mut fmt = unsafe { EnumClipboardFormats(0) };
            while fmt != 0 {
                // Skip GDI/handle-only formats and transient cross-process OLE pointer formats.
                if is_hglobal_snapshot_safe_format(fmt) && !self.is_ole_transient_format(fmt) {
                    if let Ok(handle) = unsafe { GetClipboardData(fmt) } {
                        let hglobal = HGLOBAL(handle.0);
                        let size = unsafe { GlobalSize(hglobal) };
                        if size > 0 {
                            if total_bytes.saturating_add(size) > MAX_CLIPBOARD_SNAPSHOT_BYTES {
                                complete = false;
                                break;
                            }
                            let ptr = unsafe { GlobalLock(hglobal) } as *const u8;
                            if ptr.is_null() {
                                complete = false;
                                break;
                            }
                            let _lock = GlobalLockGuard(hglobal);
                            let slice = unsafe { std::slice::from_raw_parts(ptr, size) };
                            items.push(ClipboardFormatItem {
                                format: fmt,
                                data: slice.to_vec(),
                            });
                            total_bytes += size;
                        }
                    }
                }
                fmt = unsafe { EnumClipboardFormats(fmt) };
            }

            ClipboardSnapshot {
                items,
                complete,
                fallback_unicode_text,
            }
        }

        fn trigger_copy(&mut self) {
            send_ctrl_c();
        }

        fn wait_next_tick(&mut self) {
            thread::sleep(Duration::from_millis(15));
        }

        fn has_file_drop(&mut self) -> bool {
            if unsafe { IsClipboardFormatAvailable(u32::from(CF_HDROP.0)) }.is_ok() {
                return true;
            }
            if self.shell_idlist_fmt != 0
                && unsafe { IsClipboardFormatAvailable(self.shell_idlist_fmt) }.is_ok()
            {
                return true;
            }
            if self.filename_w_fmt != 0
                && unsafe { IsClipboardFormatAvailable(self.filename_w_fmt) }.is_ok()
            {
                return true;
            }
            false
        }

        fn read_unicode_text(&mut self) -> Option<String> {
            let _guard = ClipboardGuard::open_with_retry()?;
            read_unicode_from_open_clipboard()
        }

        fn restore(&mut self, snapshot: &ClipboardSnapshot) {
            let Some(_guard) = ClipboardGuard::open_with_retry() else {
                return;
            };
            if snapshot.complete {
                if unsafe { EmptyClipboard() }.is_err() {
                    return;
                }
                for item in &snapshot.items {
                    write_hglobal_format_to_open_clipboard(item.format, &item.data);
                }
            } else if let Some(ref text) = snapshot.fallback_unicode_text {
                if unsafe { EmptyClipboard() }.is_err() {
                    return;
                }
                let utf16: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
                let byte_len = utf16.len() * size_of::<u16>();
                let raw_bytes =
                    unsafe { std::slice::from_raw_parts(utf16.as_ptr() as *const u8, byte_len) };
                write_hglobal_format_to_open_clipboard(u32::from(CF_UNICODETEXT.0), raw_bytes);
            }
        }
    }

    fn capture_via_clipboard_lossless() -> Option<String> {
        let mut backend = Win32ClipboardBackend::new();
        capture_via_clipboard_with(&mut backend)
    }

    pub fn apply_no_activate_style(hwnd_isize: isize) {
        if hwnd_isize == 0 {
            return;
        }
        let hwnd = HWND(hwnd_isize as *mut c_void);
        unsafe {
            let ex_style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
            let new_style =
                (ex_style | (WS_EX_NOACTIVATE.0 as isize) | (WS_EX_TOOLWINDOW.0 as isize))
                    & !(WS_EX_APPWINDOW.0 as isize);
            if new_style != ex_style {
                SetWindowLongPtrW(hwnd, GWL_EXSTYLE, new_style);
                let _ = SetWindowPos(
                    hwnd,
                    HWND::default(),
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
                );
            }
        }
    }

    /// Shows the popup window topmost without stealing keyboard focus from the active app.
    pub fn show_window_no_activate(hwnd_isize: isize) {
        if hwnd_isize == 0 {
            return;
        }
        let hwnd = HWND(hwnd_isize as *mut c_void);
        unsafe {
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            let _ = SetWindowPos(
                hwnd,
                HWND_TOPMOST,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
        }
    }

    /// Explicitly hides a Win32 popup shown via `SW_SHOWNOACTIVATE`.
    ///
    /// Note: `tao::Window::set_visible(false)` skips calling `ShowWindow(SW_HIDE)` if its
    /// internal `WindowFlags::VISIBLE` diff is empty (which happens when the window was shown
    /// directly via Win32 `ShowWindow(SW_SHOWNOACTIVATE)`). Calling `SW_HIDE` directly ensures
    /// the floating trigger always dismisses immediately.
    pub fn hide_window_no_activate(hwnd_isize: isize) {
        if hwnd_isize == 0 {
            return;
        }
        let hwnd = HWND(hwnd_isize as *mut c_void);
        unsafe {
            let _ = ShowWindow(hwnd, SW_HIDE);
        }
    }

    pub fn is_cursor_in_own_process(x: i32, y: i32) -> bool {
        let hwnd = unsafe { WindowFromPoint(POINT { x, y }) };
        is_hwnd_in_own_process(hwnd)
    }

    unsafe extern "system" fn low_level_mouse_proc(
        ncode: i32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        if ncode >= 0 {
            let msg = wparam.0 as u32;
            if msg == WM_LBUTTONDOWN
                || msg == WM_LBUTTONUP
                || msg == WM_RBUTTONDOWN
                || msg == WM_MOUSEWHEEL
            {
                let info = &*(lparam.0 as *const MSLLHOOKSTRUCT);
                let ev = RawMouseEvent {
                    msg,
                    x: info.pt.x,
                    y: info.pt.y,
                    tick_ms: info.time,
                };
                if let Some(lock) = MOUSE_SENDER.get() {
                    if let Ok(guard) = lock.try_lock() {
                        if let Some(tx) = guard.as_ref() {
                            let _ = tx.try_send(ev);
                        }
                    }
                }
            }
        }
        CallNextHookEx(HHOOK::default(), ncode, wparam, lparam)
    }

    pub fn start_mouse_selection_watcher(
        enabled: Arc<AtomicBool>,
        on_select: Box<dyn Fn(i32, i32, PassiveSelectionOutcome) + Send + Sync>,
        on_dismiss: Box<dyn Fn() + Send + Sync>,
    ) {
        let (tx, rx) = sync_channel::<RawMouseEvent>(256);
        let sender_slot = MOUSE_SENDER.get_or_init(|| Mutex::new(None));
        if let Ok(mut guard) = sender_slot.lock() {
            *guard = Some(tx);
        }

        // Consumer thread: runs gesture detection, surface/UIA verification & capture off the hook thread.
        let _ = thread::Builder::new()
            .name("gloss-mouse-consumer".to_string())
            .spawn(move || {
                let mut detector = SelectionGestureDetector::new();
                let mut monotonic_ms: u64 = 0;
                let mut prev_tick: Option<u32> = None;
                let mut pending_raw: Option<RawMouseEvent> = None;

                loop {
                    let raw = match pending_raw.take() {
                        Some(ev) => ev,
                        None => match rx.recv() {
                            Ok(ev) => ev,
                            Err(_) => break,
                        },
                    };

                    // Convert wrapping 32-bit Win32 tick count into monotonic u64 milliseconds.
                    let tick_ms = match prev_tick {
                        Some(prev) => {
                            let delta = raw.tick_ms.wrapping_sub(prev);
                            monotonic_ms = monotonic_ms.saturating_add(u64::from(delta));
                            prev_tick = Some(raw.tick_ms);
                            monotonic_ms
                        }
                        None => {
                            prev_tick = Some(raw.tick_ms);
                            monotonic_ms = u64::from(raw.tick_ms);
                            monotonic_ms
                        }
                    };

                    if !enabled.load(Ordering::Relaxed) {
                        detector.reset();
                        continue;
                    }

                    let (target_hwnd, root_hwnd) = window_and_root_at_point(raw.x, raw.y);
                    if target_hwnd.0.is_null() || is_hwnd_in_own_process(target_hwnd) {
                        detector.reset();
                        continue;
                    }

                    // Any click or scroll outside Gloss immediately dismisses an open trigger pill.
                    if matches!(raw.msg, WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MOUSEWHEEL) {
                        on_dismiss();
                    }

                    if matches!(raw.msg, WM_RBUTTONDOWN | WM_MOUSEWHEEL) {
                        detector.reset();
                        continue;
                    }

                    if is_non_client_window_hit(target_hwnd, raw.x, raw.y) {
                        detector.reset();
                        continue;
                    }

                    let event = match raw.msg {
                        WM_LBUTTONDOWN => MouseButtonEvent::LeftDown {
                            x: raw.x,
                            y: raw.y,
                            tick_ms,
                        },
                        WM_LBUTTONUP => MouseButtonEvent::LeftUp {
                            x: raw.x,
                            y: raw.y,
                            tick_ms,
                        },
                        _ => continue,
                    };

                    if let Some(gesture) = detector.feed_in_window(event, root_hwnd.0 as isize) {
                        let (gx, gy) = gesture.pos();

                        // Fast pre-check: skip the 25ms settle delay immediately on blocked Shell/Explorer views.
                        let quick_surface = collect_surface_for_hwnd(target_hwnd, false);
                        if classify_window_surface(&quick_surface) == SurfacePolicy::Blocked {
                            continue;
                        }

                        match rx.recv_timeout(Duration::from_millis(GESTURE_SETTLE_DELAY_MS)) {
                            Ok(next_ev) => {
                                pending_raw = Some(next_ev);
                                continue;
                            }
                            Err(RecvTimeoutError::Timeout) => {}
                            Err(RecvTimeoutError::Disconnected) => break,
                        }

                        let outcome = capture_passive_selection_at(gesture, gx, gy);
                        if outcome != PassiveSelectionOutcome::Suppress {
                            if let Ok(next_ev) = rx.try_recv() {
                                pending_raw = Some(next_ev);
                                continue;
                            }
                            on_select(gx, gy, outcome);
                        }
                    }
                }
            });

        // Dedicated OS thread installing WH_MOUSE_LL and pumping Win32 messages.
        let _ = thread::Builder::new()
            .name("gloss-mouse-hook".to_string())
            .spawn(move || unsafe {
                let Ok(hook) = SetWindowsHookExW(WH_MOUSE_LL, Some(low_level_mouse_proc), None, 0)
                else {
                    return;
                };
                let mut msg = MSG::default();
                while GetMessageW(&mut msg, HWND::default(), 0, 0).0 > 0 {
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
                let _ = UnhookWindowsHookEx(hook);
            });
    }
}

#[cfg(not(windows))]
mod win_impl {
    use super::*;

    pub fn get_cursor_pos() -> (i32, i32) {
        (0, 0)
    }

    pub fn clamp_window_to_monitor(x: i32, y: i32, _width: i32, _height: i32) -> (i32, i32) {
        (x, y)
    }

    pub fn capture_selected_text() -> Option<String> {
        None
    }

    pub fn apply_no_activate_style(_hwnd_isize: isize) {}

    pub fn show_window_no_activate(_hwnd_isize: isize) {}

    pub fn hide_window_no_activate(_hwnd_isize: isize) {}

    pub fn is_cursor_in_own_process(_x: i32, _y: i32) -> bool {
        false
    }

    pub fn start_mouse_selection_watcher(
        _enabled: Arc<AtomicBool>,
        _on_select: Box<dyn Fn(i32, i32, PassiveSelectionOutcome) + Send + Sync>,
        _on_dismiss: Box<dyn Fn() + Send + Sync>,
    ) {
    }
}

pub use win_impl::{
    apply_no_activate_style, capture_selected_text, clamp_window_to_monitor, get_cursor_pos,
    hide_window_no_activate, is_cursor_in_own_process, show_window_no_activate,
    start_mouse_selection_watcher,
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drag_meets_distance_and_duration_thresholds() {
        let mut detector = SelectionGestureDetector::new();
        assert_eq!(
            detector.feed(MouseButtonEvent::LeftDown {
                x: 100,
                y: 200,
                tick_ms: 1_000,
            }),
            None
        );
        // Exact boundary: dx = 16px, dt = 100ms
        assert_eq!(
            detector.feed(MouseButtonEvent::LeftUp {
                x: 116,
                y: 200,
                tick_ms: 1_100,
            }),
            Some(SelectionGesture::Drag { x: 116, y: 200 })
        );
    }

    #[test]
    fn drag_rejects_too_short_or_too_fast() {
        let mut detector = SelectionGestureDetector::new();
        // Too short (15px, 250ms)
        detector.feed(MouseButtonEvent::LeftDown {
            x: 100,
            y: 100,
            tick_ms: 1_000,
        });
        assert_eq!(
            detector.feed(MouseButtonEvent::LeftUp {
                x: 115,
                y: 100,
                tick_ms: 1_250,
            }),
            None
        );

        // Too fast (80px, 99ms)
        detector.feed(MouseButtonEvent::LeftDown {
            x: 200,
            y: 200,
            tick_ms: 2_000,
        });
        assert_eq!(
            detector.feed(MouseButtonEvent::LeftUp {
                x: 280,
                y: 200,
                tick_ms: 2_099,
            }),
            None
        );
    }

    #[test]
    fn diagonal_drag_uses_euclidean_distance() {
        let mut detector = SelectionGestureDetector::new();
        // dx = 12, dy = 11 => sqrt(144 + 121) = sqrt(265) > 16
        detector.feed(MouseButtonEvent::LeftDown {
            x: 50,
            y: 50,
            tick_ms: 500,
        });
        assert_eq!(
            detector.feed(MouseButtonEvent::LeftUp {
                x: 62,
                y: 61,
                tick_ms: 680,
            }),
            Some(SelectionGesture::Drag { x: 62, y: 61 })
        );
    }

    #[test]
    fn double_click_triggers_within_time_and_distance() {
        let mut detector = SelectionGestureDetector::new();
        detector.feed(MouseButtonEvent::LeftDown {
            x: 300,
            y: 400,
            tick_ms: 1_000,
        });
        assert_eq!(
            detector.feed(MouseButtonEvent::LeftUp {
                x: 300,
                y: 400,
                tick_ms: 1_040,
            }),
            None
        );
        detector.feed(MouseButtonEvent::LeftDown {
            x: 304,
            y: 404,
            tick_ms: 1_200,
        });
        // Within 420ms (1460 - 1040 = 420) and distance sqrt(16+16) <= 8
        assert_eq!(
            detector.feed(MouseButtonEvent::LeftUp {
                x: 304,
                y: 404,
                tick_ms: 1_460,
            }),
            Some(SelectionGesture::DoubleClick { x: 304, y: 404 })
        );
    }

    #[test]
    fn double_click_rejects_slow_or_far_second_click() {
        let mut detector = SelectionGestureDetector::new();
        detector.feed(MouseButtonEvent::LeftDown {
            x: 300,
            y: 400,
            tick_ms: 1_000,
        });
        detector.feed(MouseButtonEvent::LeftUp {
            x: 300,
            y: 400,
            tick_ms: 1_050,
        });

        // 421ms later -> too slow
        detector.feed(MouseButtonEvent::LeftDown {
            x: 300,
            y: 400,
            tick_ms: 1_450,
        });
        assert_eq!(
            detector.feed(MouseButtonEvent::LeftUp {
                x: 300,
                y: 400,
                tick_ms: 1_471,
            }),
            None
        );

        // 9px away within 100ms -> too far
        detector.feed(MouseButtonEvent::LeftDown {
            x: 309,
            y: 400,
            tick_ms: 1_520,
        });
        assert_eq!(
            detector.feed(MouseButtonEvent::LeftUp {
                x: 309,
                y: 400,
                tick_ms: 1_550,
            }),
            None
        );
    }

    #[test]
    fn drag_and_double_click_reset_last_up_preventing_chain_misfire() {
        let mut detector = SelectionGestureDetector::new();
        // Completed drag should not pair with a quick single click afterward.
        detector.feed(MouseButtonEvent::LeftDown {
            x: 100,
            y: 100,
            tick_ms: 1_000,
        });
        assert_eq!(
            detector.feed(MouseButtonEvent::LeftUp {
                x: 150,
                y: 100,
                tick_ms: 1_200,
            }),
            Some(SelectionGesture::Drag { x: 150, y: 100 })
        );
        detector.feed(MouseButtonEvent::LeftDown {
            x: 150,
            y: 100,
            tick_ms: 1_250,
        });
        assert_eq!(
            detector.feed(MouseButtonEvent::LeftUp {
                x: 150,
                y: 100,
                tick_ms: 1_280,
            }),
            None
        );

        // Completed double-click should not immediately fire again on a 3rd click.
        detector.feed(MouseButtonEvent::LeftDown {
            x: 150,
            y: 100,
            tick_ms: 1_320,
        });
        assert_eq!(
            detector.feed(MouseButtonEvent::LeftUp {
                x: 150,
                y: 100,
                tick_ms: 1_360,
            }),
            Some(SelectionGesture::DoubleClick { x: 150, y: 100 })
        );
        detector.feed(MouseButtonEvent::LeftDown {
            x: 150,
            y: 100,
            tick_ms: 1_400,
        });
        assert_eq!(
            detector.feed(MouseButtonEvent::LeftUp {
                x: 150,
                y: 100,
                tick_ms: 1_430,
            }),
            None
        );
    }

    #[test]
    fn reset_clears_pending_state() {
        let mut detector = SelectionGestureDetector::new();
        detector.feed(MouseButtonEvent::LeftDown {
            x: 10,
            y: 10,
            tick_ms: 100,
        });
        detector.feed(MouseButtonEvent::LeftUp {
            x: 10,
            y: 10,
            tick_ms: 120,
        });
        detector.reset();
        detector.feed(MouseButtonEvent::LeftDown {
            x: 10,
            y: 10,
            tick_ms: 200,
        });
        assert_eq!(
            detector.feed(MouseButtonEvent::LeftUp {
                x: 10,
                y: 10,
                tick_ms: 220,
            }),
            None
        );
    }

    #[test]
    fn clamp_rect_keeps_popup_within_primary_monitor() {
        // 1920x1040 work area (40px taskbar at bottom), 448x420 popup, 8px margin.
        let (x, y) = clamp_rect_to_work_area(1850, 950, 448, 420, 0, 0, 1920, 1040, 8);
        assert_eq!((x, y), (1920 - 8 - 448, 1040 - 8 - 420));

        // Top-left overflow clamps to margin.
        let (x2, y2) = clamp_rect_to_work_area(-20, -10, 40, 40, 0, 0, 1920, 1040, 8);
        assert_eq!((x2, y2), (8, 8));

        // Interior point stays unchanged.
        let (x3, y3) = clamp_rect_to_work_area(500, 300, 448, 420, 0, 0, 1920, 1040, 8);
        assert_eq!((x3, y3), (500, 300));
    }

    #[test]
    fn clamp_rect_handles_negative_multimonitor_coords() {
        // Left secondary monitor: [-2560, 0) x [0, 1400)
        let (x, y) = clamp_rect_to_work_area(-100, 1300, 448, 420, -2560, 0, 0, 1400, 8);
        assert_eq!((x, y), (-456, 1400 - 8 - 420));

        let (x2, y2) = clamp_rect_to_work_area(-2600, -50, 448, 420, -2560, 0, 0, 1400, 8);
        assert_eq!((x2, y2), (-2552, 8));
    }

    #[test]
    fn clamp_rect_handles_oversized_popup_without_panicking() {
        // Monitor smaller than popup -> snaps cleanly to work_left / work_top.
        let (x, y) = clamp_rect_to_work_area(500, 500, 800, 600, 100, 50, 400, 300, 8);
        assert_eq!((x, y), (100, 50));
    }

    #[test]
    fn cross_window_clicks_and_drags_do_not_misfire_as_selection() {
        let mut detector = SelectionGestureDetector::new();

        // Click 1 closes dialog (root 0x1001), Click 2 within 120ms hits underlying window (0x2002).
        detector.feed_in_window(
            MouseButtonEvent::LeftDown {
                x: 400,
                y: 300,
                tick_ms: 1_000,
            },
            0x1001,
        );
        assert_eq!(
            detector.feed_in_window(
                MouseButtonEvent::LeftUp {
                    x: 400,
                    y: 300,
                    tick_ms: 1_030,
                },
                0x1001,
            ),
            None
        );
        detector.feed_in_window(
            MouseButtonEvent::LeftDown {
                x: 402,
                y: 302,
                tick_ms: 1_120,
            },
            0x2002,
        );
        assert_eq!(
            detector.feed_in_window(
                MouseButtonEvent::LeftUp {
                    x: 402,
                    y: 302,
                    tick_ms: 1_150,
                },
                0x2002,
            ),
            None,
            "clicks across two different root windows must never combine into a double-click"
        );

        // Cross-window drag: down in 0x2002, released over 0x3003.
        detector.feed_in_window(
            MouseButtonEvent::LeftDown {
                x: 100,
                y: 100,
                tick_ms: 2_000,
            },
            0x2002,
        );
        assert_eq!(
            detector.feed_in_window(
                MouseButtonEvent::LeftUp {
                    x: 200,
                    y: 100,
                    tick_ms: 2_250,
                },
                0x3003,
            ),
            None,
            "pointer release in a different root window must not trigger drag selection"
        );
    }

    #[test]
    fn explorer_folder_double_click_and_file_drag_never_show_trigger_or_send_ctrl_c() {
        // 1. Windows 10/11 Explorer main file list (`CabinetWClass` -> `SHELLDLL_DefView` -> `DirectUIHWND`)
        let explorer_file_list = WindowSurfaceInfo {
            process_name: "explorer.exe".to_string(),
            target_class: "DirectUIHWND".to_string(),
            root_class: "CabinetWClass".to_string(),
            ancestor_classes: vec![
                "SHELLDLL_DefView".to_string(),
                "DUIViewWndClassName".to_string(),
                "ShellTabWindowClass".to_string(),
                "CabinetWClass".to_string(),
            ],
            non_client_hit: false,
        };
        assert_eq!(
            classify_window_surface(&explorer_file_list),
            SurfacePolicy::Blocked
        );

        let mut ctrl_c_called = false;
        let dbl_res = resolve_passive_selection_with(
            SelectionGesture::DoubleClick { x: 520, y: 340 },
            &explorer_file_list,
            &ReadOnlySelectionProbe {
                selected_text: None,
                supports_text_selection_pattern: false,
                point_control_role: UiaControlRole::ActivationItem,
                ..Default::default()
            },
            || {
                ctrl_c_called = true;
                Some("Documents".to_string())
            },
        );
        assert_eq!(dbl_res, None);
        assert!(
            !ctrl_c_called,
            "double-clicking a folder in Explorer must never send synthetic Ctrl+C"
        );

        // Marquee drag box-selecting files in Explorer
        let drag_res = resolve_passive_selection_with(
            SelectionGesture::Drag { x: 680, y: 460 },
            &explorer_file_list,
            &ReadOnlySelectionProbe::default(),
            || {
                ctrl_c_called = true;
                Some("report.pdf".to_string())
            },
        );
        assert_eq!(drag_res, None);
        assert!(!ctrl_c_called);

        // 2. Explorer left navigation folder tree (`SysTreeView32`)
        let explorer_tree = WindowSurfaceInfo {
            process_name: "explorer.exe".to_string(),
            target_class: "SysTreeView32".to_string(),
            root_class: "CabinetWClass".to_string(),
            ancestor_classes: vec![
                "NamespaceTreeControl".to_string(),
                "CabinetWClass".to_string(),
            ],
            non_client_hit: false,
        };
        assert_eq!(
            classify_window_surface(&explorer_tree),
            SurfacePolicy::Blocked
        );

        // 3. Common File Open/Save dialog (`#32770` hosting `DUIViewWndClassName` -> `SHELLDLL_DefView` -> `DirectUIHWND`)
        let common_file_dialog = WindowSurfaceInfo {
            process_name: "chrome.exe".to_string(),
            target_class: "DirectUIHWND".to_string(),
            root_class: "#32770".to_string(),
            ancestor_classes: vec![
                "SHELLDLL_DefView".to_string(),
                "DUIViewWndClassName".to_string(),
                "#32770".to_string(),
            ],
            non_client_hit: false,
        };
        assert_eq!(
            classify_window_surface(&common_file_dialog),
            SurfacePolicy::Blocked
        );
    }

    #[test]
    fn desktop_taskbar_and_window_chrome_never_misfire() {
        // Desktop icon double-click (`Progman` / `WorkerW` -> `SHELLDLL_DefView` -> `SysListView32`)
        for root in ["Progman", "WorkerW"] {
            let desktop = WindowSurfaceInfo {
                process_name: "explorer.exe".to_string(),
                target_class: "SysListView32".to_string(),
                root_class: root.to_string(),
                ancestor_classes: vec!["SHELLDLL_DefView".to_string(), root.to_string()],
                non_client_hit: false,
            };
            assert_eq!(classify_window_surface(&desktop), SurfacePolicy::Blocked);

            let mut fallback_called = false;
            assert_eq!(
                resolve_passive_selection_with(
                    SelectionGesture::DoubleClick { x: 80, y: 120 },
                    &desktop,
                    &ReadOnlySelectionProbe::default(),
                    || {
                        fallback_called = true;
                        Some("Recycle Bin".to_string())
                    },
                ),
                None
            );
            assert!(!fallback_called);
        }

        // Taskbar & tray surfaces
        for taskbar_class in [
            "Shell_TrayWnd",
            "Shell_SecondaryTrayWnd",
            "NotifyIconOverflowWindow",
            "TaskListThumbnailWnd",
            "MultitaskingViewFrame",
        ] {
            let taskbar = WindowSurfaceInfo {
                process_name: "explorer.exe".to_string(),
                target_class: "MSTaskListWClass".to_string(),
                root_class: taskbar_class.to_string(),
                ancestor_classes: vec![taskbar_class.to_string()],
                non_client_hit: false,
            };
            assert_eq!(classify_window_surface(&taskbar), SurfacePolicy::Blocked);
        }

        // Non-client hit codes: title bar (HTCAPTION=2), vertical scrollbar (HTVSCROLL=7),
        // maximize button (HTMAXBUTTON=9), resize border (HTBOTTOMRIGHT=17), close (HTCLOSE=20).
        for nc_code in [2isize, 3, 4, 5, 6, 7, 8, 9, 10, 15, 17, 18, 20, 21] {
            assert!(
                is_non_client_hit_code(nc_code),
                "expected hit code {nc_code} to be classified as non-client chrome"
            );
        }
        assert!(!is_non_client_hit_code(1)); // HTCLIENT

        let titlebar_drag = WindowSurfaceInfo {
            process_name: "notepad.exe".to_string(),
            target_class: "Notepad".to_string(),
            root_class: "Notepad".to_string(),
            ancestor_classes: Vec::new(),
            non_client_hit: true,
        };
        assert_eq!(
            classify_window_surface(&titlebar_drag),
            SurfacePolicy::Blocked
        );
    }

    #[test]
    fn explorer_address_bar_search_box_and_inline_rename_preserve_real_text_selection() {
        // 1. Inline F2 file rename (`Edit` child inside `DirectUIHWND` / `SHELLDLL_DefView` or Desktop)
        let explorer_rename_edit = WindowSurfaceInfo {
            process_name: "explorer.exe".to_string(),
            target_class: "Edit".to_string(),
            root_class: "CabinetWClass".to_string(),
            ancestor_classes: vec![
                "DirectUIHWND".to_string(),
                "SHELLDLL_DefView".to_string(),
                "CabinetWClass".to_string(),
            ],
            non_client_hit: false,
        };
        assert!(is_win32_text_edit_class("Edit"));
        assert!(is_win32_text_edit_class("RichEditD2DPT"));
        assert_eq!(
            classify_window_surface(&explorer_rename_edit),
            SurfacePolicy::RequireVerifiedTextSelection
        );

        // When real text is selected in rename Edit box -> allowed!
        let selected = resolve_passive_selection_with(
            SelectionGesture::DoubleClick { x: 400, y: 260 },
            &explorer_rename_edit,
            &ReadOnlySelectionProbe {
                selected_text: Some("release_notes".to_string()),
                supports_text_selection_pattern: true,
                point_control_role: UiaControlRole::TextOrContent,
                ..Default::default()
            },
            || unreachable!("must not call clipboard fallback on Edit"),
        );
        assert_eq!(selected.as_deref(), Some("release_notes"));

        // When rename Edit box has an empty caret (no selection) -> rejected without Ctrl+C!
        let mut fallback_called = false;
        let empty_edit = resolve_passive_selection_with(
            SelectionGesture::DoubleClick { x: 400, y: 260 },
            &explorer_rename_edit,
            &ReadOnlySelectionProbe {
                selected_text: None,
                supports_text_selection_pattern: true,
                point_control_role: UiaControlRole::TextOrContent,
                ..Default::default()
            },
            || {
                fallback_called = true;
                Some("stale".to_string())
            },
        );
        assert_eq!(empty_edit, None);
        assert!(!fallback_called);

        // 2. Win11 Explorer XAML top bar (`DesktopChildSiteBridge` / `InputSiteWindowClass`):
        //    - Address bar / search box with UIA TextPattern selection -> allowed;
        //    - Tab or command-bar button double-click with empty selection -> blocked without Ctrl+C.
        let win11_explorer_xaml = WindowSurfaceInfo {
            process_name: "explorer.exe".to_string(),
            target_class: "Microsoft.UI.Content.DesktopChildSiteBridge".to_string(),
            root_class: "CabinetWClass".to_string(),
            ancestor_classes: vec!["CabinetWClass".to_string()],
            non_client_hit: false,
        };
        assert_eq!(
            classify_window_surface(&win11_explorer_xaml),
            SurfacePolicy::RequireVerifiedTextSelection
        );

        assert_eq!(
            resolve_passive_selection_with(
                SelectionGesture::Drag { x: 350, y: 65 },
                &win11_explorer_xaml,
                &ReadOnlySelectionProbe {
                    selected_text: Some("workspace/gloss".to_string()),
                    supports_text_selection_pattern: true,
                    point_control_role: UiaControlRole::TextOrContent,
                    ..Default::default()
                },
                || unreachable!(),
            )
            .as_deref(),
            Some("workspace/gloss")
        );

        let mut xaml_btn_ctrl_c = false;
        assert_eq!(
            resolve_passive_selection_with(
                SelectionGesture::DoubleClick { x: 180, y: 24 },
                &win11_explorer_xaml,
                &ReadOnlySelectionProbe {
                    selected_text: None,
                    supports_text_selection_pattern: false,
                    point_control_role: UiaControlRole::ActivationItem,
                    ..Default::default()
                },
                || {
                    xaml_btn_ctrl_c = true;
                    Some("Tab".to_string())
                },
            ),
            None
        );
        assert!(!xaml_btn_ctrl_c);
    }

    #[test]
    fn normal_apps_preserve_drag_and_double_click_while_blocking_empty_or_control_misfires() {
        let browser = WindowSurfaceInfo {
            process_name: "msedge.exe".to_string(),
            target_class: "Chrome_RenderWidgetHostHWND".to_string(),
            root_class: "Chrome_WidgetWin_1".to_string(),
            ancestor_classes: vec![
                "Chrome_WidgetWin_0".to_string(),
                "Chrome_WidgetWin_1".to_string(),
            ],
            non_client_hit: false,
        };
        assert_eq!(
            classify_window_surface(&browser),
            SurfacePolicy::StandardClient
        );

        // 1. Browser / editor UIA TextPattern selection succeeds without touching clipboard.
        assert_eq!(
            resolve_passive_selection_with(
                SelectionGesture::DoubleClick { x: 420, y: 310 },
                &browser,
                &ReadOnlySelectionProbe {
                    selected_text: Some("  ephemeral  ".to_string()),
                    supports_text_selection_pattern: true,
                    point_control_role: UiaControlRole::TextOrContent,
                    ..Default::default()
                },
                || unreachable!("UIA hit must not fall back to clipboard"),
            )
            .as_deref(),
            Some("ephemeral")
        );

        // 2. Authoritative empty UIA TextPattern (e.g. double-clicking blank margin on webpage
        //    or blank line in VS Code) must NOT send Ctrl+C (avoids copying whole unselected line!).
        let mut empty_doc_ctrl_c = false;
        assert_eq!(
            resolve_passive_selection_with(
                SelectionGesture::DoubleClick { x: 700, y: 500 },
                &browser,
                &ReadOnlySelectionProbe {
                    selected_text: None,
                    supports_text_selection_pattern: true,
                    point_control_role: UiaControlRole::TextOrContent,
                    ..Default::default()
                },
                || {
                    empty_doc_ctrl_c = true;
                    Some("entire unselected editor line".to_string())
                },
            ),
            None
        );
        assert!(!empty_doc_ctrl_c);

        // 3. Dragging custom scrollbar / splitter (`NonTextChrome`) or double-clicking sidebar
        //    tree item / button (`ActivationItem`) must NOT re-trigger even if old selection exists.
        assert_eq!(
            resolve_passive_selection_with(
                SelectionGesture::Drag { x: 1910, y: 600 },
                &browser,
                &ReadOnlySelectionProbe {
                    selected_text: Some("previously selected paragraph".to_string()),
                    supports_text_selection_pattern: true,
                    point_control_role: UiaControlRole::NonTextChrome,
                    ..Default::default()
                },
                || unreachable!(),
            ),
            None
        );
        assert_eq!(
            resolve_passive_selection_with(
                SelectionGesture::DoubleClick { x: 120, y: 240 },
                &browser,
                &ReadOnlySelectionProbe {
                    selected_text: None,
                    supports_text_selection_pattern: false,
                    point_control_role: UiaControlRole::ActivationItem,
                    ..Default::default()
                },
                || panic!("double-clicking sidebar tree/button must not send Ctrl+C"),
            ),
            None
        );

        // 4. Terminals (`WindowsTerminal` and embedded `xterm-helper-textarea`) never send passive Ctrl+C.
        let win_terminal = WindowSurfaceInfo {
            process_name: "WindowsTerminal.exe".to_string(),
            target_class: "CASCADIA_HOSTING_WINDOW_CLASS".to_string(),
            root_class: "CASCADIA_HOSTING_WINDOW_CLASS".to_string(),
            ancestor_classes: Vec::new(),
            non_client_hit: false,
        };
        assert_eq!(
            classify_window_surface(&win_terminal),
            SurfacePolicy::RequireVerifiedTextSelection
        );
        assert_eq!(
            resolve_passive_selection_with(
                SelectionGesture::Drag { x: 300, y: 200 },
                &win_terminal,
                &ReadOnlySelectionProbe {
                    selected_text: Some("cargo test --lib".to_string()),
                    supports_text_selection_pattern: true,
                    point_control_role: UiaControlRole::TextOrContent,
                    ..Default::default()
                },
                || unreachable!(),
            )
            .as_deref(),
            Some("cargo test --lib")
        );
        assert_eq!(
            resolve_passive_selection_with(
                SelectionGesture::DoubleClick { x: 300, y: 200 },
                &browser,
                &ReadOnlySelectionProbe {
                    selected_text: None,
                    supports_text_selection_pattern: true,
                    point_control_role: UiaControlRole::TextOrContent,
                    is_terminal_input_proxy: true,
                    is_canvas_clipboard_proxy: false,
                },
                || panic!("must never send passive Ctrl+C to xterm-helper-textarea"),
            ),
            None
        );

        // 5. Non-UIA app (e.g. SumatraPDF / custom DirectUI canvas without TextPattern) allows
        //    showing the floating trigger WITHOUT passive Ctrl+C, deferring clipboard capture
        //    until the user explicitly clicks the floating trigger.
        let pdf_viewer = WindowSurfaceInfo {
            process_name: "SumatraPDF.exe".to_string(),
            target_class: "SUMATRA_PDF_CANVAS".to_string(),
            root_class: "SUMATRA_PDF_FRAME".to_string(),
            ancestor_classes: vec!["SUMATRA_PDF_FRAME".to_string()],
            non_client_hit: false,
        };
        assert_eq!(
            resolve_passive_selection(
                SelectionGesture::Drag { x: 500, y: 400 },
                &pdf_viewer,
                &ReadOnlySelectionProbe {
                    selected_text: None,
                    supports_text_selection_pattern: false,
                    point_control_role: UiaControlRole::TextOrContent,
                    ..Default::default()
                },
            ),
            PassiveSelectionOutcome::UnverifiedAllowTrigger
        );
    }

    type FakeCopyHandler =
        Box<dyn FnMut(&mut u32, &mut Vec<ClipboardFormatItem>, &mut bool, &mut Option<String>)>;

    struct FakeClipboard {
        seq: u32,
        formats: Vec<ClipboardFormatItem>,
        snapshot_complete: bool,
        copy_calls: usize,
        file_drop: bool,
        unicode_text: Option<String>,
        on_copy: Option<FakeCopyHandler>,
    }

    impl ClipboardBackend for FakeClipboard {
        fn sequence_number(&self) -> u32 {
            self.seq
        }

        fn snapshot(&mut self) -> ClipboardSnapshot {
            ClipboardSnapshot {
                items: if self.snapshot_complete {
                    self.formats.clone()
                } else {
                    Vec::new()
                },
                complete: self.snapshot_complete,
                fallback_unicode_text: self.unicode_text.clone(),
            }
        }

        fn trigger_copy(&mut self) {
            self.copy_calls += 1;
            if let Some(mut cb) = self.on_copy.take() {
                cb(
                    &mut self.seq,
                    &mut self.formats,
                    &mut self.file_drop,
                    &mut self.unicode_text,
                );
                self.on_copy = Some(cb);
            }
        }

        fn wait_next_tick(&mut self) {}

        fn has_file_drop(&mut self) -> bool {
            self.file_drop
        }

        fn read_unicode_text(&mut self) -> Option<String> {
            self.unicode_text.clone()
        }

        fn restore(&mut self, snapshot: &ClipboardSnapshot) {
            if snapshot.complete {
                self.formats = snapshot.items.clone();
                self.file_drop = self.formats.iter().any(|item| item.format == 15);
                self.unicode_text = snapshot.fallback_unicode_text.clone();
            } else if let Some(text) = &snapshot.fallback_unicode_text {
                self.formats = vec![ClipboardFormatItem {
                    format: 13,
                    data: text.as_bytes().to_vec(),
                }];
                self.file_drop = false;
                self.unicode_text = Some(text.clone());
            }
        }
    }

    #[test]
    fn clipboard_capture_rejects_cf_hdrop_files_and_losslessly_restores_all_formats() {
        // Case 1: User had an image (CF_DIB = 8) on clipboard; Ctrl+C in a file manager copies
        // a folder (`CF_HDROP` = 15) along with synthesized path text. Must reject (return None)
        // AND restore the original image bytes untouched!
        let original_dib = vec![0x42, 0x4D, 0x10, 0x20, 0x30];
        let mut file_copy_cb = FakeClipboard {
            seq: 10,
            formats: vec![ClipboardFormatItem {
                format: 8,
                data: original_dib.clone(),
            }],
            snapshot_complete: true,
            copy_calls: 0,
            file_drop: false,
            unicode_text: None,
            on_copy: Some(Box::new(|seq, formats, file_drop, unicode_text| {
                *seq += 1;
                *formats = vec![
                    ClipboardFormatItem {
                        format: 15, // CF_HDROP
                        data: vec![1, 2, 3, 4],
                    },
                    ClipboardFormatItem {
                        format: 13, // CF_UNICODETEXT
                        data: b"D:\\Projects\\gloss".to_vec(),
                    },
                ];
                *file_drop = true;
                *unicode_text = Some("D:\\Projects\\gloss".to_string());
            })),
        };

        let res = capture_via_clipboard_with(&mut file_copy_cb);
        assert_eq!(
            res, None,
            "CF_HDROP file copy must never be treated as selected text"
        );
        assert_eq!(
            file_copy_cb.formats,
            vec![ClipboardFormatItem {
                format: 8,
                data: original_dib
            }],
            "original non-text clipboard format (e.g. screenshot CF_DIB) must be restored"
        );
        assert!(!file_copy_cb.file_drop);
        assert_eq!(file_copy_cb.unicode_text, None);

        // Case 2: Originally empty clipboard -> valid text copy returns text AND restores empty clipboard.
        let mut empty_cb = FakeClipboard {
            seq: 20,
            formats: Vec::new(),
            snapshot_complete: true,
            copy_calls: 0,
            file_drop: false,
            unicode_text: None,
            on_copy: Some(Box::new(|seq, formats, file_drop, unicode_text| {
                *seq += 1;
                *formats = vec![ClipboardFormatItem {
                    format: 13,
                    data: b"Serendipity".to_vec(),
                }];
                *file_drop = false;
                *unicode_text = Some("  Serendipity  ".to_string());
            })),
        };

        let text_res = capture_via_clipboard_with(&mut empty_cb);
        assert_eq!(text_res.as_deref(), Some("Serendipity"));
        assert!(
            empty_cb.formats.is_empty() && empty_cb.unicode_text.is_none(),
            "originally empty clipboard must be restored to empty after lossless capture"
        );
    }

    #[test]
    fn passive_mouse_path_never_sends_ctrl_c_and_protects_terminals_rdp_and_vms() {
        for proc_name in [
            "alacritty.exe",
            "wezterm-gui.exe",
            "kitty.exe",
            "tabby.exe",
            "hyper.exe",
            "mstsc.exe",
            "vmware.exe",
            "VirtualBoxVM.exe",
            "parsecd.exe",
            "sunshine.exe",
            "moonlight.exe",
        ] {
            let surface = WindowSurfaceInfo {
                process_name: proc_name.to_string(),
                target_class: "ClientWnd".to_string(),
                root_class: "HostFrame".to_string(),
                ancestor_classes: vec!["HostFrame".to_string()],
                non_client_hit: false,
            };
            assert_eq!(
                classify_window_surface(&surface),
                SurfacePolicy::RequireVerifiedTextSelection,
                "{proc_name} must require verified read-only selection and never receive synthetic Ctrl+C"
            );

            let mut clipboard_calls = 0usize;
            let res = resolve_passive_selection_with(
                SelectionGesture::DoubleClick { x: 300, y: 200 },
                &surface,
                &ReadOnlySelectionProbe {
                    selected_text: None,
                    supports_text_selection_pattern: false,
                    point_control_role: UiaControlRole::TextOrContent,
                    ..Default::default()
                },
                || {
                    clipboard_calls += 1;
                    Some("injected".to_string())
                },
            );
            assert_eq!(res, None);
            assert_eq!(
                clipboard_calls, 0,
                "passive gesture in {proc_name} must make 0 clipboard/Ctrl+C calls"
            );
            assert_eq!(
                resolve_passive_selection(
                    SelectionGesture::DoubleClick { x: 300, y: 200 },
                    &surface,
                    &ReadOnlySelectionProbe {
                        selected_text: None,
                        supports_text_selection_pattern: false,
                        point_control_role: UiaControlRole::TextOrContent,
                        ..Default::default()
                    },
                ),
                PassiveSelectionOutcome::Suppress,
                "{proc_name} without UIA TextPattern must suppress blind trigger"
            );
            assert_eq!(
                resolve_passive_selection(
                    SelectionGesture::Drag { x: 300, y: 200 },
                    &surface,
                    &ReadOnlySelectionProbe {
                        selected_text: Some("ping 127.0.0.1".to_string()),
                        supports_text_selection_pattern: true,
                        point_control_role: UiaControlRole::TextOrContent,
                        ..Default::default()
                    },
                ),
                PassiveSelectionOutcome::VerifiedText("ping 127.0.0.1".to_string()),
                "{proc_name} with verified UIA TextPattern selection still works seamlessly"
            );
        }

        // Even on a normal non-UIA app (e.g. SumatraPDF), passive mouse gestures must make
        // 0 synthetic Ctrl+C calls (clipboard capture is deferred until user clicks the pill).
        let pdf_viewer = WindowSurfaceInfo {
            process_name: "SumatraPDF.exe".to_string(),
            target_class: "SUMATRA_PDF_CANVAS".to_string(),
            root_class: "SUMATRA_PDF_FRAME".to_string(),
            ancestor_classes: vec!["SUMATRA_PDF_FRAME".to_string()],
            non_client_hit: false,
        };
        let mut passive_clipboard_calls = 0usize;
        let _ = resolve_passive_selection_with(
            SelectionGesture::Drag { x: 500, y: 400 },
            &pdf_viewer,
            &ReadOnlySelectionProbe {
                selected_text: None,
                supports_text_selection_pattern: false,
                point_control_role: UiaControlRole::TextOrContent,
                ..Default::default()
            },
            || {
                passive_clipboard_calls += 1;
                Some("Zero-cost abstractions".to_string())
            },
        );
        assert_eq!(
            passive_clipboard_calls, 0,
            "passive mouse gesture on non-UIA surface must never send synthetic Ctrl+C"
        );
        assert_eq!(
            resolve_passive_selection(
                SelectionGesture::Drag { x: 500, y: 400 },
                &pdf_viewer,
                &ReadOnlySelectionProbe {
                    selected_text: None,
                    supports_text_selection_pattern: false,
                    point_control_role: UiaControlRole::TextOrContent,
                    ..Default::default()
                },
            ),
            PassiveSelectionOutcome::UnverifiedAllowTrigger
        );
    }

    #[test]
    fn clipboard_capture_aborts_without_ctrl_c_when_snapshot_is_incomplete_or_oversized() {
        // Simulates a >16 MiB 1440p/4K screenshot on the clipboard (`snapshot_complete == false`,
        // `unicode_text == None`). `capture_via_clipboard_with` must abort immediately without
        // sending `Ctrl+C` so the user's screenshot survives intact.
        let large_screenshot_dib = vec![0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A];
        let mut oversized_cb = FakeClipboard {
            seq: 42,
            formats: vec![ClipboardFormatItem {
                format: 8, // CF_DIB
                data: large_screenshot_dib.clone(),
            }],
            snapshot_complete: false,
            copy_calls: 0,
            file_drop: false,
            unicode_text: None,
            on_copy: Some(Box::new(|seq, formats, file_drop, unicode_text| {
                *seq += 1;
                *formats = vec![ClipboardFormatItem {
                    format: 13,
                    data: b"clobbered screenshot!".to_vec(),
                }];
                *file_drop = false;
                *unicode_text = Some("clobbered screenshot!".to_string());
            })),
        };

        let res = capture_via_clipboard_with(&mut oversized_cb);
        assert_eq!(
            res, None,
            "incomplete/oversized clipboard snapshot must abort clipboard fallback"
        );
        assert_eq!(
            oversized_cb.copy_calls, 0,
            "send_ctrl_c must not be called when clipboard snapshot is incomplete"
        );
        assert_eq!(
            oversized_cb.formats,
            vec![ClipboardFormatItem {
                format: 8,
                data: large_screenshot_dib
            }],
            "user's large screenshot must survive untouched when snapshot is incomplete"
        );
    }

    #[cfg(windows)]
    #[test]
    fn win32_message_only_edit_hwnd_reads_non_empty_selection_without_clipboard() {
        use windows::core::w;
        use windows::Win32::Foundation::{LPARAM, WPARAM};
        use windows::Win32::UI::WindowsAndMessaging::{
            CreateWindowExW, DestroyWindow, SendMessageW, HWND_MESSAGE, WINDOW_EX_STYLE, WS_CHILD,
        };

        const EM_SETSEL_MSG: u32 = 0x00B1;

        let hwnd = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("Edit"),
                w!("folder_alpha_beta"),
                WS_CHILD,
                0,
                0,
                120,
                24,
                HWND_MESSAGE,
                None,
                None,
                None,
            )
        }
        .expect("create invisible message-only Edit control");

        // Collapsed caret [7..7) -> no selected text
        unsafe {
            let _ = SendMessageW(hwnd, EM_SETSEL_MSG, WPARAM(7), LPARAM(7));
        }
        assert_eq!(win_impl::capture_win32_edit_selection_from_hwnd(hwnd), None);

        // Select "alpha" [7..12) -> returns exact selected slice without touching clipboard
        unsafe {
            let _ = SendMessageW(hwnd, EM_SETSEL_MSG, WPARAM(7), LPARAM(12));
        }
        assert_eq!(
            win_impl::capture_win32_edit_selection_from_hwnd(hwnd).as_deref(),
            Some("alpha")
        );

        unsafe {
            let _ = DestroyWindow(hwnd);
        }
    }
}
