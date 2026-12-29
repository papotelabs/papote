use super::*;
use crate::tests::folder;

const AT: &str = "2026-12-13T06:31:04Z";

fn names(dir: &std::path::Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort_unstable();
    names
}

#[test]
fn a_time_is_written_in_utc_to_the_second() {
    assert_eq!(timestamp(0), "1970-01-01T00:00:00Z");
    assert_eq!(timestamp(1_797_143_464), AT);
    assert_eq!(timestamp(1_709_251_199), "2024-02-29T23:59:59Z");
    assert_eq!(timestamp(1_709_251_200), "2024-03-01T00:00:00Z");
    assert_eq!(timestamp(946_684_799), "1999-12-31T23:59:59Z");
    assert!(is_timestamp(&now()));
}

#[test]
fn a_write_makes_the_folder_ignored_by_git_and_goes_through_a_temporary_file() {
    let dir = folder();
    let local = dir.join(DIR);
    let outputs = Outputs::new(&local);
    assert_eq!(outputs.read("p_n", 32), Kept::Missing);
    outputs.write("p_n", "# News\n", Some("r_1"), AT, 32).unwrap();
    assert_eq!(std::fs::read_to_string(local.join(IGNORE)).unwrap(), "*\n");
    // Pretty-printed with a final newline. The keys' order is not asserted: it follows serde_json's
    // `preserve_order` feature, which another crate of the workspace may turn on.
    let written = std::fs::read_to_string(local.join("p_n.json")).unwrap();
    assert!(written.starts_with("{\n  \"") && written.ends_with("\n}\n"), "{written}");
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&written).unwrap(),
        serde_json::json!({ "run": "r_1", "text": "# News\n", "version": 1, "writtenAt": "2026-12-13T06:31:04Z" })
    );
    let read = Output {
        text: "# News\n".into(),
        run: Some("r_1".into()),
        written_at: AT.into(),
    };
    assert_eq!(outputs.read("p_n", 32), Kept::Read(read));

    // The .gitignore is written again when it is missing; a killed write's temporary file goes;
    // the new text replaces the old by a rename, leaving no temporary file.
    std::fs::remove_file(local.join(IGNORE)).unwrap();
    std::fs::write(local.join(".p_n.json.w_dead.tmp"), "half").unwrap();
    std::fs::write(local.join(".p_other.json.w_dead.tmp"), "half").unwrap();
    outputs.write("p_n", "later", None, AT, 32).unwrap();
    assert_eq!(names(&local), [".gitignore", ".p_other.json.w_dead.tmp", "p_n.json"]);
    assert!(matches!(outputs.read("p_n", 32), Kept::Read(o) if o.text == "later" && o.run.is_none()));
    // A .gitignore that is there is left as it is.
    std::fs::write(local.join(IGNORE), "*\n# ours\n").unwrap();
    outputs.write("p_n", "again", None, AT, 32).unwrap();
    assert_eq!(std::fs::read_to_string(local.join(IGNORE)).unwrap(), "*\n# ours\n");
}

#[test]
fn a_text_over_the_limit_is_never_written_and_never_cut() {
    let dir = folder();
    let outputs = Outputs::new(dir.join(DIR));
    outputs.write("p_n", "kept", Some("r_1"), AT, 1).unwrap();
    assert!(outputs.write("p_n", &"x".repeat(1024), Some("r_2"), AT, 1).is_ok(), "1 KB is at most 1 KB");
    let refused = outputs.write("p_n", &"x".repeat(1025), Some("r_3"), AT, 1).unwrap_err();
    assert_eq!(refused, "Too large: 2 KB, at most 1 KB");
    assert_eq!(too_large(&"é".repeat(20 * 1024), 32).unwrap(), "Too large: 40 KB, at most 32 KB");
    assert!(matches!(outputs.read("p_n", 1), Kept::Read(o) if o.run.as_deref() == Some("r_2")));
    // Nothing is made of a name that is not a panel's id.
    for bad in ["../dashboards", "p_", "d_x", "p_a/b", "p_a.json"] {
        assert!(outputs.write(bad, "x", None, AT, 32).unwrap_err().contains("is not a panel's id"), "{bad}");
        assert!(matches!(outputs.read(bad, 32), Kept::Unreadable(_)), "{bad}");
        assert!(outputs.remove(bad).is_err(), "{bad}");
    }
    assert_eq!(names(&dir.join(DIR)), [".gitignore", "p_n.json"]);
}

#[test]
fn a_file_is_read_as_untrusted() {
    let good = r#"{ "version": 1, "text": "hi", "run": "r_1", "writtenAt": "2026-12-13T06:31:04Z" }"#;
    assert_eq!(parse(good, 32).unwrap().text, "hi");
    assert!(parse(&good.replace("\"r_1\"", "null"), 32).unwrap().run.is_none());
    for (bad, why) in [
        ("<<<<<<< HEAD".to_owned(), "not valid JSON"),
        ("[]".to_owned(), "not a JSON object"),
        (good.replace("\"version\": 1", "\"version\": 2"), "\"version\" is not 1"),
        (good.replace("\"version\": 1, ", ""), "\"version\" is not 1"),
        (good.replace("{ ", "{ \"html\": \"<b>\", "), "a key \"html\""),
        (good.replace("\"hi\"", "[\"hi\"]"), "no string \"text\""),
        (good.replace("\"text\": \"hi\", ", ""), "no string \"text\""),
        (good.replace("\"r_1\"", "7"), "\"run\" is neither"),
        (good.replace("\"r_1\"", "\"\""), "\"run\" is neither"),
        (good.replace("\"run\": \"r_1\", ", ""), "\"run\" is neither"),
        (good.replace("2026-12-13T06:31:04Z", "yesterday"), "\"writtenAt\" is not a time"),
        (good.replace("\"2026-12-13T06:31:04Z\"", "1797143464"), "\"writtenAt\" is not a time"),
    ] {
        let got = parse(&bad, 32).unwrap_err();
        assert!(got.contains(why), "{bad}: {got}");
    }
    // A text over the limit of now (the setting was lowered, or the file came from elsewhere).
    let long = good.replace("hi", &"x".repeat(1025));
    assert!(parse(&long, 2).is_ok());
    assert!(parse(&long, 1).unwrap_err().contains("too large (Too large: 2 KB, at most 1 KB)"));

    let dir = folder();
    let outputs = Outputs::new(dir.join(DIR));
    outputs.write("p_n", "x", None, AT, 32).unwrap();
    std::fs::write(dir.join(DIR).join("p_n.json"), [0xff, 0xfe]).unwrap();
    assert_eq!(outputs.read("p_n", 32), Kept::Unreadable("it is not UTF-8 text".into()));
    // The next write goes over a file that cannot be read.
    outputs.write("p_n", "new", Some("r_2"), AT, 32).unwrap();
    assert!(matches!(outputs.read("p_n", 32), Kept::Read(o) if o.text == "new"));
}

#[test]
fn a_sweep_removes_the_outputs_of_panels_no_longer_kept_and_nothing_else() {
    let dir = folder();
    let local = dir.join(DIR);
    let outputs = Outputs::new(&local);
    assert!(outputs.sweep(&HashSet::new()).is_empty(), "no folder yet");
    assert!(!local.exists(), "a sweep makes no folder");
    for id in ["p_keep", "p_gone", "p_manual"] {
        outputs.write(id, "x", None, AT, 32).unwrap();
    }
    std::fs::write(local.join("notes.txt"), "mine").unwrap();
    std::fs::write(local.join("d_x.json"), "{}").unwrap();
    std::fs::write(local.join(".p_gone.json.w_dead.tmp"), "half").unwrap();
    assert_eq!(outputs.sweep(&HashSet::from(["p_keep"])), ["p_gone", "p_manual"]);
    assert_eq!(names(&local), [".gitignore", "d_x.json", "notes.txt", "p_keep.json"]);
    assert_eq!(outputs.remove("p_keep"), Ok(true));
    assert_eq!(outputs.remove("p_keep"), Ok(false));
}

#[test]
fn ids_that_differ_only_in_case_keep_an_output_each_wherever_names_ignore_case() {
    let dir = folder();
    let local = dir.join(DIR);
    let outputs = Outputs::new(&local);
    outputs.write("p_a", "small", None, AT, 32).unwrap();
    outputs.write("p_A", "capital", None, AT, 32).unwrap();
    assert!(matches!(outputs.read("p_a", 32), Kept::Read(o) if o.text == "small"));
    assert!(matches!(outputs.read("p_A", 32), Kept::Read(o) if o.text == "capital"));
    assert_eq!(names(&local), [".gitignore", "p_^a.json", "p_a.json"]);
    // A name no id is written as is left alone; the sweep reads names back as their ids.
    std::fs::write(local.join("p_B.json"), "{}").unwrap();
    std::fs::write(local.join(".p_^c.json.w_dead.tmp"), "half").unwrap();
    assert_eq!(outputs.sweep(&HashSet::from(["p_a"])), ["p_A"]);
    assert_eq!(names(&local), [".gitignore", "p_B.json", "p_a.json"]);
}
