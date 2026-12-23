use super::*;

fn region(width: f64, height: f64) -> Region {
    Region {
        x: 10.0,
        y: 20.0,
        width,
        height,
    }
}

#[test]
fn a_window_at_or_below_the_largest_side_is_not_scaled() {
    let (clip, scale, cut) = fit(region(1280.0, 800.0)).unwrap();
    assert_eq!((clip, scale, cut), (region(1280.0, 800.0), 1.0, false));
    let (_, scale, _) = fit(region(1568.0, 300.0)).unwrap();
    assert_eq!(scale, 1.0);
}

#[test]
fn a_larger_part_is_scaled_to_the_largest_side() {
    let (clip, scale, cut) = fit(region(3840.0, 2160.0)).unwrap();
    assert_eq!(clip, region(3840.0, 2160.0));
    assert!(!cut);
    assert!((3840.0 * scale - 1568.0).abs() < 1e-6, "{scale}");
}

#[test]
fn a_long_page_is_cut_at_8000_then_scaled() {
    let (clip, scale, cut) = fit(region(1280.0, 20_000.0)).unwrap();
    assert!(cut);
    assert_eq!(
        (clip.x, clip.y, clip.width, clip.height),
        (10.0, 20.0, 1280.0, 8000.0)
    );
    assert!((8000.0 * scale - 1568.0).abs() < 1e-6, "{scale}");
    let (clip, _, cut) = fit(region(9000.0, 100.0)).unwrap();
    assert!(cut);
    assert_eq!(clip.width, 8000.0);
}

#[test]
fn nothing_to_show_is_refused() {
    assert!(fit(region(0.0, 100.0)).is_none());
    assert!(fit(region(100.0, 0.5)).is_none());
    assert!(fit(region(f64::NAN, 100.0)).is_none());
}

#[test]
fn file_names_sort_as_they_were_taken() {
    let first = file_name(ImageMime::Png);
    let second = file_name(ImageMime::Jpeg);
    assert!(
        first.starts_with("shot-") && first.ends_with(".png"),
        "{first}"
    );
    assert!(second.ends_with(".jpg"), "{second}");
    assert!(first < second, "{first} {second}");
}

#[tokio::test]
async fn only_the_last_screenshots_are_kept() {
    let dir = tempfile::tempdir().unwrap();
    let mut names = Vec::new();
    for _ in 0..KEPT + 3 {
        let name = file_name(ImageMime::Png);
        std::fs::write(dir.path().join(&name), b"x").unwrap();
        names.push(name);
    }
    std::fs::write(dir.path().join("notes.txt"), b"not a shot").unwrap();
    prune(dir.path()).await;
    for (n, name) in names.iter().enumerate() {
        assert_eq!(dir.path().join(name).exists(), n >= 3, "{name}");
    }
    assert!(dir.path().join("notes.txt").exists());
}

fn wanted(save_to: Option<&str>) -> Wanted {
    Wanted::of(&ScreenshotParams {
        save_to: save_to.map(str::to_owned),
        ..ScreenshotParams::default()
    })
}

#[test]
fn the_extension_of_save_to_chooses_the_ladder() {
    assert_eq!(wanted(None), Wanted::Any);
    assert_eq!(wanted(Some("a/b.PNG")), Wanted::Png);
    assert_eq!(wanted(Some("a/b.jpg")), Wanted::Jpeg);
    assert_eq!(wanted(Some("b.JPEG")), Wanted::Jpeg);
    assert_eq!(Wanted::Jpeg.ladder().len(), 3);
    assert!(Wanted::Jpeg.ladder().iter().all(|(f, _)| *f == "jpeg"));
    assert_eq!(Wanted::Png.ladder()[0], ("png", None));
    assert_eq!(Wanted::Any.ladder().len(), 4);
}

/// The formats asked of the browser for `wanted`, an image too large each time.
async fn asked_formats(wanted: Wanted) -> (Vec<String>, Result<Shot, BrowserFailure>) {
    let too_large = STANDARD.encode(vec![0u8; SCREENSHOT_MAX_BYTES + 1]);
    let asked = std::sync::Mutex::new(Vec::new());
    let answer = encode_within(
        region(100.0, 100.0),
        1.0,
        false,
        wanted,
        Duration::from_secs(5),
        |params, _timeout| {
            asked
                .lock()
                .unwrap()
                .push(params["format"].as_str().unwrap().to_owned());
            let data = too_large.clone();
            async move { Ok(serde_json::json!({ "data": data })) }
        },
    )
    .await;
    (asked.into_inner().unwrap(), answer)
}

#[tokio::test]
async fn a_jpeg_name_asks_the_browser_for_jpeg_only() {
    let (asked, answer) = asked_formats(Wanted::Jpeg).await;
    assert_eq!(asked, ["jpeg", "jpeg", "jpeg"]);
    assert!(matches!(&answer, Err(BrowserFailure::Failed(m)) if m.contains("quality 50")));
}

#[tokio::test]
async fn a_png_name_refuses_to_fall_to_jpeg() {
    let (asked, answer) = asked_formats(Wanted::Png).await;
    assert_eq!(asked, ["png"]);
    assert!(
        matches!(&answer, Err(BrowserFailure::Failed(m))
            if m.contains(".jpg") && m.contains("smaller part")),
        "{:?}",
        answer.as_ref().map(|s| s.bytes.len())
    );
    let (asked, _) = asked_formats(Wanted::Any).await;
    assert_eq!(asked, ["png", "jpeg", "jpeg", "jpeg"]);
}

#[tokio::test]
async fn every_encoding_of_one_screenshot_shares_one_deadline() {
    // Each encoding takes 60 ms and is too large: four would take 240 ms; the budget is 100.
    let too_large = STANDARD.encode(vec![0u8; SCREENSHOT_MAX_BYTES + 1]);
    let started = Instant::now();
    let answer = encode_within(
        region(100.0, 100.0),
        1.0,
        false,
        Wanted::Any,
        Duration::from_millis(100),
        |_params, timeout| {
            let data = too_large.clone();
            async move {
                let slow = tokio::time::sleep(Duration::from_millis(60));
                match tokio::time::timeout(timeout, slow).await {
                    Ok(()) => Ok(serde_json::json!({ "data": data })),
                    Err(_) => Err(CdpError::Timeout {
                        method: "Page.captureScreenshot".into(),
                        seconds: timeout.as_secs(),
                    }),
                }
            }
        },
    )
    .await;
    assert!(
        matches!(&answer, Err(BrowserFailure::Failed(m)) if m.contains("took over")),
        "{:?}",
        answer.as_ref().map(|s| s.bytes.len())
    );
    assert!(
        started.elapsed() < Duration::from_millis(200),
        "{:?}",
        started.elapsed()
    );
}
