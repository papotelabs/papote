use super::*;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, GetClientRect, GetForegroundWindow, SHOW_WINDOW_CMD,
    SW_SHOWNOACTIVATE, ShowWindow, WS_EX_NOACTIVATE, WS_OVERLAPPEDWINDOW,
};
use windows::core::w;

/// A standard frame at 100 %: 8 px each side and below, 31 px above.
const FRAME: (i32, i32) = (16, 39);

/// 1016 x 739 with its frame at 100, 80: 1000 x 700 inside.
const RESTORE: RECT = RECT {
    left: 100,
    top: 80,
    right: 1116,
    bottom: 819,
};

fn raw(show: SHOW_WINDOW_CMD, window: Option<RECT>) -> Raw {
    Raw {
        show: show.0 as u32,
        restores_maximized: false,
        restore: RESTORE,
        window,
        work_offset: (0, 0),
        frame: FRAME,
    }
}

fn normal(x: i32, y: i32, width: u32, height: u32) -> Option<NormalRect> {
    Some(NormalRect::new(x, y, width, height).unwrap())
}

#[test]
fn a_normal_window_is_where_it_is_seen_not_where_it_would_restore_to() {
    // Snapped to the left half of a 1920 x 1080 screen: still "normal" for Windows.
    let snapped = RECT {
        left: -7,
        top: 0,
        right: 967,
        bottom: 1047,
    };
    let seen = read(&raw(SW_SHOWNORMAL, Some(snapped)));
    assert_eq!(
        seen,
        Seen {
            maximized: false,
            normal: normal(-7, 0, 958, 1008),
        }
    );
    // Its rectangle not answered: the restore rectangle is the next best.
    let seen = read(&raw(SW_SHOWNORMAL, None));
    assert_eq!(seen.normal, normal(100, 80, 1000, 700));
}

#[test]
fn a_maximised_window_gives_its_restore_rectangle() {
    let filling = RECT {
        left: -8,
        top: -8,
        right: 1928,
        bottom: 1048,
    };
    let seen = read(&raw(SW_SHOWMAXIMIZED, Some(filling)));
    assert_eq!(
        seen,
        Seen {
            maximized: true,
            normal: normal(100, 80, 1000, 700),
        }
    );
}

#[test]
fn a_minimised_window_is_what_it_goes_back_to() {
    let parked = RECT {
        left: -32000,
        top: -32000,
        right: -31840,
        bottom: -31972,
    };
    let mut minimised = raw(SW_SHOWMINIMIZED, Some(parked));
    assert_eq!(
        read(&minimised),
        Seen {
            maximized: false,
            normal: normal(100, 80, 1000, 700),
        }
    );
    minimised.restores_maximized = true;
    assert_eq!(
        read(&minimised),
        Seen {
            maximized: true,
            normal: normal(100, 80, 1000, 700),
        }
    );
    // The flag alone, on a window that is shown, says nothing.
    let mut shown = raw(SW_SHOWNORMAL, Some(RESTORE));
    shown.restores_maximized = true;
    assert!(!read(&shown).maximized);
}

#[test]
fn a_taskbar_at_the_top_or_left_is_added_back_to_the_restore_rectangle() {
    let mut maximised = raw(SW_SHOWMAXIMIZED, None);
    maximised.work_offset = (60, 40);
    assert_eq!(read(&maximised).normal, normal(160, 120, 1000, 700));
    // A normal window's own rectangle is in screen coordinates already.
    let mut shown = raw(SW_SHOWNORMAL, Some(RESTORE));
    shown.work_offset = (60, 40);
    assert_eq!(read(&shown).normal, normal(100, 80, 1000, 700));
}

#[test]
fn a_rectangle_with_nothing_inside_its_frame_is_no_normal_rectangle() {
    let everything = RECT {
        left: i32::MIN,
        top: i32::MIN,
        right: i32::MAX,
        bottom: i32::MAX,
    };
    for (restore, work_offset) in [
        (RECT::default(), (0, 0)),
        // As wide as its frame.
        (
            RECT {
                left: 100,
                top: 80,
                right: 116,
                bottom: 819,
            },
            (0, 0),
        ),
        // Inside out.
        (
            RECT {
                left: 100,
                top: 80,
                right: 90,
                bottom: 70,
            },
            (0, 0),
        ),
        // Numbers at the ends of their range: nothing overflows.
        (everything, (0, 0)),
        (everything, (i32::MAX, i32::MIN)),
        (RESTORE, (i32::MAX, i32::MAX)),
    ] {
        let mut odd = raw(SW_SHOWMAXIMIZED, None);
        odd.restore = restore;
        odd.work_offset = work_offset;
        assert_eq!(
            read(&odd),
            Seen {
                maximized: true,
                normal: None,
            },
            "{restore:?}"
        );
    }
}

mod window {
    //! Real, hidden windows of this thread: what Windows answers for them.

    use super::*;

    /// A hidden top-level window with a standard frame, 900 x 700 at 100, 120.
    #[allow(unsafe_code)] // reason: Win32 calls on a window this test makes and closes.
    fn hidden_window(state: WINDOW_STYLE) -> HWND {
        // SAFETY: a plain window of a system class, on this thread, with no parent.
        unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("STATIC"),
                w!("papote placement test"),
                WS_OVERLAPPEDWINDOW | state,
                100,
                120,
                900,
                700,
                None,
                None,
                None,
                None,
            )
        }
        .expect("a window")
    }

    /// The size of the window's client area, measured.
    #[allow(unsafe_code)] // reason: as above.
    fn client(hwnd: HWND) -> (u32, u32) {
        let mut rect = RECT::default();
        // SAFETY: the window is this thread's own; `rect` is a local to fill.
        unsafe { GetClientRect(hwnd, &mut rect) }.expect("a client area");
        (
            u32::try_from(rect.right).unwrap(),
            u32::try_from(rect.bottom).unwrap(),
        )
    }

    #[allow(unsafe_code)] // reason: as above.
    fn close(hwnd: HWND) {
        // SAFETY: the window is this thread's own.
        unsafe { DestroyWindow(hwnd) }.expect("closed");
    }

    #[test]
    fn a_window_is_seen_where_it_is_with_its_inner_size_as_measured() {
        let hwnd = hidden_window(WINDOW_STYLE(0));
        let (width, height) = client(hwnd);
        assert!(width < 900 && height < 700, "a framed window");
        let seen = seen(hwnd);
        close(hwnd);
        assert_eq!(
            seen,
            Some(Seen {
                maximized: false,
                normal: normal(100, 120, width, height),
            })
        );
    }

    #[test]
    fn a_window_made_maximised_gives_the_rectangle_it_restores_to() {
        let twin = hidden_window(WINDOW_STYLE(0));
        let (width, height) = client(twin);
        close(twin);
        let hwnd = hidden_window(WS_MAXIMIZE);
        let seen = seen(hwnd);
        close(hwnd);
        assert_eq!(
            seen,
            Some(Seen {
                maximized: true,
                normal: normal(100, 120, width, height),
            })
        );
    }

    #[test]
    fn a_handle_that_is_no_window_is_not_seen() {
        assert_eq!(seen(HWND(std::ptr::dangling_mut())), None);
        let hwnd = hidden_window(WINDOW_STYLE(0));
        close(hwnd);
        assert_eq!(seen(hwnd), None);
        // Nor settled: nothing happens.
        settle(hwnd, NormalRect::new(300, 200, 640, 500).unwrap());
    }

    #[allow(unsafe_code)] // reason: as above.
    fn visible(hwnd: HWND) -> bool {
        // SAFETY: a handle query, valid for any value.
        unsafe { IsWindowVisible(hwnd) }.as_bool()
    }

    #[test]
    fn a_settled_window_has_the_rectangle_asked_for_and_is_not_shown() {
        let wanted = NormalRect::new(300, 200, 640, 500).unwrap();
        let hwnd = hidden_window(WINDOW_STYLE(0));
        assert!(settle_once(hwnd, wanted), "it was elsewhere: set");
        assert!(!settle_once(hwnd, wanted), "it is there: nothing to set");
        let (seen, inside, shown) = (seen(hwnd), client(hwnd), visible(hwnd));
        close(hwnd);
        assert_eq!(
            seen,
            Some(Seen {
                maximized: false,
                normal: Some(wanted),
            })
        );
        assert_eq!(inside, (640, 500), "the inner size, as measured");
        assert!(!shown, "a hidden window stays hidden");
    }

    #[test]
    fn a_settled_maximised_window_stays_maximised_and_restores_to_the_rectangle() {
        let wanted = NormalRect::new(300, 200, 640, 500).unwrap();
        let hwnd = hidden_window(WS_MAXIMIZE);
        let filling = client(hwnd);
        settle(hwnd, wanted);
        let (seen, inside, shown) = (seen(hwnd), client(hwnd), visible(hwnd));
        close(hwnd);
        assert_eq!(
            seen,
            Some(Seen {
                maximized: true,
                normal: Some(wanted),
            })
        );
        assert_eq!(inside, filling, "still filling the screen");
        assert!(!shown, "a hidden window stays hidden");
    }

    /// A window that is shown, yet with nothing to see: far off every screen, without a taskbar
    /// button, never activated.
    #[allow(unsafe_code)] // reason: as above.
    fn shown_out_of_sight() -> HWND {
        // SAFETY: a plain window of a system class, on this thread, with no parent.
        unsafe {
            let hwnd = CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                w!("STATIC"),
                w!("papote placement test"),
                WS_OVERLAPPEDWINDOW,
                30_000,
                30_000,
                900,
                700,
                None,
                None,
                None,
                None,
            )
            .expect("a window");
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            hwnd
        }
    }

    #[allow(unsafe_code)] // reason: as above.
    fn in_front() -> HWND {
        // SAFETY: no arguments; returns a handle or null.
        unsafe { GetForegroundWindow() }
    }

    #[test]
    fn a_shown_window_is_settled_where_asked_and_stays_behind() {
        let wanted = NormalRect::new(30_500, 30_200, 640, 500).unwrap();
        let hwnd = shown_out_of_sight();
        assert!(visible(hwnd));
        settle(hwnd, wanted);
        let (seen, inside, shown, front) = (seen(hwnd), client(hwnd), visible(hwnd), in_front());
        close(hwnd);
        assert_eq!(
            seen,
            Some(Seen {
                maximized: false,
                normal: Some(wanted),
            })
        );
        assert_eq!(inside, (640, 500));
        assert!(shown, "a shown window stays shown");
        assert_ne!(front, hwnd, "it did not come in front");
    }
}

#[test]
fn the_frame_is_added_back_around_a_normal_rectangle() {
    let inside = NormalRect::new(100, 80, 1000, 700).unwrap();
    assert_eq!(with_frame(inside, FRAME), Some(RESTORE));
    // And read back, it is the same rectangle.
    let mut maximised = raw(SW_SHOWMAXIMIZED, None);
    maximised.restore = with_frame(inside, FRAME).unwrap();
    assert_eq!(read(&maximised).normal, Some(inside));
    // Numbers no window has give no rectangle, and no overflow.
    let far = NormalRect {
        x: i32::MAX,
        y: i32::MAX,
        width: u32::MAX,
        height: u32::MAX,
    };
    assert_eq!(with_frame(far, (i32::MAX, i32::MAX)), None);
}
