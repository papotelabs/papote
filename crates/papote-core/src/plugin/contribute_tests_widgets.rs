//! The widget and fence slots: each accepted typed, and each kind of refusal.

use super::contribute::Contributions;
use super::contribute_tests::{Edit, files_like, read, refused};
use serde_json::{Value, json};

fn clock() -> Value {
    json!({ "id": "clock", "title": "Clock", "icon": "clock", "view": "widgets/clock.js",
        "props": { "zone": "string", "size": "integer", "ratio": "number", "on": "boolean",
                   "style": "object", "marks": "array" },
        "when": { "workspaceHas": [".git/"] } })
}

fn widgets(list: Value) -> Result<Contributions, String> {
    read(json!({ "shell.widget": list })).map(|(c, _)| c)
}

#[test]
fn widgets_are_typed_and_their_views_declared() {
    let c = widgets(json!([clock(), { "id": "bare", "view": "widgets/bare.js", "props": {} }]))
        .unwrap();
    assert_eq!(c.widgets.len(), 2);
    assert_eq!(c.widgets[0].props.len(), 6);
    assert!(c.widgets[1].props.is_empty());
    let views = c.views();
    assert!(views.contains("widgets/clock.js") && views.contains("widgets/bare.js"));
    assert_eq!(c.whens().count(), 1);
    assert!(
        c.named()
            .iter()
            .any(|(slot, ids)| *slot == "shell.widget" && ids == &["clock", "bare"])
    );
    let wire = serde_json::to_value(&c.widgets[0]).unwrap();
    assert_eq!(wire["props"]["size"], json!("integer"));
}

#[test]
fn bad_widgets_are_refused() {
    let many: Value = (0..33)
        .map(|i| (format!("p{i}"), json!("string")))
        .collect::<serde_json::Map<_, _>>()
        .into();
    let long = format!("a{}", "b".repeat(64));
    let with = |k: &str, v: Value| {
        let mut w = clock();
        w[k] = v;
        w
    };
    let cases = [
        (json!({ "id": "w", "props": {} }), "view"),
        (json!({ "id": "w", "view": "w.js" }), "props"),
        (with("view", json!("../w.js")), ".."),
        (with("view", json!("w.ts")), ".js"),
        (with("id", json!("a.b")), "id"),
        (with("title", json!(" ")), "title"),
        (with("colour", json!("teal")), "colour"),
        (with("props", json!({ "x": "text" })), "text"),
        (with("props", json!({ "1x": "string" })), "not a prop name"),
        (with("props", json!({ "a-b": "string" })), "not a prop name"),
        (with("props", json!({ long: "string" })), "not a prop name"),
        (with("props", many), "at most 32"),
        (with("when", json!({})), "empty"),
    ];
    for (w, needle) in cases {
        let e = widgets(json!([w.clone()])).err().unwrap_or_default();
        assert!(e.contains(needle), "{w}: {e}");
    }
    let twice = widgets(json!([clock(), clock()])).err().unwrap_or_default();
    assert!(twice.contains("appears twice"), "{twice}");
    let ok_max = (0..32)
        .map(|i| (format!("p{i}"), json!("string")))
        .collect::<serde_json::Map<_, _>>();
    assert!(widgets(json!([with("props", ok_max.into())])).is_ok());
}

#[test]
fn fences_are_typed_and_their_frames_listed_apart_from_views() {
    let mut v = files_like();
    v["shell.fence"] = json!([
        { "id": "mermaid", "langs": ["mermaid"], "frame": "dist/frames/draw.js" },
        { "id": "salt", "title": "Salt", "langs": ["salt"], "frame": "dist/frames/draw.js", "priority": 1 }
    ]);
    let (c, _) = read(v).unwrap();
    assert_eq!(c.fences.len(), 2);
    assert_eq!(c.fences[1].langs, ["salt"]);
    assert_eq!(c.fences[1].priority, 1);
    assert_eq!(
        c.frames().into_iter().collect::<Vec<_>>(),
        ["dist/frames/draw.js"]
    );
    assert!(!c.views().contains("dist/frames/draw.js"));
    assert!(
        c.named()
            .iter()
            .any(|(slot, ids)| *slot == "shell.fence" && ids.len() == 2)
    );
}

#[test]
fn bad_fences_are_refused() {
    let fence = |f: Value| -> Edit { Box::new(move |v: &mut Value| v["shell.fence"] = json!([f])) };
    let cases: Vec<(Edit, &str)> = vec![
        (
            fence(json!({ "id": "m", "langs": [], "frame": "f.js" })),
            "at least one",
        ),
        (
            fence(json!({ "id": "m", "langs": ["Mermaid"], "frame": "f.js" })),
            "not a fence language",
        ),
        (
            fence(json!({ "id": "m", "langs": ["a b"], "frame": "f.js" })),
            "not a fence language",
        ),
        (
            fence(json!({ "id": "m", "langs": ["x", "x"], "frame": "f.js" })),
            "named twice",
        ),
        (
            fence(json!({ "id": "m", "langs": ["x"], "frame": "../f.js" })),
            "",
        ),
        (fence(json!({ "id": "m", "langs": ["x"] })), "frame"),
        (
            fence(json!({ "id": "m", "langs": ["x"], "frame": "f.js", "view": "v.js" })),
            "unknown field",
        ),
    ];
    for (edit, needle) in cases {
        let e = refused(edit);
        assert!(e.contains("shell.fence") && e.contains(needle), "{e}");
    }
    let twice = refused(|v| {
        v["shell.fence"] = json!([
            { "id": "a", "langs": ["mermaid"], "frame": "f.js" },
            { "id": "b", "langs": ["mermaid"], "frame": "g.js" }
        ]);
    });
    assert!(twice.contains("mermaid"), "{twice}");
}
