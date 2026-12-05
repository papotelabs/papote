use super::*;

fn observed(cause: Cause) -> Observed {
    Observed {
        cause,
        delivery: 0,
        foreground: Foreground::Ours,
        visible: true,
        minimized: false,
        focused: true,
        age_ms: 0,
    }
}

fn lparam(x: i16, y: i16) -> isize {
    ((y as u16 as isize) << 16) | (x as u16 as isize)
}

#[test]
fn lparam_tells_the_mouse_from_the_keyboard() {
    assert_eq!(Via::from_lparam(lparam(0, -1)), Via::Accelerator);
    assert_eq!(Via::from_lparam(0), Via::NoPosition);
    assert_eq!(
        Via::from_lparam(lparam(2540, 12)),
        Via::Mouse { x: 2540, y: 12 }
    );
    // A monitor left of the primary one has negative coordinates.
    assert_eq!(
        Via::from_lparam(lparam(-1900, 8)),
        Via::Mouse { x: -1900, y: 8 }
    );
}

#[test]
fn a_click_on_the_close_button() {
    let close = SystemClose {
        via: Via::Mouse { x: 2540, y: 12 },
        delivery: 0,
    };
    assert_eq!(
        describe(Some(&observed(Cause::SystemClose(close)))),
        "system close: mouse at (2540, 12); SC_CLOSE posted, or sent from the window's own \
         thread; WM_CLOSE posted, or sent from the window's own thread; foreground: this \
         window; window visible, focused"
    );
}

#[test]
fn alt_f4_sent_across_threads() {
    let close = SystemClose {
        via: Via::Accelerator,
        delivery: ISMEX_SEND,
    };
    let text = describe(Some(&observed(Cause::SystemClose(close))));
    assert!(
        text.starts_with(
            "system close: keyboard, Alt+F4; SC_CLOSE sent from another thread or process; "
        ),
        "{text}"
    );
}

#[test]
fn a_wm_close_from_another_program() {
    let mut o = observed(Cause::Outside);
    o.foreground = Foreground::Other {
        pid: 4242,
        exe: Some("msedge.exe".into()),
    };
    o.focused = false;
    o.minimized = true;
    o.age_ms = 1_500;
    assert_eq!(
        describe(Some(&o)),
        "WM_CLOSE from outside, no system command; WM_CLOSE posted, or sent from the window's \
         own thread; foreground: msedge.exe (pid 4242); window visible and minimized, not \
         focused; seen 1500 ms before this line"
    );
}

#[test]
fn a_wm_close_after_a_system_close_had_returned() {
    let close = SystemClose {
        via: Via::NoPosition,
        delivery: ISMEX_SEND | ISMEX_REPLIED,
    };
    let text = describe(Some(&observed(Cause::AfterSystemClose { close, ms: 40 })));
    assert!(
        text.starts_with(
            "WM_CLOSE 40 ms after a system close that had returned (system close: no position: \
             window menu by keyboard, or sent by a program; SC_CLOSE sent from another thread \
             or process, already replied to); "
        ),
        "{text}"
    );
}

#[test]
fn unknown_foreground_and_no_hook() {
    let mut o = observed(Cause::Outside);
    o.foreground = Foreground::Other { pid: 7, exe: None };
    o.delivery = ISMEX_NOTIFY;
    let text = describe(Some(&o));
    assert!(
        text.contains("foreground: unknown process (pid 7)"),
        "{text}"
    );
    assert!(
        text.contains("WM_CLOSE sent by SendNotifyMessage from another thread or process"),
        "{text}"
    );
    assert_eq!(describe(None), "no WM_CLOSE seen by the close hook");
}

// ---------- hostile sources ----------

#[test]
fn any_lparam_reads_as_one_of_the_three_ways() {
    assert_eq!(Via::from_lparam(-1), Via::Accelerator, "every bit set");
    assert_eq!(
        Via::from_lparam(isize::MIN),
        Via::NoPosition,
        "only bits past 32"
    );
    assert_eq!(Via::from_lparam(isize::MAX), Via::Accelerator);
    assert_eq!(Via::from_lparam(0xffff), Via::Mouse { x: -1, y: 0 });
    assert_eq!(
        Via::from_lparam(lparam(i16::MIN, i16::MAX)),
        Via::Mouse {
            x: i16::MIN,
            y: i16::MAX
        }
    );
    // Bits above the low 32 are not a position.
    assert_eq!(
        Via::from_lparam(0x1_0000_0000 | lparam(3, 4)),
        Via::Mouse { x: 3, y: 4 }
    );
}

#[test]
fn every_delivery_flag_has_a_wording() {
    assert_eq!(
        delivery(u32::MAX),
        "sent by SendNotifyMessage from another thread or process, already replied to"
    );
    assert_eq!(
        delivery(ISMEX_CALLBACK),
        "sent by SendMessageCallback from another thread or process"
    );
    assert_eq!(
        delivery(ISMEX_REPLIED),
        "posted, or sent from the window's own thread, already replied to"
    );
}

#[test]
fn a_close_after_a_system_close_and_one_with_nothing_known() {
    let close = SystemClose {
        via: Via::NoPosition,
        delivery: ISMEX_SEND | ISMEX_REPLIED,
    };
    let mut o = observed(Cause::AfterSystemClose { close, ms: 4_999 });
    o.foreground = Foreground::Other { pid: 0, exe: None };
    o.visible = false;
    o.age_ms = 999;
    assert_eq!(
        describe(Some(&o)),
        "WM_CLOSE 4999 ms after a system close that had returned (system close: no position: \
         window menu by keyboard, or sent by a program; SC_CLOSE sent from another thread or \
         process, already replied to); WM_CLOSE posted, or sent from the window's own thread; \
         foreground: unknown process (pid 0); window hidden, focused"
    );
    o.foreground = Foreground::None;
    assert!(describe(Some(&o)).contains("; no foreground window;"));
    assert_eq!(describe(None), "no WM_CLOSE seen by the close hook");
}

#[test]
fn a_hostile_executable_path_gives_its_last_part_only() {
    for (path, name) in [
        (r"C:\Program Files\Edge\msedge.exe", "msedge.exe"),
        ("relative.exe", "relative.exe"),
        ("", ""),
        (r"C:\", ""),
        (r"a/b\c.exe", "c.exe"),
        (r"\?\UNC\server\share\évil.exe", "évil.exe"),
        ("a/x;y & z.exe", "x;y & z.exe"),
    ] {
        assert_eq!(file_name(path), name, "{path:?}");
    }
    let long = "x".repeat(70_000);
    assert_eq!(file_name(&long).len(), 70_000);
}

#[test]
fn process_names_are_read_for_live_processes_only() {
    let own = exe_name(std::process::id()).expect("this process");
    assert!(own.to_ascii_lowercase().ends_with(".exe"), "{own}");
    assert!(!own.contains(['\\', '/']));
    for pid in [0, 4, u32::MAX, u32::MAX - 3] {
        let name = exe_name(pid);
        assert!(
            name.as_deref().is_none_or(|n| !n.contains(['\\', '/'])),
            "{pid}: {name:?}"
        );
    }
}

mod window {
    //! The hook on a real, hidden window of this thread: the messages a person's close and
    //! another program's `WM_CLOSE` send, observed and passed on.

    use super::*;
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, IsWindow, SendMessageW, WINDOW_EX_STYLE, WS_OVERLAPPED,
    };
    use windows::core::w;

    #[allow(unsafe_code)] // reason: Win32 calls on a window this test makes and closes.
    fn hidden_window() -> HWND {
        // SAFETY: a plain window of a system class, on this thread, with no parent.
        let hwnd = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("STATIC"),
                w!("papote close test"),
                WS_OVERLAPPED,
                0,
                0,
                10,
                10,
                None,
                None,
                None,
                None,
            )
        }
        .expect("a window");
        subclass(hwnd).expect("subclassed");
        hwnd
    }

    #[allow(unsafe_code)] // reason: Win32 calls on a window this test makes and closes.
    fn send(hwnd: HWND, msg: u32, wparam: usize, lparam: isize) {
        // SAFETY: the window is this thread's own; the message is answered before the return.
        unsafe {
            SendMessageW(hwnd, msg, Some(WPARAM(wparam)), Some(LPARAM(lparam)));
        }
    }

    #[allow(unsafe_code)] // reason: as above.
    fn alive(hwnd: HWND) -> bool {
        // SAFETY: a handle query, valid for any value.
        unsafe { IsWindow(Some(hwnd)) }.as_bool()
    }

    /// One test, in order: the hook's state is the process's own.
    #[test]
    fn closes_are_observed_and_passed_on() {
        *state() = State {
            inside: None,
            last: None,
            seen: None,
        };
        // A person's close: SC_CLOSE, from which Windows sends WM_CLOSE, which destroys the
        // window (the hook removes itself at WM_NCDESTROY).
        let hwnd = hidden_window();
        send(hwnd, WM_SYSCOMMAND, SC_CLOSE as usize, lparam(10, 20));
        assert!(!alive(hwnd), "the close went on to the window");
        let said = take();
        assert!(
            said.starts_with("system close: mouse at (10, 20); SC_CLOSE posted"),
            "{said}"
        );
        assert!(said.contains("window hidden"), "{said}");
        assert_eq!(take(), "no WM_CLOSE seen by the close hook", "taken once");

        // A WM_CLOSE alone, soon after: tied to that system close.
        let hwnd = hidden_window();
        send(hwnd, WM_CLOSE, 0, 0);
        assert!(!alive(hwnd));
        let said = take();
        assert!(said.starts_with("WM_CLOSE "), "{said}");
        assert!(
            said.contains("ms after a system close that had returned"),
            "{said}"
        );

        // With no system close known: from outside. Other messages pass untouched.
        state().last = None;
        let hwnd = hidden_window();
        send(hwnd, WM_SYSCOMMAND, 0xF020, 0); // SC_MINIMIZE: not a close.
        send(hwnd, WM_CLOSE, 0, -1);
        let said = take();
        assert!(said.starts_with("WM_CLOSE from outside"), "{said}");
    }
}
