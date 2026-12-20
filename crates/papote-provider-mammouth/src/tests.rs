use super::*;
use papote_core::provider::{Provider, ProviderErrorKind};
use serde_json::json;

fn remote(raw: Value) -> RemoteModel {
    RemoteModel {
        id: raw["id"].as_str().unwrap_or_default().to_owned(),
        raw,
    }
}

#[test]
fn image_and_other_non_text_models_are_never_offered_for_conversations() {
    let listed = [
        json!({"id": "mammouth-recommended", "object": "model"}),
        json!({"id": "gpt-image-2"}),
        json!({"id": "gemini-nano-banana-2.1"}),
        json!({"id": "claude-sonnet-5-5"}),
        json!({"id": "text-embedding-4"}),
        json!({"id": "flux-3-pro"}),
        json!({"id": "painter-x", "output_modalities": ["image"]}),
        json!({"id": "writer-y", "architecture": {"output_modalities": ["text", "image"]}}),
        json!({"id": "claude-sonnet-5-5"}),
    ]
    .map(remote);
    let offered = conversation_models(&listed);
    let ids: Vec<&str> = offered.iter().map(|m| m.id.as_str()).collect();
    assert_eq!(
        ids,
        ["mammouth-recommended", "claude-sonnet-5-5", "writer-y"]
    );
    assert_eq!(offered[1].label, "Claude Sonnet 5.5");
    assert_eq!(offered[2].label, "writer-y");
    let builtin: Vec<RemoteModel> = MODELS
        .iter()
        .map(|(id, _)| remote(json!({ "id": id })))
        .collect();
    assert_eq!(
        conversation_models(&builtin),
        models(),
        "every built-in model writes text"
    );
    assert!(
        models()
            .iter()
            .all(|m| !IMAGE_MODELS.contains(&m.id.as_str()))
    );
}

#[test]
fn the_tiers_are_claude_haiku_sonnet_and_opus_and_each_is_priced() {
    let tiers = tier_defaults();
    let named: Vec<(Tier, &str)> = tiers.iter().map(|(t, m)| (*t, m.as_str())).collect();
    assert_eq!(
        named,
        [
            (Tier::Fast, "claude-haiku-5-5"),
            (Tier::Balanced, "claude-sonnet-5-5"),
            (Tier::Best, "claude-opus-5-5"),
        ]
    );
    let offered = models();
    for id in tiers.values() {
        assert!(offered.iter().any(|m| &m.id == id), "{id} is offered");
    }
    let table = prices();
    assert_eq!(table.price("claude-haiku-5-5"), price(0.10, 0.50));
    assert_eq!(table.price("mistral-large-4"), price(1.36, 4.18));
    assert_eq!(
        table.price("mammouth-recommended"),
        table.price("gpt-6-luna"),
        "priced as its current pick"
    );
    assert_eq!(table.price("gemini-4-hydrogen"), price(1.50, 7.50));
    assert_eq!(
        table.price("gpt-7-unknown"),
        price(4.0, 20.0),
        "the dearest prices the unknown"
    );
    assert!(offered.iter().any(|m| m.id == DEFAULT_MODEL));
}

#[test]
fn the_provider_offers_the_builtin_models_until_a_listing_replaces_them()
-> Result<(), ProviderError> {
    let p = provider(None, DEFAULT_BASE_URL, Vec::new())?;
    assert_eq!((p.name(), p.label()), ("mammouth", "Mammouth"));
    assert_eq!(p.models(), models());
    let listed = vec![option("claude-sonnet-5-5", "Claude Sonnet 5.5")];
    let p = provider(Some("k".into()), DEFAULT_BASE_URL, listed.clone())?;
    assert_eq!(p.models(), listed);
    Ok(())
}

#[tokio::test]
async fn without_a_key_nothing_is_sent_and_the_error_says_where_to_set_it()
-> Result<(), ProviderError> {
    let n = network(Some("  ".into()), "http://127.0.0.1:9/v1")?;
    let Err(e) = n.list_models().await else {
        panic!("listed without a key");
    };
    assert_eq!(e.kind, ProviderErrorKind::Authentication);
    assert!(e.message.contains(KEY_VARIABLE), "{}", e.message);
    assert!(e.message.contains("Mammouth plugin"), "{}", e.message);
    Ok(())
}
