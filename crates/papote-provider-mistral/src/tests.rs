use super::*;
use papote_core::provider::Provider;
use serde_json::json;

fn remote(raw: serde_json::Value) -> RemoteModel {
    RemoteModel {
        id: raw["id"].as_str().unwrap_or_default().to_owned(),
        raw,
    }
}

#[test]
fn only_models_able_to_call_tools_are_offered_for_conversations() {
    let listed = [
        json!({"id": "mistral-large-latest", "capabilities": {"completion_chat": true, "function_calling": true, "vision": true}}),
        json!({"id": "mistral-embed", "capabilities": {"completion_chat": false, "function_calling": false}}),
        json!({"id": "mistral-ocr-latest", "capabilities": {"completion_chat": false, "function_calling": true}}),
        json!({"id": "open-mistral-7b", "capabilities": {"completion_chat": true, "function_calling": false}}),
        json!({"id": "ministral-8b-latest", "capabilities": {"completion_chat": true, "function_calling": true}}),
        json!({"id": "no-capabilities"}),
        json!({"id": "mistral-large-latest", "capabilities": {"function_calling": true}}),
    ]
    .map(remote);
    let offered = conversation_models(&listed);
    let ids: Vec<&str> = offered.iter().map(|m| m.id.as_str()).collect();
    assert_eq!(ids, ["mistral-large-latest", "ministral-8b-latest"]);
    assert_eq!(
        offered[0].label, "Mistral Large",
        "a built-in keeps its name"
    );
    assert_eq!(offered[1].label, "ministral-8b-latest");
    assert!(offered.iter().all(|m| !m.takes_effort && !m.takes_images));
}

#[test]
fn the_tiers_are_small_medium_large_and_stand_in_when_the_listing_lacks_them() {
    let builtin = tier_defaults(&models());
    assert_eq!(
        builtin.get(&Tier::Fast).map(String::as_str),
        Some("mistral-small-latest")
    );
    assert_eq!(
        builtin.get(&Tier::Balanced).map(String::as_str),
        Some("mistral-medium-latest")
    );
    assert_eq!(
        builtin.get(&Tier::Best).map(String::as_str),
        Some("mistral-large-latest")
    );
    let listed: Vec<ModelOption> = [
        "mistral-small-2506",
        "magistral-small-latest",
        "mistral-large-2411",
        "codestral-2508",
    ]
    .into_iter()
    .map(|id| ModelOption::unnamed(id, false))
    .collect();
    let stand_in = tier_defaults(&listed);
    assert_eq!(
        stand_in.get(&Tier::Fast).map(String::as_str),
        Some("magistral-small-latest"),
        "a -latest alias first"
    );
    assert_eq!(
        stand_in.get(&Tier::Balanced),
        None,
        "no medium model listed"
    );
    assert_eq!(
        stand_in.get(&Tier::Best).map(String::as_str),
        Some("mistral-large-2411")
    );
}

#[test]
fn the_provider_offers_the_builtin_models_until_a_listing_replaces_them()
-> Result<(), ProviderError> {
    let p = provider(None, DEFAULT_BASE_URL, Vec::new())?;
    assert_eq!((p.name(), p.label()), ("mistral", "Mistral"));
    assert_eq!(p.models(), models());
    assert!(p.models().iter().any(|m| m.id == DEFAULT_MODEL));
    assert_eq!(p.price("anything"), FALLBACK, "an unknown model at the cap");
    assert_eq!(p.price("mistral-small-latest"), price(0.15, 0.6));
    let listed = vec![ModelOption::unnamed("mistral-small-latest", false)];
    let p = provider(Some("k".into()), DEFAULT_BASE_URL, listed.clone())?;
    assert_eq!(p.models(), listed);
    Ok(())
}

#[test]
fn prices_are_looked_up_by_exact_id_and_alias_and_an_unknown_id_gets_the_cap() {
    let table = prices();
    // An exact id, and the aliases that share its price.
    let large = table.price("mistral-large-4");
    assert_eq!(
        (large.input, large.output, large.cache_read),
        (0.7, 2.1, 0.07)
    );
    assert_eq!(table.price("mistral-large-latest"), large);
    assert_eq!(table.price("mistral-large-4-0"), large);
    assert_eq!(table.price("mistral-large-2411"), price(2.0, 6.0));
    assert_eq!(table.price("glm-5-2"), price(1.4, 4.4));
    assert_eq!(table.price("ministral-3b-2410"), price(0.04, 0.04));
    assert_eq!(table.price("devstral-latest"), price(0.4, 2.0));
    // An id not in the catalogue, or a near miss, is priced at the dearest input and output.
    for unknown in [
        "mistral-large-9",
        "Mistral-Large-Latest",
        "",
        "mistral-large",
    ] {
        assert_eq!(table.price(unknown), FALLBACK, "{unknown:?}");
    }
    assert_eq!((FALLBACK.input, FALLBACK.output), (2.0, 7.5));
    // The cap is never below a known price, and no id is listed twice.
    let mut ids: Vec<&str> = table.models.iter().map(|(id, _)| id.as_str()).collect();
    let under_the_cap = |p: &ModelPrice| {
        p.input <= FALLBACK.input
            && p.output <= FALLBACK.output
            && p.cache_read <= FALLBACK.cache_read
    };
    assert!(table.models.iter().all(|(_, p)| under_the_cap(p)));
    let all = ids.len();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), all);
    // Every built-in model has its own price.
    for m in models() {
        assert!(table.models.iter().any(|(id, _)| *id == m.id), "{}", m.id);
    }
}

#[test]
fn tool_call_ids_of_other_providers_are_sent_as_nine_letters_and_digits()
-> Result<(), ProviderError> {
    use papote_core::ids::{ConversationId, MessageId, RunId, ToolCallId};
    use papote_core::message::{Block, Message, MessageStatus, Role};
    use papote_core::provider::{ModelRequest, Presentation};
    use papote_core::time::Timestamp;

    let message = |n: u8, role, blocks| Message {
        id: MessageId::parse(&format!("m_{n:026}")).expect("a message id"),
        conversation_id: ConversationId::parse(&format!("c_{:026}", 0)).expect("a conversation id"),
        turn_id: RunId::parse(&format!("r_{:026}", 0)).expect("a run id"),
        role,
        status: MessageStatus::Complete,
        created_at: Timestamp(0),
        blocks,
        prompt_sources: None,
    };
    // Ids a Claude or an OpenAI model made, then carried over to Mistral mid-conversation.
    let foreign = ["toolu_01A09q90qw90lq917835lq9", "call_Xk3_long_openai_id"];
    let calls = foreign.map(|id| Block::ToolCall {
        id: ToolCallId(id.into()),
        name: "files.read".into(),
        input: json!({}),
        started_at: None,
    });
    let results = foreign.map(|id| Block::ToolResult {
        tool_call_id: ToolCallId(id.into()),
        content: "ok".into(),
        is_error: false,
        command: None,
        failure: None,
        images: Vec::new(),
    });
    let request = ModelRequest {
        model: DEFAULT_MODEL.into(),
        system: String::new(),
        messages: vec![
            message(1, Role::Assistant, calls.to_vec()),
            message(2, Role::Tool, results.to_vec()),
        ],
        tools: Vec::new(),
        max_tokens: 64,
        effort: None,
        attachments: Default::default(),
    };
    let net = network(Some("k".into()), DEFAULT_BASE_URL)?;
    let body =
        papote_provider_openai_compat::CompatPresentation::new(net.config()).present(&request)?;
    let sent: Vec<&str> = body["messages"][0]["tool_calls"]
        .as_array()
        .expect("the calls")
        .iter()
        .filter_map(|c| c["id"].as_str())
        .collect();
    assert_eq!(sent.len(), 2);
    for id in &sent {
        assert!(
            id.len() == 9 && id.bytes().all(|b| b.is_ascii_alphanumeric()),
            "{id}"
        );
    }
    let answered: Vec<&str> = body["messages"]
        .as_array()
        .expect("messages")
        .iter()
        .filter_map(|m| m["tool_call_id"].as_str())
        .collect();
    assert_eq!(answered, sent, "each result names its call");
    Ok(())
}

#[tokio::test]
async fn without_a_key_nothing_is_sent_and_the_error_says_where_to_set_it()
-> Result<(), ProviderError> {
    // An address nothing answers at: the call must fail before any connection.
    let n = network(None, "http://127.0.0.1:9/v1")?;
    let Err(e) = n.list_models().await else {
        panic!("listed without a key");
    };
    assert_eq!(
        e.kind,
        papote_core::provider::ProviderErrorKind::Authentication
    );
    assert!(e.message.contains(KEY_VARIABLE), "{}", e.message);
    assert!(e.message.contains("Mistral plugin"), "{}", e.message);
    Ok(())
}
