use super::*;
use crate::testing::Fake;

#[test]
fn a_folder_is_a_whole_plain_path_and_not_a_drives_root() {
    for good in ["C:\\ComfyUI_windows_portable", "D:/tools/comfy/", "/opt/comfy"] {
        assert_eq!(check_folder(good), Ok(()), "{good}");
    }
    for bad in ["", "comfy", "C:\\a\\..\\b", "\\\\server\\share\\comfy", "C:\\", "/", "C:\\a\"b", "C:\\a\nb"] {
        assert!(check_folder(bad).is_err(), "{bad:?}");
    }
}

#[test]
fn a_workspace_without_a_folder_is_named_as_the_reason_comfyui_cannot_start() {
    let fake = Fake::down();
    let mut host = fake.clone();
    fake.w().start_refusals.push("this workspace has no folder, so it has no scripts to run".into());
    let why = start(&mut host, &launches("C:\\P")[0]).unwrap_err();
    assert!(why.contains("choose a folder for this workspace"), "{why}");
    fake.w().start_refusals.push("the core refused".into());
    assert_eq!(start(&mut host, &launches("C:\\P")[0]).unwrap_err(), "the core refused");
}

#[test]
fn the_commands_tried_are_made_from_the_folder_alone() {
    let l = launches("C:\\P\\");
    assert_eq!(l[0].program, "C:\\P\\python_embeded\\python.exe");
    assert_eq!(l[0].args, ["-s", "C:\\P\\ComfyUI\\main.py", "--windows-standalone-build", "--disable-auto-launch"]);
    assert_eq!(l[1].program, "C:\\P\\.venv\\Scripts\\python.exe");
    assert_eq!(l[2].args, ["C:\\P\\main.py", "--disable-auto-launch"]);
    assert_eq!(shown(&l[0], "C:\\P"), "python_embeded\\python.exe -s ComfyUI\\main.py --windows-standalone-build --disable-auto-launch");
    let unix = launches("/opt/comfy");
    assert_eq!(unix.len(), 2);
    assert_eq!(unix[0].program, "/opt/comfy/.venv/bin/python");
}

#[test]
fn its_run_is_found_started_stopped_read_and_forgotten() {
    let fake = Fake::down();
    let mut host = fake.clone();
    assert_eq!(our_run(&mut host), None);
    let run = start(&mut host, &launches("C:\\P")[0]).unwrap();
    assert!(is_live(&run));
    let found = our_run(&mut host).unwrap();
    assert_eq!(found["id"], "run1");
    stop(&mut host, "run1").unwrap();
    let stopped = our_run(&mut host).unwrap();
    assert!(!is_live(&stopped));
    assert_eq!(last_lines(&mut host, &stopped, 1), vec!["Traceback: CUDA error".to_owned()]);
    forget(&mut host, &stopped);
    assert_eq!(our_run(&mut host), None);
    assert!(is_missing("the program C:\\P\\x.exe was not found"));
    assert!(!is_missing("refused"));
    let started = &fake.w().run_calls[1];
    assert_eq!((started.0.as_str(), started.1["script"].as_str()), ("run.start", Some(SCRIPT)));
}

#[test]
fn stats_and_the_install_come_from_comfyui() {
    let fake = Fake::up();
    let mut host = fake.clone();
    assert_eq!(stats(&mut host).unwrap().version.as_deref(), Some("0.50.0"));
    assert_eq!(install(&mut host, true), Some(("C:\\Comfy\\ComfyUI".into(), "C:\\Comfy".into())));
    fake.w().stats = serde_json::json!({ "hello": 1 });
    assert!(stats(&mut host).is_err());
    fake.w().up = false;
    assert_eq!(stats(&mut host).unwrap_err(), "connection refused");
    assert_eq!(install(&mut host, true), None);
}

#[test]
fn an_images_path_is_under_the_output_folder() {
    let f = api::FileRef { filename: "p_1.png".into(), subfolder: "a/b".into(), kind: "output".into() };
    assert_eq!(output_dir(None, Some("C:\\C\\ComfyUI")).as_deref(), Some("C:\\C\\ComfyUI\\output"));
    let custom = Stats { output_dir: Some("D:\\out".into()), ..Stats::default() };
    assert_eq!(output_dir(Some(&custom), Some("C:\\C")).as_deref(), Some("D:\\out"));
    let relative = Stats { output_dir: Some("out".into()), ..Stats::default() };
    assert_eq!(output_dir(Some(&relative), None), None);
    // ComfyUI takes a relative one from its working folder, which it does not say: unknown, not the default folder.
    assert_eq!(output_dir(Some(&relative), Some("C:\\C")), None);
    let traversal = Stats { output_dir: Some("C:\\a\\..\\b".into()), ..Stats::default() };
    assert_eq!(output_dir(Some(&traversal), Some("C:\\C")), None);
    assert_eq!(file_path("C:\\C\\output\\", &f), "C:\\C\\output\\a\\b\\p_1.png");
    assert_eq!(file_path("/srv/out", &f), "/srv/out/a/b/p_1.png");
}
