use super::*;

/// A 1920 x 1080 screen at 100 % with a 40 px taskbar at the bottom, at the origin.
const MAIN_SCREEN: Screen = Screen {
    x: 0,
    y: 0,
    width: 1920,
    height: 1040,
    scale: 1.0,
};

/// A 3840 x 2160 screen at 150 % to the right of [`MAIN_SCREEN`].
const SIDE_SCREEN: Screen = Screen {
    x: 1920,
    y: 0,
    width: 3840,
    height: 2100,
    scale: 1.5,
};

fn rect(x: i32, y: i32, width: u32, height: u32) -> NormalRect {
    NormalRect::new(x, y, width, height).unwrap()
}

fn left(maximized: bool, normal: NormalRect) -> Option<WindowMemory> {
    Some(WindowMemory {
        maximized,
        normal: Some(normal),
    })
}

fn open(memory: Option<WindowMemory>) -> Opening {
    opening(memory, &[MAIN_SCREEN, SIDE_SCREEN], Some(MAIN_SCREEN))
}

#[test]
fn nothing_remembered_opens_as_a_first_start() {
    assert_eq!(open(None), Opening::FIRST);
    assert_eq!(
        Opening::FIRST,
        Opening {
            maximized: true,
            width: 1280.0,
            height: 800.0,
            place: Place::System,
        }
    );
}

#[test]
fn a_window_left_unmaximised_opens_where_and_as_large_as_it_was() {
    let got = open(left(false, rect(200, 100, 1000, 700)));
    assert_eq!(
        got,
        Opening {
            maximized: false,
            width: 1000.0,
            height: 700.0,
            place: Place::At {
                logical: (200.0, 100.0),
                exact: rect(200, 100, 1000, 700),
            },
        }
    );
}

#[test]
fn a_window_left_maximised_opens_maximised_over_its_restore_rectangle() {
    let got = open(left(true, rect(200, 100, 1000, 700)));
    assert!(got.maximized);
    assert_eq!((got.width, got.height), (1000.0, 700.0));
    assert_eq!(
        got.place,
        Place::At {
            logical: (200.0, 100.0),
            exact: rect(200, 100, 1000, 700),
        }
    );
}

#[test]
fn without_a_normal_rectangle_only_the_maximised_state_is_kept() {
    let seen = |maximized| {
        open(Some(WindowMemory {
            maximized,
            normal: None,
        }))
    };
    assert_eq!(seen(true), Opening::FIRST);
    assert_eq!(
        seen(false),
        Opening {
            maximized: false,
            ..Opening::FIRST
        }
    );
}

#[test]
fn sizes_and_places_are_given_in_the_logical_pixels_of_the_screen_they_are_on() {
    // On the 150 % screen: 1500 x 900 physical is 1000 x 600 logical.
    let got = open(left(false, rect(2220, 300, 1500, 900)));
    assert_eq!((got.width, got.height), (1000.0, 600.0));
    assert_eq!(
        got.place,
        Place::At {
            logical: (1480.0, 200.0),
            exact: rect(2220, 300, 1500, 900),
        }
    );
}

#[test]
fn a_window_across_two_screens_is_on_the_one_holding_most_of_it() {
    // 300 px on the first screen, 900 on the second.
    let got = open(left(false, rect(1620, 100, 1200, 900)));
    assert_eq!(got.width, 800.0, "scaled by the second screen's 150 %");
    // 900 px on the first screen, 300 on the second.
    let got = open(left(false, rect(1020, 100, 1200, 900)));
    assert_eq!(got.width, 1200.0, "scaled by the first screen's 100 %");
}

#[test]
fn a_place_on_no_screen_is_centred_and_keeps_its_size() {
    for gone in [
        // On a screen to the left that is not there any more.
        rect(-1900, 100, 1000, 700),
        // Below every screen.
        rect(200, 5000, 1000, 700),
        // Above: the title bar could not be caught.
        rect(200, -400, 1000, 700),
        // Only a sliver of the title bar left on the right edge.
        rect(5750, 100, 1000, 700),
        // The title bar under the bottom edge of the work area.
        rect(200, 1030, 1000, 700),
    ] {
        for maximized in [false, true] {
            let got = open(left(maximized, gone));
            assert_eq!(
                got,
                Opening {
                    maximized,
                    width: 1000.0,
                    height: 700.0,
                    place: Place::Centered,
                },
                "{gone:?}"
            );
        }
    }
}

#[test]
fn a_window_partly_off_a_screen_stays_where_it_was() {
    for partly in [
        // Against the left edge, its invisible border outside.
        rect(-8, 0, 1000, 700),
        // Half off the left edge.
        rect(-500, 100, 1000, 700),
        // Most of it under the bottom edge, the title bar still there.
        rect(200, 900, 1000, 700),
        // A little above the top edge.
        rect(200, -10, 1000, 700),
    ] {
        let got = open(left(false, partly));
        assert_eq!(
            got.place,
            Place::At {
                logical: (f64::from(partly.x), f64::from(partly.y)),
                exact: partly,
            },
            "{partly:?}"
        );
    }
}

#[test]
fn a_centred_window_is_sized_for_the_primary_screen() {
    let side_first = opening(
        left(false, rect(-9000, 0, 1500, 900)),
        &[MAIN_SCREEN, SIDE_SCREEN],
        Some(SIDE_SCREEN),
    );
    assert_eq!((side_first.width, side_first.height), (1000.0, 600.0));
    assert_eq!(side_first.place, Place::Centered);
}

#[test]
fn without_any_screen_known_the_place_is_not_trusted() {
    let got = opening(left(false, rect(200, 100, 1000, 700)), &[], None);
    assert_eq!(
        got,
        Opening {
            maximized: false,
            width: 1000.0,
            height: 700.0,
            place: Place::Centered,
        }
    );
}

#[test]
fn the_size_is_never_under_the_smallest_nor_over_the_screen() {
    let small = open(left(false, rect(200, 100, 300, 200)));
    assert_eq!((small.width, small.height), MIN_SIZE);
    // A window from a larger screen than any connected now.
    let memory = left(false, rect(0, 0, 5000, 3000));
    let large = opening(memory, &[MAIN_SCREEN], Some(MAIN_SCREEN));
    assert_eq!((large.width, large.height), (1920.0, 1040.0));
    // At 150 %, the smallest size is 1080 x 720 physical pixels.
    let scaled = open(left(false, rect(2220, 300, 900, 600)));
    assert_eq!((scaled.width, scaled.height), MIN_SIZE);
    let Place::At { exact, .. } = scaled.place else {
        panic!("{scaled:?}");
    };
    assert_eq!(
        exact,
        rect(2220, 300, 1080, 720),
        "the fitted size, exactly"
    );
    // A screen smaller than the smallest window: the smallest size wins.
    let tiny = Screen {
        width: 640,
        height: 400,
        ..MAIN_SCREEN
    };
    let got = opening(left(false, rect(0, 0, 1000, 700)), &[tiny], Some(tiny));
    assert_eq!((got.width, got.height), MIN_SIZE);
}

#[test]
fn a_screen_without_a_usable_scale_counts_as_100_percent() {
    for scale in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        let odd = Screen {
            scale,
            ..MAIN_SCREEN
        };
        let got = opening(left(false, rect(200, 100, 1000, 700)), &[odd], Some(odd));
        assert_eq!((got.width, got.height), (1000.0, 700.0), "{scale}");
        assert!(matches!(got.place, Place::At { .. }), "{scale}");
    }
}

#[test]
fn a_look_that_cannot_tell_the_normal_rectangle_keeps_the_one_known() {
    let before = left(false, rect(200, 100, 1000, 700));
    let maximised = WindowMemory::after(
        before,
        Seen {
            maximized: true,
            normal: None,
        },
    );
    assert_eq!(maximised, left(true, rect(200, 100, 1000, 700)).unwrap());
    let moved = WindowMemory::after(
        Some(maximised),
        Seen {
            maximized: false,
            normal: Some(rect(300, 150, 900, 650)),
        },
    );
    assert_eq!(moved, left(false, rect(300, 150, 900, 650)).unwrap());
    let first = WindowMemory::after(
        None,
        Seen {
            maximized: true,
            normal: None,
        },
    );
    assert_eq!(
        first,
        WindowMemory {
            maximized: true,
            normal: None,
        }
    );
}

#[test]
fn the_file_reads_back_what_was_written() {
    let memory = left(false, rect(-8, 12, 1000, 700)).unwrap();
    let text = serde_json::to_string(&memory).unwrap();
    assert_eq!(
        text,
        r#"{"maximized":false,"normal":{"x":-8,"y":12,"width":1000,"height":700}}"#
    );
    assert_eq!(parse(&text), Ok(memory));
    let bare = WindowMemory {
        maximized: true,
        normal: None,
    };
    assert_eq!(
        serde_json::to_string(&bare).unwrap(),
        r#"{"maximized":true}"#
    );
    assert_eq!(parse(r#"{"maximized":true}"#), Ok(bare));
    // A byte order mark, and a field a newer Papote wrote, are not damage.
    assert_eq!(parse("\u{feff}{\"maximized\":true,\"later\":1}"), Ok(bare));
}

#[test]
fn a_damaged_file_is_refused_not_guessed() {
    for bad in [
        "",
        "null",
        "{}",
        "not json",
        r#"{"maximized":"yes"}"#,
        r#"{"normal":{"x":0,"y":0,"width":1000,"height":700}}"#,
        r#"{"maximized":false,"normal":{"x":0,"y":0,"width":1000}}"#,
        r#"{"maximized":false,"normal":{"x":0,"y":0,"width":0,"height":700}}"#,
        r#"{"maximized":false,"normal":{"x":0,"y":0,"width":1000,"height":0}}"#,
        r#"{"maximized":false,"normal":{"x":0,"y":0,"width":-1000,"height":700}}"#,
        r#"{"maximized":false,"normal":{"x":0.5,"y":0,"width":1000,"height":700}}"#,
        r#"{"maximized":false,"normal":{"x":0,"y":0,"width":4000000000,"height":700}}"#,
        r#"{"maximized":false,"normal":{"x":2000000000,"y":0,"width":1000,"height":700}}"#,
        r#"{"maximized":false,"normal":{"x":0,"y":-2147483648,"width":1000,"height":700}}"#,
        r#"{"maximized":false,"normal":"1000x700"}"#,
    ] {
        let err = parse(bad).expect_err(bad);
        assert!(err.starts_with("window.json "), "{err}");
    }
}

#[test]
fn a_rectangle_no_window_has_is_not_made() {
    assert!(NormalRect::new(0, 0, 1, 1).is_some());
    assert!(NormalRect::new(-1_000_000, 1_000_000, 100_000, 100_000).is_some());
    assert!(NormalRect::new(0, 0, 0, 700).is_none());
    assert!(NormalRect::new(0, 0, 1000, 0).is_none());
    assert!(NormalRect::new(0, 0, 100_001, 700).is_none());
    assert!(NormalRect::new(i32::MIN, 0, 1000, 700).is_none());
    assert!(NormalRect::new(0, i32::MAX, 1000, 700).is_none());
}

#[test]
fn extreme_numbers_never_overflow() {
    let far = Screen {
        x: i32::MAX,
        y: i32::MIN,
        width: u32::MAX,
        height: u32::MAX,
        scale: 1.0,
    };
    let memory = left(false, rect(1_000_000, -1_000_000, 100_000, 100_000));
    let got = opening(memory, &[far, MAIN_SCREEN], Some(far));
    assert_eq!(got.place, Place::Centered);
}

#[test]
fn a_missing_file_is_nothing_remembered_and_no_warning() {
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(load(&path_in(dir.path())), (None, None));
}

#[test]
fn a_saved_file_loads_back_and_a_bad_one_warns() {
    let dir = tempfile::tempdir().unwrap();
    let path = path_in(&dir.path().join("made").join("on the way"));
    let memory = left(true, rect(200, 100, 1000, 700)).unwrap();
    save(&path, &memory).unwrap();
    assert_eq!(load(&path), (Some(memory), None));

    std::fs::write(&path, "{\"maximized\": tru").unwrap();
    let (back, warning) = load(&path);
    assert_eq!(back, None);
    assert!(
        warning
            .unwrap()
            .starts_with("window.json could not be read")
    );

    std::fs::write(&path, [0xff, 0xfe, 0x00, 0x80]).unwrap();
    let (back, warning) = load(&path);
    assert!(back.is_none() && warning.is_some(), "invalid UTF-8");
}

#[test]
fn a_save_replaces_the_file_whole_and_leaves_no_temporary_one() {
    let dir = tempfile::tempdir().unwrap();
    let path = path_in(dir.path());
    let tmp = path.with_extension("json.tmp");
    // A crash between write and rename left this behind.
    std::fs::write(&tmp, "half a fi").unwrap();
    let first = left(true, rect(200, 100, 1000, 700)).unwrap();
    save(&path, &first).unwrap();
    assert!(!tmp.exists());
    let second = left(false, rect(300, 150, 900, 650)).unwrap();
    save(&path, &second).unwrap();
    assert_eq!(load(&path), (Some(second), None));
    assert!(!tmp.exists());
}

#[test]
fn a_folder_in_the_file_s_place_warns_and_refuses_the_save() {
    let dir = tempfile::tempdir().unwrap();
    let path = path_in(dir.path());
    std::fs::create_dir(&path).unwrap();
    let (back, warning) = load(&path);
    assert!(back.is_none() && warning.is_some());
    let memory = left(true, rect(200, 100, 1000, 700)).unwrap();
    assert!(save(&path, &memory).is_err());
}
