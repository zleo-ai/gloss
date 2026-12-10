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

    /// Feeds one mouse event and returns `Some(SelectionGesture)` when a drag or double-click
    /// selection completes.
    pub fn feed(&mut self, event: MouseButtonEvent) -> Option<SelectionGesture> {
        match event {
            MouseButtonEvent::LeftDown { x, y, tick_ms } => {
                self.down = Some(PointerPoint { x, y, tick_ms });
                None
            }
            MouseButtonEvent::LeftUp { x, y, tick_ms } => {
                let min_drag_sq = i64::from(DRAG_MIN_DISTANCE_PX) * i64::from(DRAG_MIN_DISTANCE_PX);
                if let Some(down) = self.down.take() {
                    let dt = tick_ms.saturating_sub(down.tick_ms);
                    let dist_sq = squared_distance(down.x, down.y, x, y);
                    if dist_sq >= min_drag_sq && dt >= DRAG_MIN_DURATION_MS {
                        self.last_up = None;
                        return Some(SelectionGesture::Drag { x, y });
                    }
                }

                let max_dbl_sq =
                    i64::from(DOUBLE_CLICK_MAX_DISTANCE_PX) * i64::from(DOUBLE_CLICK_MAX_DISTANCE_PX);
                if let Some(prev) = self.last_up {
                    let dt = tick_ms.saturating_sub(prev.tick_ms);
                    let dist_sq = squared_distance(prev.x, prev.y, x, y);
                    if dt <= DOUBLE_CLICK_MAX_INTERVAL_MS && dist_sq <= max_dbl_sq {
                        self.last_up = None;
                        return Some(SelectionGesture::DoubleClick { x, y });
                    }
                }

                self.last_up = Some(PointerPoint { x, y, tick_ms });
                None
            }
        }
    }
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

/// Pure point-in-rectangle check using half-open `[left, right) x [top, bottom)` bounds.
pub fn point_in_rect(x: i32, y: i32, left: i32, top: i32, right: i32, bottom: i32) -> bool {
    x >= left && x < right && y >= top && y < bottom
}

/// Which surface the cursor is currently positioned over.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CursorHit {
    Trigger,
    Main,
    Outside,
}

/// Platform-neutral mouse action fed into [`MouseWatcherState`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RawMouseAction {
    LeftDown,
    LeftUp,
    RightDown,
    Wheel,
}

/// High-level action produced by [`MouseWatcherState`] for the application shell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MouseWatcherEffect {
    HoldTrigger,
    ClickTrigger,
    ShowTrigger { x: i32, y: i32 },
    DismissTrigger(&'static str),
}

/// Callbacks wired into [`start_mouse_selection_watcher`].
pub struct MouseWatcherCallbacks {
    pub on_select: Box<dyn Fn(i32, i32) + Send + Sync>,
    pub on_trigger_hold: Box<dyn Fn() + Send + Sync>,
    pub on_trigger_click: Box<dyn Fn() + Send + Sync>,
    pub on_dismiss: Box<dyn Fn(&'static str) + Send + Sync>,
}

/// Pure, OS-free state machine coordinating selection detection, trigger-pill clicks,
/// and outside-click dismissal.
#[derive(Debug, Default, Clone)]
pub struct MouseWatcherState {
    detector: SelectionGestureDetector,
    trigger_pressed: bool,
}

impl MouseWatcherState {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn reset(&mut self) {
        self.detector.reset();
        self.trigger_pressed = false;
    }

    pub fn handle(
        &mut self,
        action: RawMouseAction,
        hit: CursorHit,
        x: i32,
        y: i32,
        tick_ms: u64,
    ) -> Option<MouseWatcherEffect> {
        match hit {
            CursorHit::Trigger => match action {
                RawMouseAction::LeftDown => {
                    self.trigger_pressed = true;
                    self.detector.reset();
                    Some(MouseWatcherEffect::HoldTrigger)
                }
                RawMouseAction::LeftUp => {
                    self.detector.reset();
                    if self.trigger_pressed {
                        self.trigger_pressed = false;
                        Some(MouseWatcherEffect::ClickTrigger)
                    } else {
                        None
                    }
                }
                RawMouseAction::RightDown => {
                    self.trigger_pressed = false;
                    self.detector.reset();
                    Some(MouseWatcherEffect::DismissTrigger("trigger_right_click"))
                }
                RawMouseAction::Wheel => {
                    self.trigger_pressed = false;
                    self.detector.reset();
                    Some(MouseWatcherEffect::DismissTrigger("trigger_wheel"))
                }
            },
            CursorHit::Main => match action {
                RawMouseAction::LeftDown => {
                    self.trigger_pressed = false;
                    self.detector.reset();
                    Some(MouseWatcherEffect::DismissTrigger("main_left_down"))
                }
                RawMouseAction::RightDown => {
                    self.trigger_pressed = false;
                    self.detector.reset();
                    Some(MouseWatcherEffect::DismissTrigger("main_right_down"))
                }
                RawMouseAction::LeftUp => {
                    self.detector.reset();
                    if self.trigger_pressed {
                        self.trigger_pressed = false;
                        Some(MouseWatcherEffect::DismissTrigger(
                            "trigger_click_cancelled",
                        ))
                    } else {
                        None
                    }
                }
                RawMouseAction::Wheel => {
                    self.trigger_pressed = false;
                    self.detector.reset();
                    None
                }
            },
            CursorHit::Outside => match action {
                RawMouseAction::LeftDown => {
                    self.trigger_pressed = false;
                    let _ = self
                        .detector
                        .feed(MouseButtonEvent::LeftDown { x, y, tick_ms });
                    Some(MouseWatcherEffect::DismissTrigger("outside_left_down"))
                }
                RawMouseAction::LeftUp => {
                    if self.trigger_pressed {
                        self.trigger_pressed = false;
                        self.detector.reset();
                        return Some(MouseWatcherEffect::DismissTrigger(
                            "trigger_click_cancelled",
                        ));
                    }
                    self.detector
                        .feed(MouseButtonEvent::LeftUp { x, y, tick_ms })
                        .map(|gesture| {
                            let (gx, gy) = gesture.pos();
                            MouseWatcherEffect::ShowTrigger { x: gx, y: gy }
                        })
                }
                RawMouseAction::RightDown => {
                    self.trigger_pressed = false;
                    self.detector.reset();
                    Some(MouseWatcherEffect::DismissTrigger("outside_right_down"))
                }
                RawMouseAction::Wheel => {
                    self.trigger_pressed = false;
                    self.detector.reset();
                    Some(MouseWatcherEffect::DismissTrigger("outside_wheel"))
                }
            },
        }
    }
}

#[cfg(windows)]
mod win_impl {
    use super::*;
    use std::ffi::c_void;
    use std::mem::size_of;
    use std::ptr::copy_nonoverlapping;
    use std::sync::{
        atomic::AtomicIsize,
        mpsc::{sync_channel, SyncSender},
        Mutex, OnceLock,
    };
    use std::thread;
    use std::time::Duration;

    use windows::core::Interface;
    use windows::Win32::Foundation::{
        GlobalFree, HANDLE, HGLOBAL, HWND, LPARAM, LRESULT, POINT, RECT, RPC_E_CHANGED_MODE,
        S_FALSE, S_OK, WPARAM,
    };
    use windows::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTONEAREST,
    };
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER,
        COINIT_APARTMENTTHREADED,
    };
    use windows::Win32::System::DataExchange::{
        CloseClipboard, EmptyClipboard, GetClipboardData, GetClipboardSequenceNumber,
        IsClipboardFormatAvailable, OpenClipboard, SetClipboardData,
    };
    use windows::Win32::System::Memory::{
        GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE,
    };
    use windows::Win32::System::Ole::CF_UNICODETEXT;
    use windows::Win32::UI::Accessibility::{
        CUIAutomation, IUIAutomation, IUIAutomationTextPattern, UIA_TextPatternId,
    };
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS,
        KEYEVENTF_KEYUP, VIRTUAL_KEY, VK_C, VK_CONTROL, VK_LMENU, VK_LSHIFT, VK_LWIN, VK_MENU,
        VK_RMENU, VK_RSHIFT, VK_RWIN, VK_SHIFT,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        CallNextHookEx, DispatchMessageW, GetAncestor, GetCursorPos, GetForegroundWindow,
        GetMessageW, GetWindowLongPtrW, GetWindowRect, GetWindowThreadProcessId, IsWindowVisible,
        SetWindowLongPtrW, SetWindowPos, SetWindowsHookExW, ShowWindow, TranslateMessage,
        UnhookWindowsHookEx, WindowFromPoint, GA_ROOT, GA_ROOTOWNER, GWL_EXSTYLE, HHOOK,
        HWND_TOPMOST, MSG, MSLLHOOKSTRUCT, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE,
        SWP_NOSIZE, SWP_NOZORDER, SWP_SHOWWINDOW, SW_HIDE, SW_SHOWNOACTIVATE, WH_MOUSE_LL,
        WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEWHEEL, WM_RBUTTONDOWN, WS_EX_APPWINDOW,
        WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    };

    /// Compact, Copy-only raw mouse event pushed from the WH_MOUSE_LL callback.
    #[derive(Clone, Copy)]
    struct RawMouseEvent {
        msg: u32,
        x: i32,
        y: i32,
        tick_ms: u32,
    }

    static MOUSE_SENDER: OnceLock<Mutex<Option<SyncSender<RawMouseEvent>>>> = OnceLock::new();
    static MAIN_HWND: AtomicIsize = AtomicIsize::new(0);
    static TRIGGER_HWND: AtomicIsize = AtomicIsize::new(0);

    pub fn register_own_windows(main_hwnd: isize, trigger_hwnd: isize) {
        if main_hwnd != 0 {
            MAIN_HWND.store(main_hwnd, Ordering::Relaxed);
        }
        if trigger_hwnd != 0 {
            TRIGGER_HWND.store(trigger_hwnd, Ordering::Relaxed);
        }
        crate::logger::log_info(
            "window",
            &format!(
                "registered own windows main=0x{main_hwnd:x} trigger=0x{trigger_hwnd:x} pid={}",
                std::process::id()
            ),
        );
    }

    struct ComApartmentGuard {
        should_uninit: bool,
    }

    impl ComApartmentGuard {
        fn init_sta() -> Result<Self, ()> {
            let hr = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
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

    pub fn capture_selected_text() -> Option<String> {
        let fg_hwnd = unsafe { GetForegroundWindow() };
        let fg_pid = hwnd_pid(fg_hwnd);
        let fg_is_own = fg_pid != 0 && fg_pid == std::process::id();

        if let Some(text) = capture_via_uia() {
            crate::logger::log_info(
                "capture",
                &format!(
                    "method=uia chars={} fg_hwnd=0x{:x} fg_is_own={fg_is_own}",
                    text.chars().count(),
                    fg_hwnd.0 as usize
                ),
            );
            return Some(text);
        }
        let clip = capture_via_clipboard_lossless();
        match &clip {
            Some(text) => crate::logger::log_info(
                "capture",
                &format!(
                    "method=clipboard chars={} fg_hwnd=0x{:x} fg_is_own={fg_is_own}",
                    text.chars().count(),
                    fg_hwnd.0 as usize
                ),
            ),
            None => crate::logger::log_info(
                "capture",
                &format!(
                    "method=none chars=0 fg_hwnd=0x{:x} fg_is_own={fg_is_own}",
                    fg_hwnd.0 as usize
                ),
            ),
        }
        clip
    }

    fn capture_via_uia() -> Option<String> {
        let _com = ComApartmentGuard::init_sta().ok()?;
        let automation: IUIAutomation =
            unsafe { CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER) }.ok()?;
        let element = unsafe { automation.GetFocusedElement() }.ok()?;
        let pattern_unk = unsafe { element.GetCurrentPattern(UIA_TextPatternId) }.ok()?;
        let text_pattern: IUIAutomationTextPattern = pattern_unk.cast().ok()?;
        let ranges = unsafe { text_pattern.GetSelection() }.ok()?;
        let count = unsafe { ranges.Length() }.ok()?;
        if count <= 0 {
            return None;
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
            None
        } else {
            Some(trimmed.to_string())
        }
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

    fn read_clipboard_unicode_text() -> Option<String> {
        let _guard = ClipboardGuard::open_with_retry()?;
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

    fn write_clipboard_unicode_text(text: &str) {
        let utf16: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
        let bytes = utf16.len() * size_of::<u16>();

        let Some(_guard) = ClipboardGuard::open_with_retry() else {
            return;
        };
        if unsafe { EmptyClipboard() }.is_err() {
            return;
        }

        let Ok(hglobal) = (unsafe { GlobalAlloc(GMEM_MOVEABLE, bytes) }) else {
            return;
        };

        let dst = unsafe { GlobalLock(hglobal) } as *mut u16;
        if dst.is_null() {
            unsafe {
                let _ = GlobalFree(hglobal);
            }
            return;
        }
        unsafe {
            copy_nonoverlapping(utf16.as_ptr(), dst, utf16.len());
            let _ = GlobalUnlock(hglobal);
        }

        let format = u32::from(CF_UNICODETEXT.0);
        if unsafe { SetClipboardData(format, HANDLE(hglobal.0)) }.is_err() {
            // Ownership only transfers to Windows when SetClipboardData succeeds.
            unsafe {
                let _ = GlobalFree(hglobal);
            }
        }
    }

    fn capture_via_clipboard_lossless() -> Option<String> {
        let seq_before = unsafe { GetClipboardSequenceNumber() };
        let saved_text = read_clipboard_unicode_text();

        send_ctrl_c();

        let mut changed = false;
        for _ in 0..12 {
            thread::sleep(Duration::from_millis(15));
            let seq_now = unsafe { GetClipboardSequenceNumber() };
            if seq_now != seq_before {
                changed = true;
                break;
            }
        }

        if !changed {
            return None;
        }

        let copied = read_clipboard_unicode_text();

        if let Some(prev) = saved_text {
            write_clipboard_unicode_text(&prev);
        }

        copied
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
    }

    pub fn apply_no_activate_style(hwnd_isize: isize) {
        if hwnd_isize == 0 {
            return;
        }
        let hwnd = HWND(hwnd_isize as *mut c_void);
        unsafe {
            let ex_style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
            let new_style = (ex_style
                | (WS_EX_NOACTIVATE.0 as isize)
                | (WS_EX_TOOLWINDOW.0 as isize))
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

    fn hwnd_pid(hwnd: HWND) -> u32 {
        if hwnd.0.is_null() {
            return 0;
        }
        let mut pid: u32 = 0;
        unsafe {
            let _ = GetWindowThreadProcessId(hwnd, Some(&mut pid));
        }
        pid
    }

    /// Classifies a Win32 HWND against Gloss's process and top-level windows by walking
    /// `GA_ROOT` and `GA_ROOTOWNER`.
    ///
    /// WebView2 embeds `Chrome_RenderWidgetHostHWND` / `Intermediate D3D Window` child HWNDs
    /// hosted inside `msedgewebview2.exe` (a separate PID from `gloss.exe`). Checking only
    /// `GetWindowThreadProcessId(WindowFromPoint(pt))` misclassifies clicks on Gloss's own
    /// `#trigger` and `#main` windows as external clicks; walking up to the root window
    /// reliably resolves those child HWNDs back to Gloss's top-level Tauri windows.
    pub fn classify_hwnd_against_process(
        hwnd_isize: isize,
        my_pid: u32,
        main_hwnd: isize,
        trigger_hwnd: isize,
    ) -> CursorHit {
        if hwnd_isize == 0 {
            return CursorHit::Outside;
        }
        let hwnd = HWND(hwnd_isize as *mut c_void);
        let root = unsafe { GetAncestor(hwnd, GA_ROOT) };
        let root_owner = unsafe { GetAncestor(hwnd, GA_ROOTOWNER) };
        let candidates = [hwnd, root, root_owner];

        if trigger_hwnd != 0
            && candidates
                .iter()
                .any(|h| !h.0.is_null() && (h.0 as isize) == trigger_hwnd)
        {
            return CursorHit::Trigger;
        }

        if main_hwnd != 0
            && candidates
                .iter()
                .any(|h| !h.0.is_null() && (h.0 as isize) == main_hwnd)
        {
            return CursorHit::Main;
        }

        if my_pid != 0 && candidates.iter().any(|&h| hwnd_pid(h) == my_pid) {
            return CursorHit::Main;
        }

        CursorHit::Outside
    }

    pub fn classify_cursor_hit(x: i32, y: i32) -> CursorHit {
        let main_raw = MAIN_HWND.load(Ordering::Relaxed);
        let trigger_raw = TRIGGER_HWND.load(Ordering::Relaxed);
        let my_pid = std::process::id();

        let hwnd = unsafe { WindowFromPoint(POINT { x, y }) };
        if !hwnd.0.is_null() {
            let hit =
                classify_hwnd_against_process(hwnd.0 as isize, my_pid, main_raw, trigger_raw);
            if hit != CursorHit::Outside {
                return hit;
            }
        }

        // Fallback for the visible topmost #trigger pill: if the cursor hits the 3px transparent
        // margin of the 40x40 layered window where WindowFromPoint may fall through, treat the
        // entire visible trigger bounding box as CursorHit::Trigger.
        if trigger_raw != 0 {
            let trigger_hwnd = HWND(trigger_raw as *mut c_void);
            if unsafe { IsWindowVisible(trigger_hwnd) }.as_bool() {
                let mut rect = RECT::default();
                if unsafe { GetWindowRect(trigger_hwnd, &mut rect) }.is_ok()
                    && point_in_rect(x, y, rect.left, rect.top, rect.right, rect.bottom)
                {
                    return CursorHit::Trigger;
                }
            }
        }

        CursorHit::Outside
    }

    pub fn is_cursor_in_own_process(x: i32, y: i32) -> bool {
        classify_cursor_hit(x, y) != CursorHit::Outside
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

    pub fn configure_main_window_macos(_ns_window_isize: isize) {}

    pub fn activate_app_macos() {}

    pub fn start_mouse_selection_watcher(
        enabled: Arc<AtomicBool>,
        callbacks: MouseWatcherCallbacks,
    ) {
        let (tx, rx) = sync_channel::<RawMouseEvent>(256);
        let sender_slot = MOUSE_SENDER.get_or_init(|| Mutex::new(None));
        if let Ok(mut guard) = sender_slot.lock() {
            *guard = Some(tx);
        }

        // Consumer thread: runs gesture detection & process filtering off the hook thread.
        let _ = thread::Builder::new()
            .name("gloss-mouse-consumer".to_string())
            .spawn(move || {
                let mut watcher = MouseWatcherState::new();
                let mut monotonic_ms: u64 = 0;
                let mut prev_tick: Option<u32> = None;

                while let Ok(raw) = rx.recv() {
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
                        watcher.reset();
                        continue;
                    }

                    let action = match raw.msg {
                        WM_LBUTTONDOWN => RawMouseAction::LeftDown,
                        WM_LBUTTONUP => RawMouseAction::LeftUp,
                        WM_RBUTTONDOWN => RawMouseAction::RightDown,
                        WM_MOUSEWHEEL => RawMouseAction::Wheel,
                        _ => continue,
                    };

                    let hit = classify_cursor_hit(raw.x, raw.y);
                    match watcher.handle(action, hit, raw.x, raw.y, tick_ms) {
                        Some(MouseWatcherEffect::HoldTrigger) => {
                            crate::logger::log_info(
                                "mouse",
                                &format!("trigger_press x={} y={}", raw.x, raw.y),
                            );
                            (callbacks.on_trigger_hold)();
                        }
                        Some(MouseWatcherEffect::ClickTrigger) => {
                            crate::logger::log_info(
                                "mouse",
                                &format!("trigger_click x={} y={}", raw.x, raw.y),
                            );
                            (callbacks.on_trigger_click)();
                        }
                        Some(MouseWatcherEffect::ShowTrigger { x, y }) => {
                            (callbacks.on_select)(x, y);
                        }
                        Some(MouseWatcherEffect::DismissTrigger(reason)) => {
                            (callbacks.on_dismiss)(reason);
                        }
                        None => {}
                    }
                }
            });

        // Dedicated OS thread installing WH_MOUSE_LL and pumping Win32 messages.
        let _ = thread::Builder::new()
            .name("gloss-mouse-hook".to_string())
            .spawn(move || unsafe {
                let Ok(hook) =
                    SetWindowsHookExW(WH_MOUSE_LL, Some(low_level_mouse_proc), None, 0)
                else {
                    crate::logger::log_info("mouse", "WH_MOUSE_LL hook install failed");
                    return;
                };
                crate::logger::log_info("mouse", "WH_MOUSE_LL hook installed");
                let mut msg = MSG::default();
                while GetMessageW(&mut msg, HWND::default(), 0, 0).0 > 0 {
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
                let _ = UnhookWindowsHookEx(hook);
            });
    }
}

#[cfg(target_os = "macos")]
mod win_impl {
    use super::*;
    use std::ffi::{c_char, c_void, CStr, CString};
    use std::ptr::{null, null_mut};
    use std::sync::{
        atomic::{AtomicI64, AtomicPtr},
        mpsc::{sync_channel, SyncSender},
        Mutex, OnceLock,
    };
    use std::thread;
    use std::time::{Duration, Instant};

    use objc2::rc::{autoreleasepool, Retained};
    use objc2::runtime::{AnyObject, Bool};
    use objc2::{class, msg_send};

    type CFTypeRef = *const c_void;
    type CFStringRef = *const c_void;
    type CFDictionaryRef = *const c_void;
    type CFArrayRef = *const c_void;
    type CFNumberRef = *const c_void;
    type CFAllocatorRef = *const c_void;
    type CFMachPortRef = *mut c_void;
    type CFRunLoopSourceRef = *mut c_void;
    type CFRunLoopRef = *mut c_void;
    type CFRunLoopMode = CFStringRef;
    type CFIndex = isize;
    type CFStringEncoding = u32;
    type AXUIElementRef = *mut c_void;
    type AXError = i32;
    type CGEventRef = *mut c_void;
    type CGEventSourceRef = *mut c_void;
    type CGEventTapProxy = *mut c_void;
    type CGDirectDisplayID = u32;
    type CGError = i32;

    type CGEventTapCallBack =
        unsafe extern "C" fn(CGEventTapProxy, u32, CGEventRef, *mut c_void) -> CGEventRef;

    const K_CF_STRING_ENCODING_UTF8: CFStringEncoding = 0x0800_0100;
    const K_CF_NUMBER_SINT64_TYPE: CFIndex = 4;
    const K_CF_NUMBER_FLOAT64_TYPE: CFIndex = 6;

    const K_CG_HID_EVENT_TAP: u32 = 0;
    const K_CG_HEAD_INSERT_EVENT_TAP: u32 = 0;
    const K_CG_EVENT_TAP_OPTION_LISTEN_ONLY: u32 = 1;
    const K_CG_EVENT_SOURCE_STATE_COMBINED_SESSION: i32 = 0;
    const K_CG_EVENT_SOURCE_STATE_PRIVATE: i32 = -1;

    const K_CG_EVENT_LEFT_MOUSE_DOWN: u32 = 1;
    const K_CG_EVENT_LEFT_MOUSE_UP: u32 = 2;
    const K_CG_EVENT_RIGHT_MOUSE_DOWN: u32 = 3;
    const K_CG_EVENT_SCROLL_WHEEL: u32 = 22;
    const K_CG_EVENT_TAP_DISABLED_BY_TIMEOUT: u32 = 0xFFFF_FFFE;
    const K_CG_EVENT_TAP_DISABLED_BY_USER_INPUT: u32 = 0xFFFF_FFFF;

    const K_CG_EVENT_FLAG_MASK_SHIFT: u64 = 0x0002_0000;
    const K_CG_EVENT_FLAG_MASK_CONTROL: u64 = 0x0004_0000;
    const K_CG_EVENT_FLAG_MASK_ALTERNATE: u64 = 0x0008_0000;
    const K_CG_EVENT_FLAG_MASK_COMMAND: u64 = 0x0010_0000;

    const K_VK_ANSI_C: u16 = 8;
    const K_CG_WINDOW_LIST_OPTION_ON_SCREEN_ONLY: u32 = 1 << 0;
    const K_CG_WINDOW_LIST_EXCLUDE_DESKTOP_ELEMENTS: u32 = 1 << 4;
    const MACOS_MENUBAR_CLEARANCE_PT: i32 = 32;
    const MAX_SAVED_PASTEBOARD_BYTES: usize = 16 * 1024 * 1024;

    #[repr(C)]
    #[derive(Clone, Copy, Debug, Default)]
    struct CGPoint {
        x: f64,
        y: f64,
    }

    #[repr(C)]
    #[derive(Clone, Copy, Debug, Default)]
    struct CGSize {
        width: f64,
        height: f64,
    }

    #[repr(C)]
    #[derive(Clone, Copy, Debug, Default)]
    struct CGRect {
        origin: CGPoint,
        size: CGSize,
    }

    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        static kCFBooleanTrue: CFTypeRef;
        static kCFTypeDictionaryKeyCallBacks: u8;
        static kCFTypeDictionaryValueCallBacks: u8;
        static kCFRunLoopCommonModes: CFRunLoopMode;

        fn CFRelease(cf: CFTypeRef);
        fn CFGetTypeID(cf: CFTypeRef) -> usize;
        fn CFStringGetTypeID() -> usize;
        fn CFStringCreateWithBytes(
            alloc: CFAllocatorRef,
            bytes: *const u8,
            num_bytes: CFIndex,
            encoding: CFStringEncoding,
            is_external_representation: u8,
        ) -> CFStringRef;
        fn CFStringGetLength(the_string: CFStringRef) -> CFIndex;
        fn CFStringGetMaximumSizeForEncoding(
            length: CFIndex,
            encoding: CFStringEncoding,
        ) -> CFIndex;
        fn CFStringGetCString(
            the_string: CFStringRef,
            buffer: *mut c_char,
            buffer_size: CFIndex,
            encoding: CFStringEncoding,
        ) -> u8;
        fn CFDictionaryCreate(
            alloc: CFAllocatorRef,
            keys: *const CFTypeRef,
            values: *const CFTypeRef,
            num_values: CFIndex,
            key_callbacks: *const c_void,
            value_callbacks: *const c_void,
        ) -> CFDictionaryRef;
        fn CFDictionaryGetValue(the_dict: CFDictionaryRef, key: CFTypeRef) -> CFTypeRef;
        fn CFArrayGetCount(the_array: CFArrayRef) -> CFIndex;
        fn CFArrayGetValueAtIndex(the_array: CFArrayRef, idx: CFIndex) -> CFTypeRef;
        fn CFNumberGetValue(
            number: CFNumberRef,
            the_type: CFIndex,
            value_ptr: *mut c_void,
        ) -> u8;
        fn CFMachPortCreateRunLoopSource(
            allocator: CFAllocatorRef,
            port: CFMachPortRef,
            order: CFIndex,
        ) -> CFRunLoopSourceRef;
        fn CFRunLoopGetCurrent() -> CFRunLoopRef;
        fn CFRunLoopAddSource(rl: CFRunLoopRef, source: CFRunLoopSourceRef, mode: CFRunLoopMode);
        fn CFRunLoopRun();
    }

    #[link(name = "ApplicationServices", kind = "framework")]
    extern "C" {
        static kAXTrustedCheckOptionPrompt: CFStringRef;

        fn AXIsProcessTrusted() -> u8;
        fn AXIsProcessTrustedWithOptions(options: CFDictionaryRef) -> u8;
        fn AXUIElementCreateSystemWide() -> AXUIElementRef;
        fn AXUIElementCopyAttributeValue(
            element: AXUIElementRef,
            attribute: CFStringRef,
            value: *mut CFTypeRef,
        ) -> AXError;
        fn AXUIElementCopyParameterizedAttributeValue(
            element: AXUIElementRef,
            parameterized_attribute: CFStringRef,
            parameter: CFTypeRef,
            result: *mut CFTypeRef,
        ) -> AXError;
    }

    #[link(name = "CoreGraphics", kind = "framework")]
    extern "C" {
        fn CGEventCreate(source: CGEventSourceRef) -> CGEventRef;
        fn CGEventGetLocation(event: CGEventRef) -> CGPoint;
        fn CGEventSourceCreate(state_id: i32) -> CGEventSourceRef;
        fn CGEventSourceFlagsState(state_id: i32) -> u64;
        fn CGEventCreateKeyboardEvent(
            source: CGEventSourceRef,
            virtual_key: u16,
            key_down: bool,
        ) -> CGEventRef;
        fn CGEventSetFlags(event: CGEventRef, flags: u64);
        fn CGEventPost(tap: u32, event: CGEventRef);
        fn CGEventTapCreate(
            tap: u32,
            place: u32,
            options: u32,
            events_of_interest: u64,
            callback: CGEventTapCallBack,
            user_info: *mut c_void,
        ) -> CFMachPortRef;
        fn CGEventTapEnable(tap: CFMachPortRef, enable: bool);
        fn CGMainDisplayID() -> CGDirectDisplayID;
        fn CGGetActiveDisplayList(
            max_displays: u32,
            active_displays: *mut CGDirectDisplayID,
            display_count: *mut u32,
        ) -> CGError;
        fn CGDisplayBounds(display: CGDirectDisplayID) -> CGRect;
        fn CGWindowListCopyWindowInfo(option: u32, relative_to_window: u32) -> CFArrayRef;
        fn CGRectMakeWithDictionaryRepresentation(
            dict: CFDictionaryRef,
            rect: *mut CGRect,
        ) -> bool;
    }

    #[link(name = "AppKit", kind = "framework")]
    extern "C" {}

    struct CfGuard(CFTypeRef);

    impl CfGuard {
        fn new(ptr: CFTypeRef) -> Option<Self> {
            if ptr.is_null() {
                None
            } else {
                Some(Self(ptr))
            }
        }

        fn as_ptr(&self) -> CFTypeRef {
            self.0
        }
    }

    impl Drop for CfGuard {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe {
                    CFRelease(self.0);
                }
            }
        }
    }

    fn cf_string_from_str(s: &str) -> Option<CfGuard> {
        let ptr = unsafe {
            CFStringCreateWithBytes(
                null(),
                s.as_ptr(),
                s.len() as CFIndex,
                K_CF_STRING_ENCODING_UTF8,
                0,
            )
        };
        CfGuard::new(ptr)
    }

    fn cf_string_to_rust(cf_str: CFStringRef) -> Option<String> {
        if cf_str.is_null() {
            return None;
        }
        unsafe {
            if CFGetTypeID(cf_str) != CFStringGetTypeID() {
                return None;
            }
            let len = CFStringGetLength(cf_str);
            if len <= 0 {
                return Some(String::new());
            }
            let max_size = CFStringGetMaximumSizeForEncoding(len, K_CF_STRING_ENCODING_UTF8) + 1;
            if max_size <= 1 {
                return None;
            }
            let mut buf = vec![0u8; max_size as usize];
            let ok = CFStringGetCString(
                cf_str,
                buf.as_mut_ptr() as *mut c_char,
                max_size,
                K_CF_STRING_ENCODING_UTF8,
            );
            if ok == 0 {
                return None;
            }
            CStr::from_ptr(buf.as_ptr() as *const c_char)
                .to_str()
                .ok()
                .map(str::to_string)
        }
    }

    fn is_accessibility_trusted() -> bool {
        unsafe { AXIsProcessTrusted() != 0 }
    }

    static PROMPTED_AX_ONCE: AtomicBool = AtomicBool::new(false);

    fn prompt_accessibility_once() {
        if PROMPTED_AX_ONCE.swap(true, Ordering::SeqCst) {
            return;
        }
        unsafe {
            let keys = [kAXTrustedCheckOptionPrompt as CFTypeRef];
            let vals = [kCFBooleanTrue];
            let opts = CfGuard::new(CFDictionaryCreate(
                null(),
                keys.as_ptr(),
                vals.as_ptr(),
                1,
                &kCFTypeDictionaryKeyCallBacks as *const u8 as *const c_void,
                &kCFTypeDictionaryValueCallBacks as *const u8 as *const c_void,
            ));
            if let Some(dict) = opts {
                let _ = AXIsProcessTrustedWithOptions(dict.as_ptr());
            }
        }
    }

    #[derive(Clone, Copy)]
    struct RawMouseEvent {
        event_type: u32,
        x: i32,
        y: i32,
        tick_ms: u64,
    }

    static MOUSE_SENDER: OnceLock<Mutex<Option<SyncSender<RawMouseEvent>>>> = OnceLock::new();
    static TAP_START: OnceLock<Instant> = OnceLock::new();
    static ACTIVE_TAP: AtomicPtr<c_void> = AtomicPtr::new(null_mut());
    static MAIN_WIN_NUM: AtomicI64 = AtomicI64::new(0);
    static TRIGGER_WIN_NUM: AtomicI64 = AtomicI64::new(0);

    pub fn register_own_windows(main_ns_win: isize, trigger_ns_win: isize) {
        unsafe {
            if main_ns_win != 0 {
                let win = main_ns_win as *mut AnyObject;
                let num: isize = msg_send![win, windowNumber];
                if num > 0 {
                    MAIN_WIN_NUM.store(num as i64, Ordering::Relaxed);
                }
            }
            if trigger_ns_win != 0 {
                let win = trigger_ns_win as *mut AnyObject;
                let num: isize = msg_send![win, windowNumber];
                if num > 0 {
                    TRIGGER_WIN_NUM.store(num as i64, Ordering::Relaxed);
                }
            }
        }
        crate::logger::log_info(
            "window",
            &format!(
                "registered own macOS windows main_num={} trigger_num={} pid={}",
                MAIN_WIN_NUM.load(Ordering::Relaxed),
                TRIGGER_WIN_NUM.load(Ordering::Relaxed),
                std::process::id()
            ),
        );
    }

    pub fn get_cursor_pos() -> (i32, i32) {
        unsafe {
            let Some(ev) = CfGuard::new(CGEventCreate(null_mut()) as CFTypeRef) else {
                return (0, 0);
            };
            let pt = CGEventGetLocation(ev.as_ptr() as CGEventRef);
            (pt.x.round() as i32, pt.y.round() as i32)
        }
    }

    pub fn clamp_window_to_monitor(x: i32, y: i32, width: i32, height: i32) -> (i32, i32) {
        let mut displays = [0 as CGDirectDisplayID; 32];
        let mut count: u32 = 0;
        let bounds = unsafe {
            let err = CGGetActiveDisplayList(
                displays.len() as u32,
                displays.as_mut_ptr(),
                &mut count,
            );
            let mut chosen: Option<CGRect> = None;
            if err == 0 && count > 0 {
                let fx = x as f64;
                let fy = y as f64;
                for &id in &displays[..count as usize] {
                    let r = CGDisplayBounds(id);
                    if fx >= r.origin.x
                        && fx < r.origin.x + r.size.width
                        && fy >= r.origin.y
                        && fy < r.origin.y + r.size.height
                    {
                        chosen = Some(r);
                        break;
                    }
                }
            }
            chosen.unwrap_or_else(|| CGDisplayBounds(CGMainDisplayID()))
        };

        let left = bounds.origin.x.round() as i32;
        let top = bounds.origin.y.round() as i32;
        let right = (bounds.origin.x + bounds.size.width).round() as i32;
        let bottom = (bounds.origin.y + bounds.size.height).round() as i32;
        let work_top = if top == 0 {
            top.saturating_add(MACOS_MENUBAR_CLEARANCE_PT)
        } else {
            top
        };

        clamp_rect_to_work_area(
            x,
            y,
            width,
            height,
            left,
            work_top,
            right,
            bottom,
            MONITOR_CLAMP_MARGIN_PX,
        )
    }

    pub fn capture_selected_text() -> Option<String> {
        if !is_accessibility_trusted() {
            crate::logger::log_info("capture", "method=untrusted chars=0");
            prompt_accessibility_once();
            return None;
        }
        if let Some(text) = capture_via_ax() {
            crate::logger::log_info("capture", &format!("method=ax chars={}", text.chars().count()));
            return Some(text);
        }
        let clip = capture_via_clipboard_lossless();
        match &clip {
            Some(text) => crate::logger::log_info(
                "capture",
                &format!("method=clipboard chars={}", text.chars().count()),
            ),
            None => crate::logger::log_info("capture", "method=none chars=0"),
        }
        clip
    }

    fn capture_via_ax() -> Option<String> {
        unsafe {
            let sys = CfGuard::new(AXUIElementCreateSystemWide() as CFTypeRef)?;
            let attr_focused = cf_string_from_str("AXFocusedUIElement")?;
            let mut focused_raw: CFTypeRef = null();
            if AXUIElementCopyAttributeValue(
                sys.as_ptr() as AXUIElementRef,
                attr_focused.as_ptr(),
                &mut focused_raw,
            ) != 0
            {
                return None;
            }
            let focused = CfGuard::new(focused_raw)?;

            // Path 1: Direct AXSelectedText attribute (supported by native AppKit/Cocoa, Safari, Notes, etc.)
            let attr_selected = cf_string_from_str("AXSelectedText")?;
            let mut selected_raw: CFTypeRef = null();
            if AXUIElementCopyAttributeValue(
                focused.as_ptr() as AXUIElementRef,
                attr_selected.as_ptr(),
                &mut selected_raw,
            ) == 0
            {
                if let Some(selected_cf) = CfGuard::new(selected_raw) {
                    if let Some(s) = cf_string_to_rust(selected_cf.as_ptr()) {
                        let trimmed = s.trim();
                        if !trimmed.is_empty() {
                            return Some(trimmed.to_string());
                        }
                    }
                }
            }

            // Path 2: AXSelectedTextRange -> AXStringForRange (important for browsers/WebKit/PDF/editors)
            let attr_range = cf_string_from_str("AXSelectedTextRange")?;
            let mut range_raw: CFTypeRef = null();
            if AXUIElementCopyAttributeValue(
                focused.as_ptr() as AXUIElementRef,
                attr_range.as_ptr(),
                &mut range_raw,
            ) == 0
            {
                if let Some(range_cf) = CfGuard::new(range_raw) {
                    let attr_for_range = cf_string_from_str("AXStringForRange")?;
                    let mut ranged_raw: CFTypeRef = null();
                    if AXUIElementCopyParameterizedAttributeValue(
                        focused.as_ptr() as AXUIElementRef,
                        attr_for_range.as_ptr(),
                        range_cf.as_ptr(),
                        &mut ranged_raw,
                    ) == 0
                    {
                        if let Some(ranged_cf) = CfGuard::new(ranged_raw) {
                            if let Some(s) = cf_string_to_rust(ranged_cf.as_ptr()) {
                                let trimmed = s.trim();
                                if !trimmed.is_empty() {
                                    return Some(trimmed.to_string());
                                }
                            }
                        }
                    }
                }
            }

            None
        }
    }

    type PasteboardSnapshot = Vec<Vec<(String, Vec<u8>)>>;

    fn pasteboard_change_count() -> isize {
        autoreleasepool(|_| unsafe {
            let pb: *mut AnyObject = msg_send![class!(NSPasteboard), generalPasteboard];
            if pb.is_null() {
                0
            } else {
                msg_send![pb, changeCount]
            }
        })
    }

    fn snapshot_pasteboard() -> PasteboardSnapshot {
        autoreleasepool(|_| unsafe {
            let pb: *mut AnyObject = msg_send![class!(NSPasteboard), generalPasteboard];
            if pb.is_null() {
                return Vec::new();
            }
            let items: *mut AnyObject = msg_send![pb, pasteboardItems];
            if items.is_null() {
                return Vec::new();
            }
            let item_count: usize = msg_send![items, count];
            let mut saved_items = Vec::with_capacity(item_count);
            let mut total_bytes: usize = 0;

            for i in 0..item_count {
                let item: *mut AnyObject = msg_send![items, objectAtIndex: i];
                if item.is_null() {
                    continue;
                }
                let types: *mut AnyObject = msg_send![item, types];
                if types.is_null() {
                    continue;
                }
                let type_count: usize = msg_send![types, count];
                let mut pairs = Vec::with_capacity(type_count);

                for j in 0..type_count {
                    let ty: *mut AnyObject = msg_send![types, objectAtIndex: j];
                    if ty.is_null() {
                        continue;
                    }
                    let c_str: *const c_char = msg_send![ty, UTF8String];
                    if c_str.is_null() {
                        continue;
                    }
                    let Ok(type_name) = CStr::from_ptr(c_str).to_str() else {
                        continue;
                    };
                    let data: *mut AnyObject = msg_send![item, dataForType: ty];
                    if data.is_null() {
                        continue;
                    }
                    let len: usize = msg_send![data, length];
                    if len == 0 || total_bytes.saturating_add(len) > MAX_SAVED_PASTEBOARD_BYTES {
                        continue;
                    }
                    let bytes_ptr: *const u8 = msg_send![data, bytes];
                    if bytes_ptr.is_null() {
                        continue;
                    }
                    let slice = std::slice::from_raw_parts(bytes_ptr, len);
                    total_bytes += len;
                    pairs.push((type_name.to_string(), slice.to_vec()));
                }

                if !pairs.is_empty() {
                    saved_items.push(pairs);
                }
            }

            saved_items
        })
    }

    fn read_pasteboard_utf8_text() -> Option<String> {
        autoreleasepool(|_| unsafe {
            let pb: *mut AnyObject = msg_send![class!(NSPasteboard), generalPasteboard];
            if pb.is_null() {
                return None;
            }
            let uti_c = c"public.utf8-plain-text";
            let ns_uti: *mut AnyObject =
                msg_send![class!(NSString), stringWithUTF8String: uti_c.as_ptr()];
            if ns_uti.is_null() {
                return None;
            }
            let text_obj: *mut AnyObject = msg_send![pb, stringForType: ns_uti];
            if text_obj.is_null() {
                return None;
            }
            let c_str: *const c_char = msg_send![text_obj, UTF8String];
            if c_str.is_null() {
                return None;
            }
            CStr::from_ptr(c_str).to_str().ok().map(str::to_string)
        })
    }

    fn restore_pasteboard(snapshot: &PasteboardSnapshot) {
        if snapshot.is_empty() {
            return;
        }
        autoreleasepool(|_| unsafe {
            let pb: *mut AnyObject = msg_send![class!(NSPasteboard), generalPasteboard];
            if pb.is_null() {
                return;
            }
            let _: isize = msg_send![pb, clearContents];
            let arr: *mut AnyObject = msg_send![class!(NSMutableArray), array];
            if arr.is_null() {
                return;
            }

            let mut retained_items: Vec<Retained<AnyObject>> = Vec::with_capacity(snapshot.len());
            for pairs in snapshot {
                let item: Retained<AnyObject> = msg_send![class!(NSPasteboardItem), new];
                let mut added_any = false;
                for (type_name, bytes) in pairs {
                    let Ok(c_ty) = CString::new(type_name.as_str()) else {
                        continue;
                    };
                    let ns_ty: *mut AnyObject =
                        msg_send![class!(NSString), stringWithUTF8String: c_ty.as_ptr()];
                    let ns_data: *mut AnyObject = msg_send![
                        class!(NSData),
                        dataWithBytes: bytes.as_ptr() as *const c_void,
                        length: bytes.len()
                    ];
                    if !ns_ty.is_null() && !ns_data.is_null() {
                        let ok: Bool = msg_send![&*item, setData: ns_data, forType: ns_ty];
                        if ok.as_bool() {
                            added_any = true;
                        }
                    }
                }
                if added_any {
                    let _: () = msg_send![arr, addObject: &*item];
                    retained_items.push(item);
                }
            }

            if !retained_items.is_empty() {
                let _: Bool = msg_send![pb, writeObjects: arr];
            }
        });
    }

    fn send_cmd_c() {
        unsafe {
            // Brief grace period if Option/Control/Shift are still physically held (e.g. Option+D).
            let flags = CGEventSourceFlagsState(K_CG_EVENT_SOURCE_STATE_COMBINED_SESSION);
            let interfering = K_CG_EVENT_FLAG_MASK_ALTERNATE
                | K_CG_EVENT_FLAG_MASK_CONTROL
                | K_CG_EVENT_FLAG_MASK_SHIFT;
            if (flags & interfering) != 0 {
                thread::sleep(Duration::from_millis(40));
            }

            let Some(source) = CfGuard::new(
                CGEventSourceCreate(K_CG_EVENT_SOURCE_STATE_PRIVATE) as CFTypeRef,
            ) else {
                return;
            };
            let src_ptr = source.as_ptr() as CGEventSourceRef;

            if let Some(key_down) =
                CfGuard::new(CGEventCreateKeyboardEvent(src_ptr, K_VK_ANSI_C, true) as CFTypeRef)
            {
                // Set ONLY Command flag so physically held Option never turns Cmd+C into Option+Cmd+C.
                CGEventSetFlags(key_down.as_ptr() as CGEventRef, K_CG_EVENT_FLAG_MASK_COMMAND);
                CGEventPost(K_CG_HID_EVENT_TAP, key_down.as_ptr() as CGEventRef);
            }

            thread::sleep(Duration::from_millis(12));

            if let Some(key_up) =
                CfGuard::new(CGEventCreateKeyboardEvent(src_ptr, K_VK_ANSI_C, false) as CFTypeRef)
            {
                CGEventSetFlags(key_up.as_ptr() as CGEventRef, K_CG_EVENT_FLAG_MASK_COMMAND);
                CGEventPost(K_CG_HID_EVENT_TAP, key_up.as_ptr() as CGEventRef);
            }
        }
    }

    fn capture_via_clipboard_lossless() -> Option<String> {
        let count_before = pasteboard_change_count();
        let snapshot = snapshot_pasteboard();

        send_cmd_c();

        let mut changed = false;
        for _ in 0..14 {
            thread::sleep(Duration::from_millis(15));
            if pasteboard_change_count() != count_before {
                changed = true;
                break;
            }
        }

        if !changed {
            return None;
        }

        let copied = read_pasteboard_utf8_text();
        restore_pasteboard(&snapshot);

        copied
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
    }

    pub fn apply_no_activate_style(ns_window_isize: isize) {
        if ns_window_isize == 0 {
            return;
        }
        unsafe {
            let win = ns_window_isize as *mut AnyObject;
            // NSStatusWindowLevel (25) floats over normal windows and fullscreen apps.
            let _: () = msg_send![win, setLevel: 25isize];
            // CanJoinAllSpaces (1<<0) | Stationary (1<<4) | IgnoresCycle (1<<6) | FullScreenAuxiliary (1<<8)
            let behavior: usize = (1 << 0) | (1 << 4) | (1 << 6) | (1 << 8);
            let _: () = msg_send![win, setCollectionBehavior: behavior];
            let _: () = msg_send![win, setHidesOnDeactivate: Bool::NO];
            let _: () = msg_send![win, setHasShadow: Bool::NO];
        }
    }

    pub fn show_window_no_activate(ns_window_isize: isize) {
        if ns_window_isize == 0 {
            return;
        }
        unsafe {
            let win = ns_window_isize as *mut AnyObject;
            let _: () = msg_send![win, orderFrontRegardless];
            // Deferred AppKit windows only obtain a positive CGWindowNumber once ordered on screen.
            let num: isize = msg_send![win, windowNumber];
            if num > 0 {
                TRIGGER_WIN_NUM.store(num as i64, Ordering::Relaxed);
            }
        }
    }

    pub fn hide_window_no_activate(ns_window_isize: isize) {
        if ns_window_isize == 0 {
            return;
        }
        unsafe {
            let win = ns_window_isize as *mut AnyObject;
            let _: () = msg_send![win, orderOut: null::<AnyObject>()];
        }
    }

    pub fn configure_main_window_macos(ns_window_isize: isize) {
        if ns_window_isize == 0 {
            return;
        }
        unsafe {
            let win = ns_window_isize as *mut AnyObject;
            // Allow main Gloss popover to appear on top of fullscreen spaces without switching spaces.
            let behavior: usize = (1 << 0) | (1 << 8);
            let _: () = msg_send![win, setCollectionBehavior: behavior];
            let _: () = msg_send![win, setHidesOnDeactivate: Bool::NO];
        }
    }

    pub fn activate_app_macos() {
        unsafe {
            let app: *mut AnyObject = msg_send![class!(NSApplication), sharedApplication];
            if !app.is_null() {
                let _: () = msg_send![app, activateIgnoringOtherApps: Bool::YES];
            }
        }
    }

    fn dict_get_i64(dict: CFDictionaryRef, key: CFStringRef) -> Option<i64> {
        unsafe {
            let val = CFDictionaryGetValue(dict, key);
            if val.is_null() {
                return None;
            }
            let mut out: i64 = 0;
            if CFNumberGetValue(val, K_CF_NUMBER_SINT64_TYPE, &mut out as *mut i64 as *mut c_void)
                != 0
            {
                Some(out)
            } else {
                None
            }
        }
    }

    fn dict_get_f64(dict: CFDictionaryRef, key: CFStringRef) -> Option<f64> {
        unsafe {
            let val = CFDictionaryGetValue(dict, key);
            if val.is_null() {
                return None;
            }
            let mut out: f64 = 0.0;
            if CFNumberGetValue(
                val,
                K_CF_NUMBER_FLOAT64_TYPE,
                &mut out as *mut f64 as *mut c_void,
            ) != 0
            {
                Some(out)
            } else {
                None
            }
        }
    }

    pub fn classify_cursor_hit(x: i32, y: i32) -> CursorHit {
        unsafe {
            let options = K_CG_WINDOW_LIST_OPTION_ON_SCREEN_ONLY
                | K_CG_WINDOW_LIST_EXCLUDE_DESKTOP_ELEMENTS;
            let Some(list) = CfGuard::new(CGWindowListCopyWindowInfo(options, 0) as CFTypeRef)
            else {
                return CursorHit::Outside;
            };
            let Some(k_bounds) = cf_string_from_str("kCGWindowBounds") else {
                return CursorHit::Outside;
            };
            let Some(k_pid) = cf_string_from_str("kCGWindowOwnerPID") else {
                return CursorHit::Outside;
            };
            let Some(k_win_num) = cf_string_from_str("kCGWindowNumber") else {
                return CursorHit::Outside;
            };
            let Some(k_alpha) = cf_string_from_str("kCGWindowAlpha") else {
                return CursorHit::Outside;
            };
            let Some(k_layer) = cf_string_from_str("kCGWindowLayer") else {
                return CursorHit::Outside;
            };

            let my_pid = std::process::id() as i64;
            let trigger_num = TRIGGER_WIN_NUM.load(Ordering::Relaxed);
            let fx = x as f64;
            let fy = y as f64;
            let count = CFArrayGetCount(list.as_ptr());

            for idx in 0..count {
                let dict = CFArrayGetValueAtIndex(list.as_ptr(), idx);
                if dict.is_null() {
                    continue;
                }
                if let Some(alpha) = dict_get_f64(dict, k_alpha.as_ptr()) {
                    if alpha <= 0.01 {
                        continue;
                    }
                }
                if let Some(layer) = dict_get_i64(dict, k_layer.as_ptr()) {
                    if layer >= 1000 {
                        continue;
                    }
                }
                let bounds_dict = CFDictionaryGetValue(dict, k_bounds.as_ptr());
                if bounds_dict.is_null() {
                    continue;
                }
                let mut rect = CGRect::default();
                if !CGRectMakeWithDictionaryRepresentation(bounds_dict, &mut rect) {
                    continue;
                }
                if rect.size.width <= 0.0 || rect.size.height <= 0.0 {
                    continue;
                }
                if fx >= rect.origin.x
                    && fx < rect.origin.x + rect.size.width
                    && fy >= rect.origin.y
                    && fy < rect.origin.y + rect.size.height
                {
                    if dict_get_i64(dict, k_pid.as_ptr()) != Some(my_pid) {
                        return CursorHit::Outside;
                    }
                    if trigger_num > 0
                        && dict_get_i64(dict, k_win_num.as_ptr()) == Some(trigger_num)
                    {
                        return CursorHit::Trigger;
                    }
                    return CursorHit::Main;
                }
            }

            CursorHit::Outside
        }
    }

    pub fn is_cursor_in_own_process(x: i32, y: i32) -> bool {
        classify_cursor_hit(x, y) != CursorHit::Outside
    }

    unsafe extern "C" fn event_tap_callback(
        _proxy: CGEventTapProxy,
        event_type: u32,
        event: CGEventRef,
        _user_info: *mut c_void,
    ) -> CGEventRef {
        if event_type == K_CG_EVENT_TAP_DISABLED_BY_TIMEOUT
            || event_type == K_CG_EVENT_TAP_DISABLED_BY_USER_INPUT
        {
            let tap = ACTIVE_TAP.load(Ordering::SeqCst);
            if !tap.is_null() {
                CGEventTapEnable(tap, true);
            }
            return event;
        }

        if matches!(
            event_type,
            K_CG_EVENT_LEFT_MOUSE_DOWN
                | K_CG_EVENT_LEFT_MOUSE_UP
                | K_CG_EVENT_RIGHT_MOUSE_DOWN
                | K_CG_EVENT_SCROLL_WHEEL
        ) {
            let pt = CGEventGetLocation(event);
            let tick_ms = TAP_START
                .get_or_init(Instant::now)
                .elapsed()
                .as_millis() as u64;
            let raw = RawMouseEvent {
                event_type,
                x: pt.x.round() as i32,
                y: pt.y.round() as i32,
                tick_ms,
            };
            if let Some(lock) = MOUSE_SENDER.get() {
                if let Ok(guard) = lock.try_lock() {
                    if let Some(tx) = guard.as_ref() {
                        let _ = tx.try_send(raw);
                    }
                }
            }
        }

        event
    }

    pub fn start_mouse_selection_watcher(
        enabled: Arc<AtomicBool>,
        callbacks: MouseWatcherCallbacks,
    ) {
        let _ = TAP_START.get_or_init(Instant::now);
        let (tx, rx) = sync_channel::<RawMouseEvent>(256);
        let sender_slot = MOUSE_SENDER.get_or_init(|| Mutex::new(None));
        if let Ok(mut guard) = sender_slot.lock() {
            *guard = Some(tx);
        }

        // Consumer thread: gesture detection & own-process filtering off the CGEventTap thread.
        let _ = thread::Builder::new()
            .name("gloss-mouse-consumer".to_string())
            .spawn(move || {
                let mut watcher = MouseWatcherState::new();

                while let Ok(raw) = rx.recv() {
                    if !enabled.load(Ordering::Relaxed) {
                        watcher.reset();
                        continue;
                    }

                    let action = match raw.event_type {
                        K_CG_EVENT_LEFT_MOUSE_DOWN => RawMouseAction::LeftDown,
                        K_CG_EVENT_LEFT_MOUSE_UP => RawMouseAction::LeftUp,
                        K_CG_EVENT_RIGHT_MOUSE_DOWN => RawMouseAction::RightDown,
                        K_CG_EVENT_SCROLL_WHEEL => RawMouseAction::Wheel,
                        _ => continue,
                    };

                    let hit = classify_cursor_hit(raw.x, raw.y);
                    match watcher.handle(action, hit, raw.x, raw.y, raw.tick_ms) {
                        Some(MouseWatcherEffect::HoldTrigger) => {
                            crate::logger::log_info(
                                "mouse",
                                &format!("trigger_press x={} y={}", raw.x, raw.y),
                            );
                            (callbacks.on_trigger_hold)();
                        }
                        Some(MouseWatcherEffect::ClickTrigger) => {
                            crate::logger::log_info(
                                "mouse",
                                &format!("trigger_click x={} y={}", raw.x, raw.y),
                            );
                            (callbacks.on_trigger_click)();
                        }
                        Some(MouseWatcherEffect::ShowTrigger { x, y }) => {
                            (callbacks.on_select)(x, y);
                        }
                        Some(MouseWatcherEffect::DismissTrigger(reason)) => {
                            (callbacks.on_dismiss)(reason);
                        }
                        None => {}
                    }
                }
            });

        // Dedicated macOS thread installing passive CGEventTap once Accessibility permission is granted.
        let _ = thread::Builder::new()
            .name("gloss-mouse-tap".to_string())
            .spawn(move || unsafe {
                let mask: u64 = (1u64 << K_CG_EVENT_LEFT_MOUSE_DOWN)
                    | (1u64 << K_CG_EVENT_LEFT_MOUSE_UP)
                    | (1u64 << K_CG_EVENT_RIGHT_MOUSE_DOWN)
                    | (1u64 << K_CG_EVENT_SCROLL_WHEEL);

                loop {
                    if !is_accessibility_trusted() {
                        thread::sleep(Duration::from_secs(2));
                        continue;
                    }

                    let tap = CGEventTapCreate(
                        K_CG_HID_EVENT_TAP,
                        K_CG_HEAD_INSERT_EVENT_TAP,
                        K_CG_EVENT_TAP_OPTION_LISTEN_ONLY,
                        mask,
                        event_tap_callback,
                        null_mut(),
                    );
                    if tap.is_null() {
                        thread::sleep(Duration::from_secs(2));
                        continue;
                    }

                    ACTIVE_TAP.store(tap, Ordering::SeqCst);
                    let source = CFMachPortCreateRunLoopSource(null(), tap, 0);
                    if source.is_null() {
                        ACTIVE_TAP.store(null_mut(), Ordering::SeqCst);
                        CFRelease(tap as CFTypeRef);
                        thread::sleep(Duration::from_secs(2));
                        continue;
                    }

                    let run_loop = CFRunLoopGetCurrent();
                    CFRunLoopAddSource(run_loop, source, kCFRunLoopCommonModes);
                    CGEventTapEnable(tap, true);
                    crate::logger::log_info("mouse", "CGEventTap installed");
                    CFRunLoopRun();

                    ACTIVE_TAP.store(null_mut(), Ordering::SeqCst);
                    CFRelease(source as CFTypeRef);
                    CFRelease(tap as CFTypeRef);
                    break;
                }
            });
    }
}

#[cfg(all(not(windows), not(target_os = "macos")))]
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

    pub fn configure_main_window_macos(_ns_window_isize: isize) {}

    pub fn activate_app_macos() {}

    pub fn register_own_windows(_main_isize: isize, _trigger_isize: isize) {}

    pub fn classify_cursor_hit(_x: i32, _y: i32) -> CursorHit {
        CursorHit::Outside
    }

    pub fn is_cursor_in_own_process(_x: i32, _y: i32) -> bool {
        false
    }

    pub fn start_mouse_selection_watcher(
        _enabled: Arc<AtomicBool>,
        _callbacks: MouseWatcherCallbacks,
    ) {
    }
}

pub use win_impl::{
    activate_app_macos, apply_no_activate_style, capture_selected_text, clamp_window_to_monitor,
    classify_cursor_hit, configure_main_window_macos, get_cursor_pos, hide_window_no_activate,
    is_cursor_in_own_process, register_own_windows, show_window_no_activate,
    start_mouse_selection_watcher,
};

#[cfg(windows)]
pub use win_impl::classify_hwnd_against_process;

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
}
