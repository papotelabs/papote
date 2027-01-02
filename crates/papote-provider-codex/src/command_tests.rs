//! The command line of a segment: new and resumed threads, the overrides that leave approvals
//! to Papote, the environment allowlist and the TOML quoting.

use super::*;
use papote_core::fakes::CountingIds;
use papote_core::ids::{ConversationId, RunId};
use std::path::PathBuf;

pub(crate) fn request(
    model: &str,
    effort: Option<Effort>,
    session: SessionStart,
) -> SegmentRequest {
    let ids = CountingIds::default();
    SegmentRequest {
        run: RunId::generate(&ids),
        conversation: ConversationId::generate(&ids),
        agent: "assistant".into(),
        model: model.into(),
        effort,
        system: "You are Papote's assistant.".into(),
        prompt: "the person's words".into(),
        images: Vec::new(),
        session,
        working_folder: None,
        tools: Vec::new(),
        budget_micros: None,
        limits: Default::default(),
        slot_wait: Default::default(),
        secret: false,
    }
}

fn args_of(request: &SegmentRequest) -> Vec<String> {
    let instructions = PathBuf::from("C:\\data\\codex\\runs\\r_1.instructions.md");
    let folder = PathBuf::from("C:\\work");
    segment_args(
        request,
        &Setup {
            program: Path::new("codex"),
            port: 4123,
            run: "r_1",
            instructions: &instructions,
            folder: &folder,
            env: &[],
            credential: "secret",
        },
    )
}

/// The value of each `-c` override.
fn overrides(args: &[String]) -> Vec<&str> {
    args.windows(2)
        .filter(|w| w[0] == "-c")
        .map(|w| w[1].as_str())
        .collect()
}

#[test]
fn a_new_thread_reads_its_prompt_from_stdin_with_approvals_left_to_papote() {
    let args = args_of(&request(
        crate::DEFAULT_MODEL,
        None,
        SessionStart::New("pending-1".into()),
    ));
    assert_eq!(
        args[..5],
        [
            "exec",
            "--json",
            "--skip-git-repo-check",
            "--sandbox",
            "read-only"
        ]
    );
    assert_eq!(args.last().map(String::as_str), Some("-"));
    assert!(!args.iter().any(|a| a == "resume" || a == "--model"));
    assert!(
        !args.iter().any(|a| a.contains("the person's words")),
        "the prompt is never an argument"
    );
    assert!(
        !args.iter().any(|a| a.contains("secret")),
        "nor the credential"
    );
    let set = overrides(&args);
    for expected in [
        "approval_policy=\"never\"",
        "features.shell_tool=false",
        "project_doc_max_bytes=0",
        "notify=[]",
        "model_instructions_file=\"C:\\\\data\\\\codex\\\\runs\\\\r_1.instructions.md\"",
        "mcp_servers={papote={url=\"http://127.0.0.1:4123/mcp/r_1\",\
         bearer_token_env_var=\"PAPOTE_MCP_CREDENTIAL\",startup_timeout_sec=30,\
         tool_timeout_sec=86400}}",
    ] {
        assert!(set.contains(&expected), "{expected} in {set:?}");
    }
    assert!(!set.iter().any(|s| s.starts_with("model_reasoning_effort")));
}

#[test]
fn a_resumed_thread_names_it_after_the_flags_and_a_model_and_effort_are_passed() {
    let args = args_of(&request(
        "gpt-5.1-codex-max",
        Some(Effort::Max),
        SessionStart::Resume("0199a213-81c0-7800-8aa1-bbab2a035a53".into()),
    ));
    let n = args.len();
    assert_eq!(
        args[n - 3..],
        ["resume", "0199a213-81c0-7800-8aa1-bbab2a035a53", "-"]
    );
    let model = args.iter().position(|a| a == "--model").unwrap();
    assert_eq!(args[model + 1], "gpt-5.1-codex-max");
    assert!(model < n - 3, "exec's options come before `resume`");
    assert!(overrides(&args).contains(&"model_reasoning_effort=\"xhigh\""));
}

#[test]
fn a_stand_in_id_is_never_resumed() {
    assert_eq!(
        resume_id(&SessionStart::Resume("pending-ab".into())),
        None,
        "its first segment ended before the thread started"
    );
    assert_eq!(resume_id(&SessionStart::New("x".into())), None);
    assert_eq!(resume_id(&SessionStart::Resume("t".into())), Some("t"));
}

#[test]
fn efforts_map_to_the_clis_words_and_max_only_where_a_model_takes_it() {
    assert_eq!(effort_value(Effort::Low, "gpt-5.2"), "low");
    assert_eq!(effort_value(Effort::Medium, "gpt-5.2"), "medium");
    assert_eq!(effort_value(Effort::High, "default"), "high");
    assert_eq!(effort_value(Effort::Max, "gpt-5.3-codex"), "xhigh");
    assert_eq!(effort_value(Effort::Max, "gpt-5.1-codex-mini"), "high");
    assert_eq!(effort_value(Effort::Max, "default"), "high");
    assert_eq!(model_flag("default"), None);
    assert_eq!(model_flag("gpt-5.2"), Some("gpt-5.2"));
}

#[test]
fn toml_strings_are_escaped() {
    assert_eq!(toml_string("a\"b\\c"), "\"a\\\"b\\\\c\"");
    assert_eq!(toml_string("line\nbreak"), "\"line\\u000Abreak\"");
}

#[test]
fn only_allowlisted_variables_reach_codex() {
    let vars = [
        ("PATH", "p"),
        ("CODEX_HOME", "h"),
        ("OPENAI_API_KEY", "k"),
        ("LC_ALL", "C"),
        ("ANTHROPIC_API_KEY", "no"),
        ("GITHUB_TOKEN", "no"),
    ]
    .map(|(k, v)| (OsString::from(k), OsString::from(v)));
    let kept: Vec<String> = allowed_env(vars)
        .into_iter()
        .map(|(k, _)| k.to_string_lossy().into_owned())
        .collect();
    assert_eq!(kept, ["PATH", "CODEX_HOME", "OPENAI_API_KEY", "LC_ALL"]);
}

#[test]
fn the_spec_carries_the_credential_in_the_environment_only() {
    let req = request("gpt-5.2", None, SessionStart::New("pending-1".into()));
    let instructions = PathBuf::from("i.md");
    let folder = PathBuf::from("w");
    let env = [(OsString::from("PATH"), OsString::from("p"))];
    let spec = segment_spec(
        &req,
        &Setup {
            program: Path::new("codex"),
            port: 1,
            run: "r_1",
            instructions: &instructions,
            folder: &folder,
            env: &env,
            credential: "secret",
        },
    );
    assert_eq!(
        spec.env_var(CREDENTIAL_VAR),
        Some(std::ffi::OsStr::new("secret"))
    );
    assert_eq!(spec.env_var("PATH"), Some(std::ffi::OsStr::new("p")));
    assert!(!spec.arg_list().iter().any(|a| a == "secret"));
    assert!(is_batch(Path::new("C:\\npm\\codex.CMD")));
    assert!(!is_batch(Path::new("C:\\x\\codex.exe")));
}
