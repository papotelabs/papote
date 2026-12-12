use super::*;
use serde_json::json;

fn schema(properties: Value) -> Value {
    json!({ "type": "object", "properties": properties })
}

fn names(schema: &Value) -> Vec<(Vec<String>, String)> {
    header_params(schema)
        .unwrap()
        .into_iter()
        .map(|p| (p.path, p.name))
        .collect()
}

#[test]
fn parameters_reachable_through_properties_are_mirrored() {
    let schema = schema(json!({
        "region": { "type": "string", "x-mcp-header": "Region" },
        "query": { "type": "string" },
        "scope": { "type": "object", "properties": {
            "tenant": { "type": ["integer", "null"], "x-mcp-header": "Tenant-Id" },
        } },
    }));
    let mut found = names(&schema);
    found.sort();
    assert_eq!(
        found,
        [
            (vec!["region".to_owned()], "Region".to_owned()),
            (
                vec!["scope".to_owned(), "tenant".to_owned()],
                "Tenant-Id".to_owned()
            ),
        ]
    );
    assert!(names(&json!({ "type": "object" })).is_empty());
}

#[test]
fn annotations_that_break_the_rules_are_refused() {
    let refused = [
        (
            schema(json!({ "a": { "type": "string", "x-mcp-header": "" } })),
            "empty",
        ),
        (
            schema(json!({ "a": { "type": "string", "x-mcp-header": "Bad Name" } })),
            "not an HTTP token",
        ),
        (
            schema(json!({ "a": { "type": "string", "x-mcp-header": "A\r\nX" } })),
            "not an HTTP token",
        ),
        (
            schema(json!({ "a": { "type": "string", "x-mcp-header": 3 } })),
            "not a string",
        ),
        (
            schema(json!({ "a": { "type": "number", "x-mcp-header": "A" } })),
            "integer, string or boolean",
        ),
        (
            schema(json!({ "a": { "x-mcp-header": "A" } })),
            "integer, string or boolean",
        ),
        (
            schema(json!({ "a": { "type": "object", "x-mcp-header": "A" } })),
            "integer, string or boolean",
        ),
        (
            schema(json!({
                "a": { "type": "string", "x-mcp-header": "Same" },
                "b": { "type": "string", "x-mcp-header": "sAME" },
            })),
            "twice",
        ),
        (
            schema(json!({ "a": { "type": "array",
                "items": { "type": "string", "x-mcp-header": "A" } } })),
            "not reachable",
        ),
        (
            schema(json!({ "a": { "oneOf": [{ "type": "string", "x-mcp-header": "A" }] } })),
            "not reachable",
        ),
        (
            json!({ "type": "object", "x-mcp-header": "Root" }),
            "not reachable",
        ),
        (
            json!({ "type": "object", "$defs": { "d": { "type": "string", "x-mcp-header": "D" } } }),
            "not reachable",
        ),
    ];
    for (schema, words) in refused {
        let e = header_params(&schema).unwrap_err();
        assert!(e.contains(words), "{schema}: {e}");
    }
}

#[test]
fn data_keywords_are_not_read_as_schemas() {
    let schema = schema(json!({
        "a": { "type": "object", "default": { "x-mcp-header": 1 },
               "examples": [{ "x-mcp-header": "x y" }] },
    }));
    assert!(names(&schema).is_empty());
}

#[test]
fn values_become_header_text_or_are_left_out() {
    let param = |path: &[&str]| HeaderParam {
        path: path.iter().map(|s| (*s).to_owned()).collect(),
        name: "X".into(),
    };
    let args = json!({ "s": "us-west1", "i": -7, "f": 42.0, "b": true, "n": null,
                       "deep": { "t": 3 }, "o": { "k": 1 }, "big": 9_007_199_254_740_992_u64,
                       "frac": 1.5 });
    let value = |path: &[&str]| header_value(&param(path), &args);
    assert_eq!(value(&["s"]), Ok(Some("us-west1".into())));
    assert_eq!(value(&["i"]), Ok(Some("-7".into())));
    assert_eq!(value(&["f"]), Ok(Some("42".into())));
    assert_eq!(value(&["b"]), Ok(Some("true".into())));
    assert_eq!(value(&["n"]), Ok(None));
    assert_eq!(value(&["missing"]), Ok(None));
    assert_eq!(value(&["deep", "t"]), Ok(Some("3".into())));
    assert_eq!(value(&["deep", "missing"]), Ok(None));
    assert!(value(&["o"]).is_err());
    assert!(value(&["big"]).is_err());
    assert!(value(&["frac"]).is_err());
}
