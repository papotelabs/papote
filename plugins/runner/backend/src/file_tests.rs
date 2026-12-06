use super::*;
use crate::testing::temp_dir;

const SPEC: &str = r#"{
  "version": 1,
  "scripts": [
    { "name": "dev", "command": "pnpm dev", "cwd": "web", "env": { "VITE_API": "http://localhost:8080" } },
    { "name": "test", "command": "cargo test" }
  ]
}"#;

#[test]
fn reads_the_spec_example() {
    let s = parse(SPEC).unwrap();
    assert_eq!(s.entries.len(), 2);
    assert_eq!(s.find("DEV").unwrap().argv, ["pnpm", "dev"]);
    assert_eq!(s.find("test").unwrap().cwd, None);
    assert!(s.find("build").is_none());
}

#[test]
fn a_bad_entry_is_refused_alone_and_kept() {
    let s = parse(r#"{ "version": 1, "scripts": [ { "name": "ok", "command": "a" }, { "name": "bad", "command": "a", "shell": 1 }, 7 ] }"#).unwrap();
    assert!(s.entries[0].script.is_ok());
    assert!(s.entries[1].script.as_ref().unwrap_err().contains("shell"));
    assert!(s.entries[2].script.is_err());
    assert_eq!(s.index_of("BAD"), Some(1));
    assert!(s.find("bad").is_none(), "a bad entry is never found as a script");
    // Written back as it was.
    let again = parse(&to_text(&s)).unwrap();
    assert_eq!(again.entries.iter().map(|e| e.raw.clone()).collect::<Vec<_>>(), s.entries.iter().map(|e| e.raw.clone()).collect::<Vec<_>>());
}

#[test]
fn entries_keep_the_order_of_their_keys() {
    let text = r#"{ "version": 1, "scripts": [ { "name": "b", "env": { "Z": "1", "A": "2" }, "command": "x" } ] }"#;
    let written = to_text(&parse(text).unwrap());
    let at = |k: &str| written.find(k).unwrap();
    assert!(at("\"name\"") < at("\"env\"") && at("\"env\"") < at("\"command\""), "{written}");
    assert!(at("\"Z\"") < at("\"A\""), "{written}");
    assert!(at("\"version\"") < at("\"scripts\""), "{written}");
}

#[test]
fn names_the_same_ignoring_case_are_both_refused() {
    let s = parse(r#"{ "version": 1, "scripts": [ { "name": "Dev", "command": "a" }, { "name": "dev", "command": "b" }, { "name": "x", "command": "c" } ] }"#)
        .unwrap();
    for e in &s.entries[..2] {
        assert!(e.script.as_ref().unwrap_err().contains("two scripts are named"), "{e:?}");
    }
    assert!(s.find("dev").is_none());
    assert!(s.find("x").is_some());
}

#[test]
fn the_whole_file_is_refused_when_it_cannot_be_read() {
    for (text, why) in [
        ("{", "not valid JSON"),
        ("[]", "not a JSON object"),
        (r#"{ "version": 2, "scripts": [] }"#, "newer version"),
        (r#"{ "scripts": [] }"#, "version must be 1"),
        (r#"{ "version": 1, "scripts": {} }"#, "must be a list"),
        (r#"{ "version": 1, "scripts": [], "hooks": [] }"#, "unknown field \"hooks\""),
    ] {
        let got = parse(text).unwrap_err();
        assert!(got.contains(why), "{text}: {got}");
    }
    assert_eq!(parse(r#"{ "$schema": "x", "version": 1 }"#).unwrap().entries.len(), 0);
}

#[test]
fn saves_through_a_temporary_file_and_reads_back() {
    let dir = temp_dir("file");
    let store = Store::new(dir.join("runner"));
    assert_eq!(store.load().unwrap(), Loaded::Missing);
    let scripts = parse(SPEC).unwrap();
    let version = store.save(&scripts).unwrap();
    std::fs::write(dir.join("runner").join(".runner.json.w_stale.tmp"), "x").unwrap();
    let Loaded::Read { scripts: back, version: read } = store.load().unwrap() else { panic!("not read") };
    assert_eq!((back, read.as_str()), (scripts.clone(), version.as_str()));
    store.save(&scripts).unwrap();
    let left: Vec<_> = std::fs::read_dir(dir.join("runner")).unwrap().flatten().map(|e| e.file_name()).collect();
    assert_eq!(left, [std::ffi::OsString::from(FILE)], "the stale temporary file is gone");
}

#[test]
fn an_unreadable_file_says_why_with_its_version() {
    let dir = temp_dir("unreadable");
    std::fs::write(dir.join(FILE), "<<<<<<< HEAD").unwrap();
    let Loaded::Unreadable { reason, version } = Store::new(&dir).load().unwrap() else { panic!("read") };
    assert!(reason.contains("not valid JSON"));
    assert_eq!(version, version_of(b"<<<<<<< HEAD"));
    std::fs::write(dir.join(FILE), vec![b' '; MAX_FILE as usize + 1]).unwrap();
    assert!(matches!(Store::new(&dir).load().unwrap(), Loaded::Unreadable { reason, .. } if reason.contains("1 MiB")));
}
