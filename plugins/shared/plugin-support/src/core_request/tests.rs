//! `ask` against a core that answers as it is told.

use serde_json::json;

use super::*;

struct Told(Result<String, String>, Vec<(String, String)>);

impl Core for Told {
    fn request(&mut self, method: &str, params: &str) -> Result<String, String> {
        self.1.push((method.to_owned(), params.to_owned()));
        self.0.clone()
    }
}

#[test]
fn a_json_answer_is_parsed_and_the_params_are_sent_as_text() {
    let mut core = Told(Ok("{\"ok\":true}".into()), Vec::new());
    assert_eq!(ask(&mut core, "run.list", &json!({ "v": 1 })).unwrap(), json!({ "ok": true }));
    assert_eq!(core.1, [("run.list".to_owned(), "{\"v\":1}".to_owned())]);
}

#[test]
fn an_answer_that_is_not_json_names_the_method() {
    let mut core = Told(Ok("nope".into()), Vec::new());
    let failed = ask(&mut core, "run.list", &json!({})).unwrap_err();
    assert!(failed.starts_with("run.list: the core's answer is not JSON: "), "{failed}");
}

#[test]
fn a_refusal_is_passed_through() {
    let mut core = Told(Err("not allowed".into()), Vec::new());
    assert_eq!(ask(&mut core, "run.stop", &json!({})).unwrap_err(), "not allowed");
}
