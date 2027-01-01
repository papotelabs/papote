use super::*;
use papote_core::ids::{ConversationId, IdGen, RunId};

struct One;
impl IdGen for One {
    fn ulid(&self) -> String {
        "01ARZ3NDEKTSV4RRFFQ69G5FAV".into()
    }
}

pub(crate) fn request(session: SessionStart, model: &str) -> SegmentRequest {
    SegmentRequest {
        run: RunId::generate(&One),
        conversation: ConversationId::generate(&One),
        agent: "assistant".into(),
        model: model.into(),
        effort: None,
        system: "Be brief.".into(),
        prompt: "secret plans".into(),
        images: Vec::new(),
        session,
        working_folder: None,
        tools: Vec::new(),
        budget_micros: Some(2_500_000),
        limits: Default::default(),
        slot_wait: Default::default(),
        secret: false,
    }
}

fn spec(request: &SegmentRequest, program: &str) -> Spec {
    let env = vec![("PATH".into(), "p".into())];
    segment_spec(
        request,
        &Setup {
            program: Path::new(program),
            settings: Path::new("r_1.settings.json"),
            system_file: Path::new("r_1.system.md"),
            folder: Path::new("."),
            env: &env,
            credential: "cred",
        },
    )
}

fn args(spec: &Spec) -> Vec<String> {
    spec.arg_list()
        .iter()
        .map(|a| a.to_string_lossy().into_owned())
        .collect()
}

#[test]
fn a_first_segment_streams_json_asks_nothing_and_never_carries_the_prompt() {
    let s = spec(
        &request(SessionStart::New("pending-1".into()), "default"),
        "gemini",
    );
    let a = args(&s);
    let at = |f: &str| a.iter().position(|x| x == f).map(|i| a[i + 1].clone());
    assert_eq!(at("--output-format").as_deref(), Some("stream-json"));
    assert_eq!(
        at("--approval-mode").as_deref(),
        Some("default"),
        "never yolo"
    );
    assert_eq!(at("--allowed-mcp-server-names").as_deref(), Some("papote"));
    assert_eq!(at("--extensions").as_deref(), Some("none"));
    assert_eq!(at("--model"), None, "default leaves the CLI's model");
    assert_eq!(at("--resume"), None);
    assert!(!a.iter().any(|x| x == "-p" || x == "--yolo" || x == "-y"));
    assert!(!a.iter().any(|x| x.contains("secret") || x.contains("cred")));
    assert_eq!(s.env_var(CREDENTIAL_VAR), Some("cred".as_ref()));
    assert_eq!(s.env_var(SYSTEM_MD_VAR), Some("r_1.system.md".as_ref()));
    assert_eq!(s.env_var(SETTINGS_VAR), Some("r_1.settings.json".as_ref()));
    assert_eq!(s.memory_limit_bytes(), Some(4096 * 1024 * 1024));
}

#[test]
fn a_later_segment_resumes_the_clis_session_but_never_a_stand_in() {
    let s = spec(
        &request(
            SessionStart::Resume("6f1c2a52-8d0e".into()),
            "gemini-2.5-flash",
        ),
        "gemini",
    );
    let a = args(&s);
    let at = |f: &str| a.iter().position(|x| x == f).map(|i| a[i + 1].clone());
    assert_eq!(at("--resume").as_deref(), Some("6f1c2a52-8d0e"));
    assert_eq!(at("--model").as_deref(), Some("gemini-2.5-flash"));
    let pending = format!("{}abc", crate::PENDING);
    assert_eq!(resume_id(&SessionStart::Resume(pending)), None);
    // Else a session the CLI no longer has makes it start itself again for ever.
    assert_eq!(s.env_var(NO_RELAUNCH_VAR), Some("true".as_ref()));
}

#[test]
fn a_batch_launcher_runs_with_no_memory_cap() {
    let s = spec(
        &request(SessionStart::New("x".into()), "default"),
        "C:\\npm\\gemini.cmd",
    );
    assert_eq!(s.memory_limit_bytes(), None);
}

#[test]
fn only_allowlisted_variables_pass_and_the_key_is_one_of_them() {
    let vars = [
        ("PATH", "p"),
        ("ANTHROPIC_API_KEY", "sk"),
        ("GEMINI_API_KEY", "g"),
        ("GEMINI_SYSTEM_MD", "/elsewhere.md"),
        ("LC_ALL", "C"),
    ]
    .map(|(k, v)| (OsString::from(k), OsString::from(v)));
    let kept: Vec<String> = allowed_env(vars)
        .into_iter()
        .map(|(k, _)| k.to_string_lossy().into_owned())
        .collect();
    assert_eq!(kept, ["PATH", "GEMINI_API_KEY", "LC_ALL"]);
}

#[test]
fn the_settings_trust_papote_alone_and_name_the_credential_by_variable() {
    let s = settings(4100, "r_1");
    let papote = &s["mcpServers"]["papote"];
    assert_eq!(papote["httpUrl"], "http://127.0.0.1:4100/mcp/r_1");
    assert_eq!(
        papote["headers"]["Authorization"],
        "Bearer ${PAPOTE_MCP_CREDENTIAL}"
    );
    assert_eq!(papote["trust"], true);
    assert_eq!(s["tools"]["core"], serde_json::json!([]));
    let excluded = s["tools"]["exclude"].as_array().map(Vec::len).unwrap_or(0);
    assert!(excluded >= 10, "the built-in tools are excluded");
    // A folder's own `.gemini/settings.json` cannot add a command that runs on the CLI's side:
    // the system settings that win over it empty both and switch the hooks off.
    assert_eq!(s["tools"]["discoveryCommand"], "");
    assert_eq!(s["tools"]["callCommand"], "");
    assert_eq!(s["hooksConfig"]["enabled"], false);
}
