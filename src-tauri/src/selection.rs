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

#[cfg(windows)]
mod win_impl {
    use super::*;
    use std::ffi::c_void;
    use std::mem::size_of;
    use std::ptr::copy_nonoverlapping;
    use std::sync::{
        mpsc::{sync_channel, SyncSender},
        Mutex, OnceLock,
    };
    use std::thread;
    use std::time::Duration;

    use windows::core::Interface;
    use windows::Win32::Foundation::{
        GlobalFree, HANDLE, HGLOBAL, HWND, LPARAM, LRESULT, POINT, RPC_E_CHANGED_MODE, S_FALSE,
        S_OK, WPARAM,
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
        CallNextHookEx, DispatchMessageW, GetCursorPos, GetMessageW, GetWindowLongPtrW,
        GetWindowThreadProcessId, SetWindowLongPtrW, SetWindowPos, SetWindowsHookExW, ShowWindow,
        TranslateMessage, UnhookWindowsHookEx, WindowFromPoint, GWL_EXSTYLE, HHOOK, HWND_TOPMOST,
        MSG, MSLLHOOKSTRUCT, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
        SWP_NOZORDER, SWP_SHOWWINDOW, SW_HIDE, SW_SHOWNOACTIVATE, WH_MOUSE_LL, WM_LBUTTONDOWN,
        WM_LBUTTONUP, WM_MOUSEWHEEL, WM_RBUTTONDOWN, WS_EX_APPWINDOW, WS_EX_NOACTIVATE,
        WS_EX_TOOLWINDOW,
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
        if let Some(text) = capture_via_uia() {
            return Some(text);
        }
        capture_via_clipboard_lossless()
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

    pub fn is_cursor_in_own_process(x: i32, y: i32) -> bool {
        let hwnd = unsafe { WindowFromPoint(POINT { x, y }) };
        if hwnd.0.is_null() {
            return false;
        }
        let mut pid: u32 = 0;
        unsafe {
            let _ = GetWindowThreadProcessId(hwnd, Some(&mut pid));
        }
        pid != 0 && pid == std::process::id()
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
        on_select: Box<dyn Fn(i32, i32) + Send + Sync>,
        on_dismiss: Box<dyn Fn() + Send + Sync>,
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
                let mut detector = SelectionGestureDetector::new();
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
                        detector.reset();
                        continue;
                    }

                    if is_cursor_in_own_process(raw.x, raw.y) {
                        detector.reset();
                        continue;
                    }

                    // Any click or scroll outside Gloss immediately dismisses an open trigger pill.
                    if matches!(raw.msg, WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MOUSEWHEEL) {
                        on_dismiss();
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
                        WM_RBUTTONDOWN | WM_MOUSEWHEEL => {
                            detector.reset();
                            continue;
                        }
                        _ => continue,
                    };

                    if let Some(gesture) = detector.feed(event) {
                        let (x, y) = gesture.pos();
                        on_select(x, y);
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
        _on_select: Box<dyn Fn(i32, i32) + Send + Sync>,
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
}
