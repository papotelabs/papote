//! The fuel stops a template that would write or allocate far more than a prompt may hold.

use super::*;

const LOOPS_OPEN: &str = "{% for a in [1,2,3,4,5,6,7,8,9,10] %}\
    {% for b in [1,2,3,4,5,6,7,8,9,10] %}\
    {% for c in [1,2,3,4,5,6,7,8,9,10] %}";
const LOOPS_CLOSE: &str = "{% endfor %}{% endfor %}{% endfor %}";
const BIG: &str = r#"{% set s = "x" * 100000 %}"#;

fn render_default(template: &str) -> Result<String, TemplateError> {
    render(template, &RenderContext::default())
}

fn assert_refused(template: &str) {
    match render_default(template) {
        Ok(text) => panic!(
            "rendered {} bytes instead of running out of fuel",
            text.len()
        ),
        Err(e) => assert!(!e.message.is_empty()),
    }
}

#[test]
fn a_huge_repetition_is_refused_for_fuel_before_it_is_allocated() {
    let err = render_default(r#"{{ "x" * 100000000 }}"#).unwrap_err();
    assert!(err.message.to_lowercase().contains("fuel"), "{err}");
}

#[test]
fn nested_loops_printing_a_big_string_run_out_of_fuel() {
    assert_refused(&format!("{BIG}{LOOPS_OPEN}{{{{ s }}}}{LOOPS_CLOSE}"));
}

#[test]
fn nested_loops_capturing_a_big_string_in_a_set_block_run_out_of_fuel() {
    assert_refused(&format!(
        "{BIG}{{% set big %}}{LOOPS_OPEN}{{{{ s }}}}{LOOPS_CLOSE}{{% endset %}}{{{{ big | length }}}}"
    ));
}

#[test]
fn nested_loops_through_a_filter_run_out_of_fuel() {
    assert_refused(&format!(
        "{BIG}{LOOPS_OPEN}{{{{ (s ~ s ~ s) | upper }}}}{LOOPS_CLOSE}"
    ));
}

#[test]
fn nested_loops_through_center_run_out_of_fuel() {
    assert_refused(&format!(
        "{BIG}{LOOPS_OPEN}{{{{ s | center(200000) }}}}{LOOPS_CLOSE}"
    ));
}

#[test]
fn nested_loops_through_join_run_out_of_fuel() {
    assert_refused(&format!(
        "{BIG}{LOOPS_OPEN}{{{{ [s, s, s] | join(s) }}}}{LOOPS_CLOSE}"
    ));
}

#[test]
fn a_normal_template_still_renders() {
    let mut ctx = RenderContext::default();
    ctx.fact.insert("path".into(), "a.rs".into());
    let text = render(
        "Read {{ fact.path }}:{% for i in [1,2,3] %} {{ i }}{% endfor %}",
        &ctx,
    )
    .unwrap();
    assert_eq!(text, "Read a.rs: 1 2 3");
}
