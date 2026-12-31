//! The variables a shipped plugin gives its programs pass the core's rule for a plugin's
//! variables ([`check_variable`]), which the runner applies to every program a plugin starts:
//! a variable it refuses keeps the program from starting at all. The Rust plugin's backend
//! cannot depend on papote-core, so its list is compiled here from its own source (the plugin's
//! own tests check that its programs get no other). Here rather than in papote-core, which
//! reads no file of the plugins.

use papote_core::plugin::program_env::{check_name, check_variable};

#[path = "../../../plugins/rust/backend/src/program_env.rs"]
mod rust_program_env;

#[test]
fn the_rust_plugins_variables_pass_the_rule_the_runner_applies() {
    let given = rust_program_env::wrappers_off();
    assert_eq!(given.len(), rust_program_env::WRAPPERS.len());
    for (name, value) in &given {
        assert_eq!(check_variable(name, value), Ok(()), "{name}={value:?}");
        // Only as the plugin sets it: the name alone stays denied, as does any other value.
        assert!(check_name(name).is_err(), "{name}");
        assert!(check_variable(name, "sccache").is_err(), "{name}");
    }
}
