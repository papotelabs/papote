use super::*;
use papote_core::provider::{Provider, ProviderErrorKind};
use serde_json::json;

fn remote(id: &str) -> RemoteModel {
    RemoteModel {
        id: id.to_owned(),
        raw: json!({ "id": id, "object": "model", "owned_by": "openai" }),
    }
}

#[test]
fn every_builtin_model_is_priced_offered_and_cheaper_than_the_fallback() -> Result<(), ProviderError>
{
    let ids: Vec<String> = models().into_iter().map(|m| m.id).collect();
    let priced: Vec<String> = prices().models.into_iter().map(|(id, _)| id).collect();
    assert_eq!(ids, priced);
    for (id, _, p) in MODELS {
        assert!(
            p.input < FALLBACK.input && p.output < FALLBACK.output,
            "{id} is dearer than the fallback"
        );
    }
    assert!(
        models().iter().all(|m| m.takes_effort && m.takes_images),
        "the built-in models take an effort and read images"
    );
    let p = provider(None, DEFAULT_BASE_URL, Vec::new())?;
    assert_eq!((p.name(), p.label()), ("openai", "OpenAI"));
    assert_eq!(p.models(), models());
    assert!(p.models().iter().any(|m| m.id == DEFAULT_MODEL));
    assert_eq!(p.price("gpt-9-unknown"), FALLBACK);
    assert_eq!(p.price("gpt-5-mini"), price(0.25, 2.0, 0.025));
    let listed = vec![ModelOption::unnamed("gpt-4.1", false)];
    let p = provider(Some("k".into()), DEFAULT_BASE_URL, listed.clone())?;
    assert_eq!(p.models(), listed, "a listing replaces the built-in models");
    Ok(())
}

#[test]
fn only_chat_models_of_the_list_are_kept() {
    for id in [
        "gpt-5.2",
        "gpt-5-mini",
        "gpt-4.1",
        "o3",
        "o4-mini",
        "chatgpt-4o-latest",
    ] {
        assert!(is_chat_model(id), "{id}");
    }
    for id in [
        "text-embedding-3-large",
        "whisper-1",
        "dall-e-3",
        "gpt-image-1",
        "gpt-4o-realtime-preview",
        "gpt-4o-mini-tts",
        "gpt-4o-transcribe",
        "gpt-4o-search-preview",
        "gpt-3.5-turbo-instruct",
        "gpt-5.2-pro",
        "o3-pro",
        "gpt-5-codex",
        "o3-deep-research",
        "omni-moderation-latest",
        "o",
        "",
    ] {
        assert!(!is_chat_model(id), "{id}");
    }
}

#[test]
fn a_listing_offers_its_builtin_models_first_then_its_other_chat_models_by_id() {
    let listed = [
        "o4-mini",
        "text-embedding-3-large",
        "gpt-5-mini",
        "gpt-4.1",
        "gpt-5.2",
        "gpt-4.1",
        "gpt-image-1",
        "gpt-5-mini",
    ]
    .map(remote);
    let offered = conversation_models(&listed);
    let ids: Vec<&str> = offered.iter().map(|m| m.id.as_str()).collect();
    assert_eq!(ids, ["gpt-5.2", "gpt-5-mini", "gpt-4.1", "o4-mini"]);
    assert_eq!(offered[0].label, "GPT-5.2", "a built-in keeps its name");
    assert!(offered[1].takes_effort && offered[1].takes_images);
    assert_eq!(offered[2].label, "gpt-4.1", "another is named by its id");
    assert!(
        !offered[2].takes_effort && !offered[2].takes_images,
        "what a listed model takes is not known"
    );
    assert!(conversation_models(&[]).is_empty());
}

#[test]
fn the_tiers_are_mini_5_1_and_5_2_when_offered() {
    let all = tier_defaults(&models());
    assert_eq!(all.get(&Tier::Fast).map(String::as_str), Some("gpt-5-mini"));
    assert_eq!(
        all.get(&Tier::Balanced).map(String::as_str),
        Some(DEFAULT_MODEL)
    );
    assert_eq!(all.get(&Tier::Best).map(String::as_str), Some("gpt-5.2"));
    let some = tier_defaults(&conversation_models(&["gpt-5.1", "gpt-4.1"].map(remote)));
    assert_eq!(
        some.into_iter().collect::<Vec<_>>(),
        [(Tier::Balanced, "gpt-5.1".to_owned())],
        "a tier whose model is not offered is left out"
    );
}

#[tokio::test]
async fn without_a_key_nothing_is_sent_and_the_error_says_where_to_set_it()
-> Result<(), ProviderError> {
    // An address nothing answers at: the call must fail before any connection.
    let n = network(None, "http://127.0.0.1:9/v1")?;
    let Err(e) = n.list_models().await else {
        panic!("listed without a key");
    };
    assert_eq!(e.kind, ProviderErrorKind::Authentication);
    assert!(e.message.contains(KEY_VARIABLE), "{}", e.message);
    assert!(e.message.contains("OpenAI plugin"), "{}", e.message);
    Ok(())
}

#[test]
fn the_body_carries_openais_cap_field_and_effort_word() -> Result<(), ProviderError> {
    let n = network(Some("k".into()), DEFAULT_BASE_URL)?;
    let config = n.config();
    assert_eq!(config.max_tokens_field, "max_completion_tokens");
    assert_eq!(
        config.reasoning_efforts,
        Some(["low", "medium", "high", "high"]),
        "max asks for high, which every reasoning model takes"
    );
    assert!(config.include_usage);
    Ok(())
}
