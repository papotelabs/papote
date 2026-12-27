use super::*;

const CHROME: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) \
                      HeadlessChrome/131.0.0.0 Safari/537.36";
const EDGE: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) \
                    HeadlessChrome/131.0.0.0 Safari/537.36 Edg/131.0.2903.51";

fn names(list: &Value) -> Vec<(String, String)> {
    list.as_array()
        .expect("a list")
        .iter()
        .map(|b| {
            (
                b["brand"].as_str().expect("a brand").to_owned(),
                b["version"].as_str().expect("a version").to_owned(),
            )
        })
        .collect()
}

#[test]
fn headless_is_taken_out_of_a_chrome_and_an_edge_user_agent() {
    let chrome = headed(CHROME);
    assert!(chrome.contains(" Chrome/131.0.0.0 Safari/537.36"));
    assert!(!chrome.contains("Headless"));
    let edge = headed(EDGE);
    assert!(edge.contains(" Chrome/131.0.0.0 ") && edge.ends_with("Edg/131.0.2903.51"));
    assert!(!edge.contains("Headless"));
    assert_eq!(headed("Mozilla/5.0 HeadlessEdg/1"), "Mozilla/5.0 Edg/1");
}

#[test]
fn a_user_agent_without_headless_is_left_as_it_is() {
    let plain = "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 Chrome/130.0.0.0 Safari/537.36";
    assert_eq!(headed(plain), plain);
}

#[test]
fn chrome_brands_are_the_greased_entry_chromium_and_google_chrome() {
    let (brands, full) = brands(&headed(CHROME), "HeadlessChrome/131.0.6778.86").expect("brands");
    let owned = |a: &str, b: &str| (a.to_owned(), b.to_owned());
    assert_eq!(
        names(&brands),
        [
            owned("Not_A Brand", "8"),
            owned("Chromium", "131"),
            owned("Google Chrome", "131")
        ]
    );
    assert_eq!(
        names(&full),
        [
            owned("Not_A Brand", "8.0.0.0"),
            owned("Chromium", "131.0.6778.86"),
            owned("Google Chrome", "131.0.6778.86")
        ]
    );
}

#[test]
fn edge_brands_name_microsoft_edge_and_never_headless() {
    let (brands, full) = brands(&headed(EDGE), "HeadlessEdg/131.0.2903.51").expect("brands");
    let list = names(&brands);
    assert_eq!(list[2], ("Microsoft Edge".to_owned(), "131".to_owned()));
    assert_eq!(list[1].0, "Chromium");
    assert_eq!(names(&full)[2].1, "131.0.2903.51");
    assert!(!format!("{brands}{full}").contains("Headless"));
    assert!(!format!("{brands}").contains("Google Chrome"));
}

#[test]
fn no_brands_for_a_user_agent_that_names_no_chrome() {
    assert!(brands("Mozilla/5.0 Gecko/20100101 Firefox/130.0", "").is_none());
}

#[test]
fn the_metadata_names_the_host_platform() {
    let metadata = metadata(&headed(CHROME), "HeadlessChrome/131.0.6778.86").expect("metadata");
    let expected = if cfg!(windows) {
        "Windows"
    } else if cfg!(target_os = "macos") {
        "macOS"
    } else {
        "Linux"
    };
    assert_eq!(metadata["platform"], expected);
    assert_eq!(metadata["mobile"], false);
    assert_eq!(metadata["bitness"], "64");
}

#[test]
fn the_override_carries_the_headed_agent_and_its_hints() {
    let disguise = Disguise::new(CHROME, "HeadlessChrome/131.0.6778.86").expect("a disguise");
    let params = disguise.params();
    let agent = params["userAgent"].as_str().expect("an agent");
    assert!(agent.contains(" Chrome/131.0.0.0 ") && !agent.contains("Headless"));
    assert!(!params["userAgentMetadata"].to_string().contains("Headless"));
    assert!(Disguise::new("", "HeadlessChrome/131.0.6778.86").is_none());
}
