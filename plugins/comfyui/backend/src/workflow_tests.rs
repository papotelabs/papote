use super::*;
use serde_json::{Map, json};

#[test]
fn the_built_in_graph_takes_its_inputs_and_saves_under_the_plugins_prefix() {
    let wf = builtin(true, None);
    let mut values = Map::new();
    values.insert("prompt".into(), json!("a cat"));
    values.insert("width".into(), json!(768));
    values.insert("seed".into(), json!(42));
    let graph = wf.apply(&values);
    assert_eq!(graph["4"]["inputs"]["text"], "a cat");
    assert_eq!((graph["6"]["inputs"]["width"].clone(), graph["6"]["inputs"]["height"].clone()), (json!(768), json!(1024)));
    assert_eq!(graph["7"]["inputs"]["seed"], 42);
    let save = graph.as_object().unwrap().values().find(|n| n["class_type"] == "SaveImage").unwrap();
    assert_eq!(save["inputs"]["filename_prefix"], FILE_PREFIX);
    assert_eq!(wf.class_of("7"), "KSampler");
    assert_eq!(wf.class_of("nope"), "node");
}

#[test]
fn a_model_reads_one_plain_line_per_workflow() {
    let line = builtin(true, None).for_model();
    assert!(line.starts_with("z-image-turbo: Z-Image Turbo"), "{line}");
    assert!(
        line.contains("prompt (text, required)")
            && line.contains("width, height (whole numbers 256 to 2048, default 1024 × 1024)")
            && line.contains("seed (whole number, random if left out)")
            && line.contains("8 steps"),
        "{line}"
    );
    let kept = builtin(true, None).kept();
    assert!(kept.contains("steps 8") && kept.contains("cfg 1") && !kept.contains("seed"), "{kept}");
}

#[test]
fn values_are_bounded_and_sides_rounded() {
    let wf = builtin(true, None);
    let side = wf.input("width").unwrap();
    assert_eq!(check_value(side, &json!(1000)), Ok(json!(1008)));
    assert_eq!(check_value(side, &json!(256)), Ok(json!(256)));
    assert!(check_value(side, &json!(4096)).unwrap_err().contains("256 to 2048"));
    assert!(check_value(side, &json!("big")).is_err());
    let seed = wf.input("seed").unwrap();
    assert_eq!(check_value(seed, &json!(7)), Ok(json!(7)));
    assert!(check_value(seed, &json!(-1)).is_err());
    assert!(check_value(seed, &json!(MAX_SEED + 1)).is_err());
    let text = Input { name: "style".into(), node: "1".into(), field: "f".into(), kind: Kind::Text, default: json!("") };
    assert_eq!(check_value(&text, &json!("x")), Ok(json!("x")));
    assert!(check_value(&text, &json!("x".repeat(MAX_TEXT_INPUT + 1))).is_err());
    assert!(check_value(&text, &json!(1)).is_err());
    let int = Input { kind: Kind::Integer, ..text.clone() };
    assert_eq!(check_value(&int, &json!(-3)), Ok(json!(-3)));
    assert!(check_value(&int, &json!(1.5)).is_err());
    let num = Input { kind: Kind::Number, ..text.clone() };
    assert_eq!(check_value(&num, &json!(1.5)), Ok(json!(1.5)));
    assert!(check_value(&num, &json!(1e12)).is_err());
    let flag = Input { kind: Kind::Boolean, ..text };
    assert_eq!(check_value(&flag, &json!(true)), Ok(json!(true)));
    assert!(check_value(&flag, &json!("yes")).is_err());
}

#[test]
fn the_revision_follows_the_graph_and_defaults_but_not_the_seed() {
    let wf = builtin(true, None);
    let base = wf.revision();
    assert_eq!(base.len(), 16);
    assert_eq!(builtin(false, Some(json!({ "ok": true }))).revision(), base, "the switch and the last test are not settings");
    let mut seeded = wf.clone();
    seeded.inputs[3].default = json!(42);
    assert_eq!((seeded.revision(), seeded.fixed_seed()), (base.clone(), Some(42)));
    assert_eq!(wf.fixed_seed(), None);
    // The model reads the seed that is used when it gives none.
    let line = seeded.for_model();
    assert!(line.contains("seed (whole number, default 42: give another for a new image)") && !line.contains("random"), "{line}");
    let mut wide = wf.clone();
    wide.inputs[1].default = json!(512);
    assert_ne!(wide.revision(), base);
    let mut regraphed = wf;
    regraphed.graph["7"]["inputs"]["steps"] = json!(20);
    assert_ne!(regraphed.revision(), base);
}

#[test]
fn names_and_kinds() {
    assert!(is_id("product-shot") && is_id("a1") && !is_id("") && !is_id("A") && !is_id("-a") && !is_id(&"a".repeat(41)));
    assert!(is_input_name("background_2") && !is_input_name("2x") && !is_input_name("a-b"));
    for k in [Kind::Text, Kind::Integer, Kind::Number, Kind::Boolean] {
        assert_eq!(Kind::parse(k.as_str()), Some(k));
    }
    assert_eq!(Kind::parse("list"), None);
    assert_eq!(
        (Kind::of(&json!("a")), Kind::of(&json!(1)), Kind::of(&json!(1.5)), Kind::of(&json!(true))),
        (Some(Kind::Text), Some(Kind::Integer), Some(Kind::Number), Some(Kind::Boolean))
    );
    assert_eq!(Kind::of(&json!(["1", 0])), None);
    assert_eq!((show(&Value::Null), show(&json!("a")), show(&json!(3))), ("random".into(), "\"a\"".into(), "3".into()));
    assert!(is_sampler("KSamplerAdvanced") && is_sampler("CFGGuider") && !is_sampler("VAEDecode"));
}
