//! Placing a call's working folder in the workspace folder, from the core's two paths alone.

use crate::working::{Place, place};

fn inside(names: &[&str]) -> Result<Place, String> {
    Ok(Place::Inside(names.iter().map(|n| (*n).to_owned()).collect()))
}

#[test]
fn unix_paths_are_placed() {
    assert_eq!(place("/ws", "/ws"), Ok(Place::Workspace));
    assert_eq!(place("/ws/", "/ws/./"), Ok(Place::Workspace));
    assert_eq!(place("/ws", "/ws/.papote/work/a"), inside(&[".papote", "work", "a"]));
    assert_eq!(place("/", "/x"), inside(&["x"]));
}

#[test]
fn unix_case_and_backslashes_count() {
    assert!(place("/ws", "/WS/.papote/work/a").is_err());
    assert!(place("/ws", r"/ws\.papote").is_err(), "a backslash is no separator on Unix");
}

#[test]
fn windows_paths_ignore_case_and_slashes() {
    assert_eq!(place(r"C:\ws", r"C:\ws\.papote\work\a"), inside(&[".papote", "work", "a"]));
    assert_eq!(place(r"C:\ws", "c:/WS/.papote/work/a"), inside(&[".papote", "work", "a"]));
    assert_eq!(place(r"C:\ws", "c:/WS/"), Ok(Place::Workspace));
    assert_eq!(place(r"\\?\C:\ws", r"C:\ws\.papote\work\a"), inside(&[".papote", "work", "a"]));
    assert_eq!(place(r"\\?\UNC\srv\sh\ws", r"\\srv\SH\ws\.papote\w"), inside(&[".papote", "w"]));
}

#[test]
fn what_is_outside_or_odd_is_refused() {
    assert!(place("/ws", "/other/.papote").is_err());
    assert!(place("/ws", "/wsx/a").is_err());
    assert!(place("/ws/a", "/ws").is_err());
    assert!(place("/ws", r"C:\ws").is_err());
    assert!(place(r"C:\ws", "/ws").is_err());
    assert!(place(r"C:\ws", r"D:\ws").is_err());
    assert!(place("/ws", "relative/dir").is_err());
    assert!(place("ws", "/ws").is_err());
    assert!(place("/ws", "/ws/.papote/../..").is_err());
    assert!(place("/ws", "/ws/.papote/c:x").is_err());
}
