use std::sync::atomic::AtomicU64;

use gloss_lib::logger::{append_log_to, format_log_line};
use gloss_lib::selection::{
    point_in_rect, CursorHit, MouseWatcherEffect, MouseWatcherState, RawMouseAction,
};
use gloss_lib::try_claim_trigger_run;

#[test]
fn e2e_drag_outside_then_click_trigger_fires_click_without_dismiss() {
    let mut watcher = MouseWatcherState::new();

    // 1. User drags text in an external app (e.g. Chrome/VS Code).
    assert_eq!(
        watcher.handle(RawMouseAction::LeftDown, CursorHit::Outside, 400, 300, 1_000),
        Some(MouseWatcherEffect::DismissTrigger("outside_left_down"))
    );
    assert_eq!(
        watcher.handle(RawMouseAction::LeftUp, CursorHit::Outside, 580, 300, 1_220),
        Some(MouseWatcherEffect::ShowTrigger { x: 580, y: 300 })
    );

    // 2. User clicks the floating #trigger icon: LeftDown MUST hold (never dismiss!),
    //    and LeftUp MUST fire ClickTrigger.
    assert_eq!(
        watcher.handle(RawMouseAction::LeftDown, CursorHit::Trigger, 595, 272, 1_600),
        Some(MouseWatcherEffect::HoldTrigger)
    );
    assert_eq!(
        watcher.handle(RawMouseAction::LeftUp, CursorHit::Trigger, 595, 272, 1_660),
        Some(MouseWatcherEffect::ClickTrigger)
    );
}

#[test]
fn e2e_double_click_outside_then_click_trigger() {
    let mut watcher = MouseWatcherState::new();

    assert_eq!(
        watcher.handle(RawMouseAction::LeftDown, CursorHit::Outside, 320, 420, 2_000),
        Some(MouseWatcherEffect::DismissTrigger("outside_left_down"))
    );
    assert_eq!(
        watcher.handle(RawMouseAction::LeftUp, CursorHit::Outside, 320, 420, 2_040),
        None
    );
    assert_eq!(
        watcher.handle(RawMouseAction::LeftDown, CursorHit::Outside, 322, 421, 2_180),
        Some(MouseWatcherEffect::DismissTrigger("outside_left_down"))
    );
    assert_eq!(
        watcher.handle(RawMouseAction::LeftUp, CursorHit::Outside, 322, 421, 2_230),
        Some(MouseWatcherEffect::ShowTrigger { x: 322, y: 421 })
    );

    assert_eq!(
        watcher.handle(RawMouseAction::LeftDown, CursorHit::Trigger, 336, 390, 2_700),
        Some(MouseWatcherEffect::HoldTrigger)
    );
    assert_eq!(
        watcher.handle(RawMouseAction::LeftUp, CursorHit::Trigger, 336, 390, 2_750),
        Some(MouseWatcherEffect::ClickTrigger)
    );
}

#[test]
fn e2e_press_trigger_then_drag_off_cancels_cleanly_without_translating() {
    let mut watcher = MouseWatcherState::new();

    // Drag off onto an external window
    assert_eq!(
        watcher.handle(RawMouseAction::LeftDown, CursorHit::Trigger, 500, 500, 3_000),
        Some(MouseWatcherEffect::HoldTrigger)
    );
    assert_eq!(
        watcher.handle(RawMouseAction::LeftUp, CursorHit::Outside, 620, 520, 3_180),
        Some(MouseWatcherEffect::DismissTrigger("trigger_click_cancelled"))
    );

    // Drag off onto Gloss main window
    assert_eq!(
        watcher.handle(RawMouseAction::LeftDown, CursorHit::Trigger, 500, 500, 4_000),
        Some(MouseWatcherEffect::HoldTrigger)
    );
    assert_eq!(
        watcher.handle(RawMouseAction::LeftUp, CursorHit::Main, 420, 480, 4_120),
        Some(MouseWatcherEffect::DismissTrigger("trigger_click_cancelled"))
    );
}

#[test]
fn e2e_right_click_and_wheel_dismiss_trigger() {
    let mut watcher = MouseWatcherState::new();

    assert_eq!(
        watcher.handle(RawMouseAction::RightDown, CursorHit::Trigger, 100, 100, 1_000),
        Some(MouseWatcherEffect::DismissTrigger("trigger_right_click"))
    );
    assert_eq!(
        watcher.handle(RawMouseAction::Wheel, CursorHit::Trigger, 100, 100, 1_100),
        Some(MouseWatcherEffect::DismissTrigger("trigger_wheel"))
    );
    assert_eq!(
        watcher.handle(RawMouseAction::Wheel, CursorHit::Outside, 300, 300, 1_200),
        Some(MouseWatcherEffect::DismissTrigger("outside_wheel"))
    );
}

#[test]
fn e2e_outside_click_dismisses_old_pill_and_still_detects_new_selection() {
    let mut watcher = MouseWatcherState::new();

    // Selection 1
    let _ = watcher.handle(RawMouseAction::LeftDown, CursorHit::Outside, 100, 100, 1_000);
    assert_eq!(
        watcher.handle(RawMouseAction::LeftUp, CursorHit::Outside, 220, 100, 1_200),
        Some(MouseWatcherEffect::ShowTrigger { x: 220, y: 100 })
    );

    // User ignores pill and immediately starts Selection 2 elsewhere
    assert_eq!(
        watcher.handle(RawMouseAction::LeftDown, CursorHit::Outside, 100, 250, 2_000),
        Some(MouseWatcherEffect::DismissTrigger("outside_left_down"))
    );
    assert_eq!(
        watcher.handle(RawMouseAction::LeftUp, CursorHit::Outside, 280, 250, 2_250),
        Some(MouseWatcherEffect::ShowTrigger { x: 280, y: 250 })
    );
}

#[test]
fn e2e_selecting_inside_main_window_never_pops_trigger() {
    let mut watcher = MouseWatcherState::new();

    // Drag inside main window
    assert_eq!(
        watcher.handle(RawMouseAction::LeftDown, CursorHit::Main, 200, 200, 1_000),
        Some(MouseWatcherEffect::DismissTrigger("main_left_down"))
    );
    assert_eq!(
        watcher.handle(RawMouseAction::LeftUp, CursorHit::Main, 340, 200, 1_240),
        None
    );

    // Double-click inside main window
    let _ = watcher.handle(RawMouseAction::LeftDown, CursorHit::Main, 210, 210, 2_000);
    assert_eq!(
        watcher.handle(RawMouseAction::LeftUp, CursorHit::Main, 210, 210, 2_030),
        None
    );
    let _ = watcher.handle(RawMouseAction::LeftDown, CursorHit::Main, 210, 210, 2_120);
    assert_eq!(
        watcher.handle(RawMouseAction::LeftUp, CursorHit::Main, 210, 210, 2_150),
        None
    );
}

#[test]
fn e2e_dual_path_dedup_allows_strictly_one_execution_per_click() {
    let last_run = AtomicU64::new(0);

    // Native hook wins at t=1000ms
    assert!(try_claim_trigger_run(&last_run, 1_000, 350));
    // WebView IPC arrives 14ms later -> must be deduplicated
    assert!(!try_claim_trigger_run(&last_run, 1_014, 350));
    // Still inside 350ms window at t=1349ms -> skipped
    assert!(!try_claim_trigger_run(&last_run, 1_349, 350));
    // Next real click at t=1350ms -> allowed
    assert!(try_claim_trigger_run(&last_run, 1_350, 350));
}

#[test]
fn e2e_point_in_rect_boundaries() {
    assert!(point_in_rect(100, 200, 100, 200, 140, 240));
    assert!(point_in_rect(139, 239, 100, 200, 140, 240));
    assert!(!point_in_rect(140, 220, 100, 200, 140, 240));
    assert!(!point_in_rect(120, 240, 100, 200, 140, 240));
    assert!(!point_in_rect(99, 220, 100, 200, 140, 240));
}

#[test]
fn e2e_logger_appends_and_rotates_cleanly() {
    let dir = std::env::temp_dir().join(format!("gloss-e2e-log-{}", std::process::id()));
    let log_file = dir.join("logs").join("gloss.log");
    let backup_file = dir.join("logs").join("gloss.log.1");
    let _ = std::fs::remove_dir_all(&dir);

    let line1 = format_log_line(1_796_860_800_000, 777, "trigger", "show cursor=(10,20)");
    let line2 = format_log_line(1_796_860_800_500, 777, "mouse", "trigger_click x=22 y=12");

    append_log_to(&log_file, &line1, 100).expect("write line1");
    append_log_to(&log_file, &line2, 100).expect("write line2");
    append_log_to(&log_file, &line2, 100).expect("write line3 triggers rotation");

    assert!(backup_file.exists(), "rotated backup file should exist");
    let current = std::fs::read_to_string(&log_file).expect("read active log");
    assert!(current.contains("trigger_click x=22 y=12"));

    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(windows)]
#[test]
fn e2e_win32_nested_child_hwnd_and_no_activate_visibility_roundtrip() {
    use gloss_lib::selection::{
        apply_no_activate_style, classify_hwnd_against_process, hide_window_no_activate,
        show_window_no_activate,
    };
    use windows::core::w;
    use windows::Win32::Foundation::{HWND, RECT};
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DestroyWindow, GetWindowLongPtrW, GetWindowRect, IsWindowVisible,
        GWL_EXSTYLE, WINDOW_EX_STYLE, WS_CHILD, WS_EX_APPWINDOW, WS_EX_NOACTIVATE,
        WS_EX_TOOLWINDOW, WS_POPUP,
    };

    unsafe {
        // Create real Win32 top-level windows simulating Gloss's #trigger, #main, and an external app.
        let trigger_parent = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            w!("STATIC"),
            w!("GlossTriggerTest"),
            WS_POPUP,
            120,
            140,
            40,
            40,
            HWND::default(),
            None,
            None,
            None,
        )
        .expect("create trigger parent window");

        let main_parent = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            w!("STATIC"),
            w!("GlossMainTest"),
            WS_POPUP,
            300,
            200,
            464,
            520,
            HWND::default(),
            None,
            None,
            None,
        )
        .expect("create main parent window");

        let foreign_top = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            w!("STATIC"),
            w!("ForeignAppTest"),
            WS_POPUP,
            800,
            200,
            400,
            300,
            HWND::default(),
            None,
            None,
            None,
        )
        .expect("create foreign top-level window");

        // Nested child hierarchy mirroring WebView2: trigger_parent -> Chrome_WidgetWin_1 -> RenderHost
        let trigger_mid = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            w!("STATIC"),
            w!("WebViewHostMid"),
            WS_CHILD,
            0,
            0,
            40,
            40,
            trigger_parent,
            None,
            None,
            None,
        )
        .expect("create trigger mid child");

        let trigger_leaf = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            w!("STATIC"),
            w!("WebViewRenderLeaf"),
            WS_CHILD,
            0,
            0,
            40,
            40,
            trigger_mid,
            None,
            None,
            None,
        )
        .expect("create trigger leaf child");

        let main_leaf = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            w!("STATIC"),
            w!("MainWebViewLeaf"),
            WS_CHILD,
            0,
            0,
            464,
            520,
            main_parent,
            None,
            None,
            None,
        )
        .expect("create main leaf child");

        let trigger_isize = trigger_parent.0 as isize;
        let main_isize = main_parent.0 as isize;

        // Even with a non-matching PID (simulating msedgewebview2.exe child HWND), GA_ROOT
        // resolution MUST still classify nested children back to Trigger / Main!
        let simulated_other_pid = 999_999_u32;
        assert_eq!(
            classify_hwnd_against_process(
                trigger_leaf.0 as isize,
                simulated_other_pid,
                main_isize,
                trigger_isize,
            ),
            CursorHit::Trigger
        );
        assert_eq!(
            classify_hwnd_against_process(
                main_leaf.0 as isize,
                simulated_other_pid,
                main_isize,
                trigger_isize,
            ),
            CursorHit::Main
        );
        assert_eq!(
            classify_hwnd_against_process(
                foreign_top.0 as isize,
                simulated_other_pid,
                main_isize,
                trigger_isize,
            ),
            CursorHit::Outside
        );

        // Verify WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW style application & visibility roundtrip.
        apply_no_activate_style(trigger_isize);
        let ex_style = GetWindowLongPtrW(trigger_parent, GWL_EXSTYLE);
        assert_ne!(ex_style & (WS_EX_NOACTIVATE.0 as isize), 0);
        assert_ne!(ex_style & (WS_EX_TOOLWINDOW.0 as isize), 0);
        assert_eq!(ex_style & (WS_EX_APPWINDOW.0 as isize), 0);

        assert!(!IsWindowVisible(trigger_parent).as_bool());
        show_window_no_activate(trigger_isize);
        assert!(IsWindowVisible(trigger_parent).as_bool());

        let mut rect = RECT::default();
        GetWindowRect(trigger_parent, &mut rect).expect("GetWindowRect");
        assert!(point_in_rect(
            135,
            155,
            rect.left,
            rect.top,
            rect.right,
            rect.bottom
        ));
        assert!(!point_in_rect(
            200,
            200,
            rect.left,
            rect.top,
            rect.right,
            rect.bottom
        ));

        hide_window_no_activate(trigger_isize);
        assert!(!IsWindowVisible(trigger_parent).as_bool());

        let _ = DestroyWindow(foreign_top);
        let _ = DestroyWindow(main_parent);
        let _ = DestroyWindow(trigger_parent);
    }
}
