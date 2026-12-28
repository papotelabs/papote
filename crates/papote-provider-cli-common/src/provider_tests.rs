use super::*;
use crate::fake::{Fake, request};
use std::path::PathBuf;

fn provider(program: Option<PathBuf>, data: PathBuf) -> CliProvider<Fake> {
    CliProvider::new(Config::new(program, data))
}

#[test]
fn it_is_an_outside_agent_named_by_its_cli_with_its_models_and_prices() {
    let p = provider(None, PathBuf::from("data"));
    assert_eq!(p.kind(), ProviderKind::OutsideAgent);
    assert!(p.outside().is_some());
    assert_eq!((p.name(), p.label()), ("fake-cli", "Fake CLI"));
    let models = p.models();
    let ids: Vec<&str> = models.iter().map(|m| m.id.as_str()).collect();
    assert_eq!(ids, ["default", "big", "small"]);
    assert_eq!(p.price("default"), p.price("big"));
    assert!(p.price("small").output < p.price("big").output);
}

#[test]
fn a_new_session_is_a_stand_in_until_the_cli_names_it() {
    let p = provider(None, PathBuf::from("data"));
    let a = p.new_session_id();
    assert!(a.starts_with(PENDING) && a.len() > PENDING.len());
    assert_ne!(a, p.new_session_id());
}

#[tokio::test]
async fn a_single_model_call_is_refused_saying_so() {
    let p = provider(None, PathBuf::from("data"));
    let request = ModelRequest {
        model: "big".into(),
        system: String::new(),
        messages: Vec::new(),
        tools: Vec::new(),
        max_tokens: 16,
        effort: None,
        attachments: Default::default(),
    };
    let Err(e) = p.stream(&request).await else {
        panic!("a CLI runs whole turns");
    };
    assert_eq!(e.kind, ProviderErrorKind::Other);
    assert_eq!(
        e.message,
        "Fake CLI runs whole turns, not single model calls"
    );
}

#[tokio::test]
async fn a_segment_that_cannot_start_is_the_cli_s_failure() {
    let data = tempfile::tempdir().unwrap();
    let p = provider(None, data.path().to_owned());
    let Err(e) = p.start(request()).await else {
        panic!("no program, no segment");
    };
    assert_eq!(e.message, "no program");
}

#[tokio::test]
async fn forgetting_a_conversation_with_no_segment_running_is_nothing() {
    let p = provider(None, PathBuf::from("data"));
    let ids = papote_core::fakes::CountingIds::default();
    p.forget_conversation(&ConversationId::generate(&ids)).await;
}
