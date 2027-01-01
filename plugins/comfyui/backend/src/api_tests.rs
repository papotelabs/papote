use super::*;
use serde_json::json;

fn bytes(v: Value) -> Vec<u8> {
    v.to_string().into_bytes()
}

const ID: &str = "0f1e2d3c-4b5a-4968-8776-655443322110";

#[test]
fn stats_read_the_version_the_card_and_the_output_folder() {
    let body = bytes(json!({ "system": { "comfyui_version": "0.50.0", "embedded_python": true, "argv": ["main.py", "--output-directory", "D:\\out"] },
        "devices": [{ "vram_total": 8, "vram_free": 3 }] }));
    let s = parse_stats(&body).unwrap();
    assert_eq!(s, Stats { version: Some("0.50.0".into()), vram_total: Some(8), vram_free: Some(3), portable: true, output_dir: Some("D:\\out".into()) });
    assert!(parse_stats(b"{}").unwrap_err().contains("does not look like ComfyUI"));
    assert!(parse_stats(b"[]").is_err());
    assert!(parse_stats(b"nope").unwrap_err().contains("no JSON"));
    // Kept as given, so one refused where it is used is unknown rather than absent.
    let traversal = bytes(json!({ "system": { "argv": ["--output-directory", "..\\up"] } }));
    assert_eq!(parse_stats(&traversal).unwrap().output_dir.as_deref(), Some("..\\up"));
}

#[test]
fn the_output_folder_is_read_in_both_of_argparses_forms_the_last_one_given() {
    let dir = |argv: Value| parse_stats(&bytes(json!({ "system": { "argv": argv } }))).unwrap().output_dir;
    assert_eq!(dir(json!(["main.py", "--output-directory=/tmp/generated"])).as_deref(), Some("/tmp/generated"));
    assert_eq!(dir(json!(["main.py", "--output-directory", "D:\\a", "--output-directory=D:\\b"])).as_deref(), Some("D:\\b"));
    assert_eq!(dir(json!(["main.py", "--output-directory"])), None);
    assert_eq!(dir(json!(["main.py", "--output-directoryx=D:\\a"])), None);
}

#[test]
fn the_queue_keeps_prompt_ids_only_and_orders_what_waits() {
    let other = "aaaaaaaa-bbbb-4ccc-8ddd-eeeeeeeeeeee";
    let body = bytes(json!({ "queue_running": [[1, ID, {}, {}, []]], "queue_pending": [[5, other, {}], [3, "../x", {}], [2, ID.to_uppercase(), {}]] }));
    let q = parse_queue(&body).unwrap();
    assert_eq!(q.running, vec![ID.to_owned()]);
    assert_eq!(q.pending, vec![other.to_owned()]);
    assert!(is_prompt_id(ID) && !is_prompt_id(&ID.to_uppercase()) && !is_prompt_id("x"));
}

#[test]
fn the_history_tells_done_failed_and_interrupted() {
    let done = bytes(json!({ ID: { "status": { "messages": [["execution_start", { "timestamp": 10 }], ["execution_success", { "timestamp": 20 }]] },
        "outputs": { "9": { "images": [{ "filename": "a.png", "subfolder": "", "type": "output" }, { "filename": "t.png", "type": "temp" }] } } } }));
    let Some(Ended::Done { files, started, ended }) = parse_history(&done, ID).unwrap() else { panic!("not done") };
    assert_eq!((files.len(), started, ended), (1, Some(10), Some(20)));
    let failed = bytes(
        json!({ ID: { "status": { "messages": [["execution_error", { "timestamp": 5, "node_type": "KSampler", "exception_message": "out of memory" }]] } } }),
    );
    assert_eq!(parse_history(&failed, ID).unwrap(), Some(Ended::Failed("KSampler failed: out of memory".into())));
    let stopped = bytes(json!({ ID: { "status": { "messages": [["execution_interrupted", { "timestamp": 5 }]] } } }));
    assert_eq!(parse_history(&stopped, ID).unwrap(), Some(Ended::Cancelled));
    let error = bytes(json!({ ID: { "status": { "status_str": "error", "messages": [] } } }));
    assert!(matches!(parse_history(&error, ID).unwrap(), Some(Ended::Failed(_))));
    assert_eq!(parse_history(b"{}", ID).unwrap(), None);
}

#[test]
fn a_file_name_from_comfyui_never_leaves_its_folder() {
    assert!(file_ref(&json!({ "filename": "a.png", "subfolder": "x/y", "type": "output" })).is_some());
    for bad in [
        json!({ "filename": "../a.png" }),
        json!({ "filename": "a/b.png" }),
        json!({ "filename": "C:a.png" }),
        json!({ "filename": ".." }),
        json!({ "filename": "a.png", "subfolder": "../.." }),
        json!({ "filename": "a.png", "subfolder": "C:\\Windows" }),
        json!({ "filename": "a.png", "subfolder": "C:up" }),
        json!({ "filename": "a.png", "subfolder": "\\\\server\\share" }),
        json!({ "filename": "a.png", "type": "input" }),
        json!({ "filename": "a\u{0}.png" }),
    ] {
        assert_eq!(file_ref(&bad), None, "{bad}");
    }
}

#[test]
fn paths_and_urls() {
    assert!(is_absolute("C:\\x") && is_absolute("/home") && !is_absolute("x") && !is_absolute("C:"));
    let f = FileRef { filename: "a b.png".into(), subfolder: "s&t".into(), kind: "output".into() };
    assert_eq!(view_url(&f, true), format!("{BASE}/api/view?filename=a%20b.png&type=output&subfolder=s%26t&preview=webp;90"));
    let plain = FileRef { subfolder: String::new(), ..f };
    assert_eq!(view_url(&plain, false), format!("{BASE}/api/view?filename=a%20b.png&type=output"));
    assert_eq!(cut("  abc\ndef  ", 4), "abc …");
    assert_eq!(cut("abc", 4), "abc");
}

#[test]
fn the_install_is_found_from_the_model_folders() {
    let body = bytes(json!({ "custom": [["/x"]], "checkpoints": [["C:\\P\\ComfyUI\\models\\checkpoints"], [".safetensors"]] }));
    assert_eq!(parse_install(&body, true), Some(("C:\\P\\ComfyUI".into(), "C:\\P".into())));
    assert_eq!(parse_install(&body, false), Some(("C:\\P\\ComfyUI".into(), "C:\\P\\ComfyUI".into())));
    let unix = bytes(json!({ "loras": ["/opt/comfy/models/loras"] }));
    assert_eq!(parse_install(&unix, false), Some(("/opt/comfy".into(), "/opt/comfy".into())));
    let bad = bytes(json!({ "loras": [["C:\\x\\..\\models\\loras"], ["relative/models/loras"]] }));
    assert_eq!(parse_install(&bad, false), None);
    assert_eq!(parse_install(b"[]", false), None);
}

#[test]
fn a_refused_prompt_is_said_in_words() {
    let body = bytes(json!({ "error": { "message": "Prompt outputs failed validation" },
        "node_errors": { "1": { "class_type": "UNETLoader", "errors": [{ "message": "Value not in list", "details": "unet_name: 'x.safetensors' not in []" }] } } }));
    let text = prompt_refusal(&body);
    assert!(text.contains("Prompt outputs failed validation") && text.contains("node 1 (UNETLoader): unet_name"), "{text}");
    assert!(prompt_refusal(b"<html>").contains("said nothing more"));
}
