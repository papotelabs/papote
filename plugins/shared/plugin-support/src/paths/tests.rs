//! Host paths compared across separators, drive case and prefixes, and what leaves the base.

use super::*;

#[test]
fn host_paths_compare_across_slashes_and_drive_case() {
    assert_eq!(normalize("c:\\work\\dev\\"), "C:/work/dev");
    assert_eq!(normalize("/home/ada/dev/"), "/home/ada/dev");
    assert_eq!(relative_to("C:\\Work\\Dev\\.git", "c:/work/dev"), Some(".git".to_owned()));
    assert_eq!(relative_to("c:\\Work\\Dev\\.papote\\work\\x\\", "C:/work/dev"), Some(".papote/work/x".to_owned()));
    assert_eq!(relative_to("C:/work/dev", "C:\\work\\dev\\"), Some(String::new()));
    assert_eq!(relative_to("C:/work/devx", "C:/work/dev"), None);
    assert_eq!(relative_to("C:/work/dev/../x", "C:/work/dev"), None);
    assert_eq!(relative_to("/home/Ada/dev", "/home/ada/dev"), None, "case counts off Windows");
    assert_eq!(relative_to("/home/A/ws/x", "/home/a/ws"), None);
}

#[test]
fn an_extended_length_or_unc_path_is_the_same_path_without_its_prefix() {
    assert_eq!(normalize("\\\\?\\C:\\work\\dev"), "C:/work/dev");
    assert_eq!(normalize("\\\\?\\c:\\work"), "C:/work");
    assert_eq!(normalize("\\\\?\\UNC\\srv\\share\\x"), "//srv/share/x");
    assert_eq!(normalize("\\\\?\\unc\\srv\\share"), "//srv/share");
    assert_eq!(normalize("\\\\srv\\share\\x\\"), "//srv/share/x");
    assert_eq!(relative_to("\\\\?\\UNC\\srv\\share\\x\\y", "\\\\srv\\share\\x"), Some("y".to_owned()));
    assert_eq!(relative_to("\\\\?\\C:\\work\\dev\\a", "C:\\work\\dev"), Some("a".to_owned()));
    assert_eq!(relative_to("\\\\?\\D:\\elsewhere", "C:\\work\\dev"), None);
    assert_eq!(relative_to("\\\\SRV\\SHARE\\x\\y", "\\\\srv\\share\\x"), Some("y".to_owned()), "a share's names ignore case");
}

#[test]
fn what_leaves_the_base_is_not_inside_it() {
    assert_eq!(relative_to("C:/ws/../etc", "C:/ws"), None);
    assert_eq!(relative_to("/etc/passwd", "/ws"), None);
    assert_eq!(relative_to("/ws/a/../../b", "/ws"), None);
    assert_eq!(relative_to("/ws/a/./b", "/ws"), None);
    assert_eq!(relative_to("/ws//b", "/ws"), None);
    assert_eq!(relative_to("", "/ws"), None);
    assert_eq!(relative_to("/", "/"), Some(String::new()));
    assert_eq!(relative_to("/a", "/"), Some("a".to_owned()));
}

#[test]
fn a_multibyte_path_beside_the_base_prefix_does_not_panic() {
    // The first four bytes of "/wsé" cut the é in two.
    assert_eq!(relative_to("/wsé", "/ws"), None);
    assert_eq!(relative_to("/ws/é", "/ws"), Some("é".to_owned()));
    assert_eq!(relative_to("C:/wsé/x", "C:/ws"), None);
    assert_eq!(relative_to("C:/日本語/x", "C:/日"), None);
}

#[test]
fn normalize_is_linear_on_a_hostile_path() {
    assert_eq!(normalize(&"/".repeat(100_000)), "/");
    assert_eq!(normalize(&"\\".repeat(100_000)), "/");
}
