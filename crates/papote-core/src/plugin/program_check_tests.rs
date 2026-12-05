use super::*;
use crate::plugin::permissions::parse_program;

fn req(text: &str) -> ProgramRequirement {
    parse_program(text).unwrap()
}

fn at(path: &str) -> Option<PathBuf> {
    Some(PathBuf::from(path))
}

#[test]
fn the_first_version_in_common_outputs() {
    let cases = [
        ("git version 2.43.0.windows.1\n", Some("2.43.0")),
        ("v22.6.0\n", Some("22.6.0")),
        ("cargo 1.86.0 (adcda6d0e 2025-03-11)", Some("1.86.0")),
        ("Python 3.12\n", Some("3.12.0")),
        (
            "ripgrep 14.1.1 (rev 4649aa9700)\n-SIMD -AVX",
            Some("14.1.1"),
        ),
        ("docker version 27.0.3-beta, build 1", Some("27.0.3")),
        ("tool 7 (built 2024)", None),
        ("", None),
        ("no digits here", None),
    ];
    for (output, want) in cases {
        assert_eq!(first_semver(output).as_deref(), want, "{output:?}");
    }
}

#[test]
fn a_version_inside_a_longer_dotted_run_is_not_taken_from_its_middle() {
    // An address or a build id is skipped whole; the version after it is the one taken.
    assert_eq!(
        first_semver("built at 10.0.0.1.5 then 1.2.3").as_deref(),
        Some("10.0.0")
    );
    assert_eq!(first_semver("id .5.6 v2.1").as_deref(), Some("2.1.0"));
}

#[test]
fn found_too_old_too_new_and_missing() {
    let git = req("git>=2.40");
    let found = judge(&git, at("/usr/bin/git"), Some("git version 2.43.0"));
    assert_eq!(found.state, ProgramState::Found);
    assert_eq!(found.version.as_deref(), Some("2.43.0"));
    assert_eq!(found.requires.as_deref(), Some(">=2.40"));

    let old = judge(&git, at("/usr/bin/git"), Some("git version 2.30.1"));
    assert_eq!(old.state, ProgramState::TooOld);

    let node = req("node<23");
    let new = judge(&node, at("/bin/node"), Some("v23.1.0"));
    assert_eq!(new.state, ProgramState::TooNew);

    let exact = req("rg=14.1");
    assert_eq!(
        judge(&exact, at("/rg"), Some("ripgrep 13.0.0")).state,
        ProgramState::TooOld
    );
    assert_eq!(
        judge(&exact, at("/rg"), Some("ripgrep 14.1.0")).state,
        ProgramState::Found
    );

    let missing = judge(&git, None, Some("git version 2.43.0"));
    assert_eq!(missing.state, ProgramState::Missing);
    assert_eq!(missing.version, None, "nothing ran, so no version");
}

#[test]
fn without_a_requirement_any_version_is_found_and_still_reported() {
    let plain = req("git");
    let c = judge(&plain, at("/usr/bin/git"), Some("git version 1.0.0"));
    assert_eq!(c.state, ProgramState::Found);
    assert_eq!(c.version.as_deref(), Some("1.0.0"));
    let silent = judge(&plain, at("/usr/bin/git"), None);
    assert_eq!(silent.state, ProgramState::Found);
    assert_eq!(silent.version, None);
}

#[test]
fn an_unreadable_version_is_kept_usable_when_a_requirement_exists() {
    let c = judge(&req("tool>=2"), at("/tool"), Some("tool, no version"));
    assert_eq!(c.state, ProgramState::UnknownVersion);
    assert!(c.state.usable());
}

#[test]
fn only_usable_programs_have_their_path_recorded() {
    let checks = vec![
        judge(&req("git>=2.40"), at("/git"), Some("2.43.0")),
        judge(&req("node>=22"), at("/node"), Some("v20.1.0")),
        judge(&req("rg"), None, None),
        judge(&req("tool>=1"), at("/tool"), Some("?")),
    ];
    let paths = recorded_paths(&checks);
    assert_eq!(
        paths.keys().map(String::as_str).collect::<Vec<_>>(),
        ["git", "tool"]
    );
}

#[test]
fn the_wire_shape() {
    let c = judge(&req("git>=2.40"), at("/usr/bin/git"), Some("2.30.1"));
    assert_eq!(
        serde_json::to_value(&c).unwrap(),
        serde_json::json!({
            "name": "git",
            "requires": ">=2.40",
            "path": "/usr/bin/git",
            "version": "2.30.1",
            "state": "too-old",
        })
    );
    let missing = judge(&req("rg"), None, None);
    assert_eq!(
        serde_json::to_value(&missing).unwrap(),
        serde_json::json!({ "name": "rg", "state": "missing" })
    );
}
