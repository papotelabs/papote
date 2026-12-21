//! Host paths, the agent's paths and revisions, and the redaction of credentials.

use crate::git::{Kind, working_folder};
use crate::paths::{normalize, parse_sq_quote, redact, relative_to, repo_path, revision};

#[test]
fn host_paths_compare_across_slashes_and_drive_case() {
    assert_eq!(normalize("c:\\work\\dev\\"), "C:/work/dev");
    assert_eq!(normalize("/home/ada/dev/"), "/home/ada/dev");
    assert_eq!(relative_to("C:\\Work\\Dev\\.git", "c:/work/dev"), Some(".git".to_owned()));
    assert_eq!(relative_to("C:/work/dev", "C:\\work\\dev\\"), Some(String::new()));
    assert_eq!(relative_to("C:/work/devx", "C:/work/dev"), None);
    assert_eq!(relative_to("C:/work/dev/../x", "C:/work/dev"), None);
    assert_eq!(relative_to("/home/Ada/dev", "/home/ada/dev"), None, "case counts off Windows");
}

#[test]
fn the_working_folder_is_the_conversations_when_inside_the_workspace() {
    let ws = "C:/work/dev";
    assert_eq!(working_folder(ws, None).unwrap(), ("/workspace".to_owned(), ws.to_owned()));
    assert_eq!(
        working_folder(ws, Some("C:\\work\\dev\\.papote\\work\\fix")).unwrap(),
        ("/workspace/.papote/work/fix".to_owned(), "C:/work/dev/.papote/work/fix".to_owned())
    );
    assert_eq!(working_folder(ws, Some("C:\\work\\dev")).unwrap(), ("/workspace".to_owned(), ws.to_owned()));
}

#[test]
fn an_extended_length_working_folder_inside_the_workspace_is_accepted() {
    let ws = "C:/work/dev";
    assert_eq!(
        working_folder(ws, Some("\\\\?\\C:\\work\\dev\\.papote\\work\\fix")).unwrap(),
        ("/workspace/.papote/work/fix".to_owned(), "C:/work/dev/.papote/work/fix".to_owned())
    );
    assert_eq!(working_folder(ws, Some("\\\\?\\c:\\WORK\\dev")).unwrap().0, "/workspace");
    assert_eq!(normalize("\\\\?\\UNC\\srv\\share\\x"), "//srv/share/x");
    assert_eq!(relative_to("\\\\?\\UNC\\srv\\share\\x\\y", "\\\\srv\\share\\x"), Some("y".to_owned()));
}

#[test]
fn a_working_folder_outside_the_workspace_is_refused_not_mapped_to_it() {
    let ws = "C:/work/dev";
    for given in ["D:\\elsewhere", "\\\\?\\D:\\elsewhere", "C:\\work\\devx", "C:\\work\\dev\\..\\other", "C:\\PROGRA~1\\x"] {
        let refusal = working_folder(ws, Some(given)).unwrap_err();
        assert_eq!(refusal.kind, Kind::Outside, "{given}");
    }
}

#[test]
fn sq_quote_output_is_read_back() {
    assert_eq!(parse_sq_quote(" 'C:\\x y\\it'\\''s'\n").as_deref(), Some("C:\\x y\\it's"));
    assert_eq!(parse_sq_quote(" '/a/b'").as_deref(), Some("/a/b"));
    assert_eq!(parse_sq_quote("nothing"), None);
}

#[test]
fn agent_paths_stay_inside_the_repository() {
    assert_eq!(repo_path("src\\main.rs").unwrap(), "src/main.rs");
    assert_eq!(repo_path("./src/").unwrap(), "src");
    assert!(repo_path("/etc/passwd").is_err());
    assert!(repo_path("C:/x").is_err());
    assert!(repo_path("../up").is_err());
    assert!(repo_path("a/../../b").is_err());
    assert!(repo_path("  ").is_err());
}

#[test]
fn a_revision_is_never_an_option() {
    assert_eq!(revision("HEAD~2").unwrap(), "HEAD~2");
    assert!(revision("--output=x").is_err());
    assert!(revision("-p").is_err());
    assert!(revision("main x").is_err());
    assert!(revision("").is_err());
}

#[test]
fn credentials_are_taken_out_of_urls() {
    assert_eq!(redact("fatal: https://ada:tok3n@github.com/o/r.git not found"), "fatal: https://github.com/o/r.git not found");
    assert_eq!(redact("https://x-access-token@host/r"), "https://host/r");
    assert_eq!(redact("no url here"), "no url here");
    assert_eq!(redact("ssh://git@host:22/r and https://a@b/c"), "ssh://host:22/r and https://b/c");
}
