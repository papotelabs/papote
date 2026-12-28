//! [`RealFactory`]: the providers a decision names, the default first with the model given, and
//! the same provider reused while it would be made the same (Claude Code keeps its slots).

use super::*;
use papote_core::provider_list::ClaudeCheck;

fn factory(model: Option<&str>) -> (tempfile::TempDir, RealFactory) {
    let dir = tempfile::tempdir().unwrap();
    // Nothing listens there: no test sends a turn.
    let factory = RealFactory::new(
        model.map(str::to_owned),
        "http://127.0.0.1:9".into(),
        dir.path().to_path_buf(),
    );
    (dir, factory)
}

fn decision(default: Picked) -> Decision {
    Decision {
        default,
        reason: "chosen by the test".into(),
        offered: vec![Picked::Demo, Picked::ClaudeCode, Picked::Anthropic],
    }
}

fn found(claude: Option<&str>) -> Detection {
    Detection {
        claude: ClaudeCheck {
            path: claude.map(PathBuf::from),
            ..ClaudeCheck::default()
        },
        ..Detection::default()
    }
}

fn names(set: &Providers) -> Vec<String> {
    set.iter().map(|p| p.name().to_owned()).collect()
}

#[test]
fn a_provider_not_offered_shows_its_built_in_models_when_it_has_some() {
    let (_dir, factory) = factory(None);
    let none = Detection::default();
    assert_eq!(
        factory.unoffered_models(Picked::Anthropic, &none),
        papote_provider_anthropic::models()
    );
    assert_eq!(
        factory.unoffered_models(Picked::Mammouth, &none),
        papote_provider_mammouth::models()
    );
    assert!(factory.unoffered_models(Picked::Mammouth, &none).len() > 1);
    assert!(
        factory
            .unoffered_models(Picked::GeminiCli, &none)
            .is_empty()
    );
    assert!(factory.unoffered_models(Picked::Demo, &none).is_empty());
}

#[test]
fn every_offered_provider_is_made_once_the_default_first() {
    let (_dir, factory) = factory(Some("my-model"));
    let set = factory
        .build(&decision(Picked::ClaudeCode), &found(Some("/bin/claude")))
        .unwrap();
    let options = set.options();
    assert_eq!(options.len(), 3, "{:?}", names(&set));
    assert_eq!(options[0].id, papote_provider_claude_code::PROVIDER);
    assert_eq!(options[0].default_model, "my-model");
    assert_eq!(options[0].reason.as_deref(), Some("chosen by the test"));
    // The others keep their own default models.
    let demo = options
        .iter()
        .find(|o| o.default_model == crate::demo::DEMO_MODEL);
    assert!(demo.is_some(), "{options:?}");
}

#[test]
fn a_provider_is_reused_while_it_would_be_made_the_same() {
    let (_dir, factory) = factory(None);
    let same = || found(Some("/bin/claude"));
    let first = factory
        .build(&decision(Picked::Anthropic), &same())
        .unwrap();
    let again = factory
        .build(&decision(Picked::Anthropic), &same())
        .unwrap();
    let pairs: Vec<_> = first.iter().zip(again.iter()).collect();
    // Anthropic (the default) and Claude Code are the very same; the demo holds nothing.
    assert!(
        Arc::ptr_eq(pairs[0].0, pairs[0].1),
        "anthropic was made again"
    );
    let claude = |set: &Providers| {
        set.iter()
            .find(|p| p.name() == papote_provider_claude_code::PROVIDER)
            .cloned()
            .unwrap_or_else(|| panic!("no claude code in {:?}", names(set)))
    };
    let a = claude(&first);
    assert!(
        Arc::ptr_eq(&a, &claude(&again)),
        "claude code was made again"
    );
    assert_eq!(
        first.options()[0].default_model,
        default_model(Picked::Anthropic)
    );

    // Another `claude` found, or none: Claude Code made anew.
    let moved = factory
        .build(&decision(Picked::Anthropic), &found(Some("/opt/claude")))
        .unwrap();
    let none = factory
        .build(&decision(Picked::Anthropic), &found(None))
        .unwrap();
    let (m, n) = (claude(&moved), claude(&none));
    assert!(!Arc::ptr_eq(&a, &m));
    assert!(!Arc::ptr_eq(&m, &n));
}

#[test]
fn mistral_and_mammouth_offer_what_detect_listed_with_their_tiers() {
    use papote_core::agent_file::Tier;
    use papote_core::choice::ModelOption;
    use papote_core::provider_list::{KeyFound, KeyedCheck};
    let (_dir, factory) = factory(None);
    let keyed = Decision {
        default: Picked::Mistral,
        reason: "MISTRAL_API_KEY is set".into(),
        offered: vec![Picked::Mistral, Picked::Mammouth],
    };
    let listed = |ids: &[&str]| KeyedCheck {
        key: KeyFound::Env,
        listed: Some(
            ids.iter()
                .map(|id| ModelOption::unnamed(*id, false))
                .collect(),
        ),
        list_failed: None,
        key_refused: false,
    };
    let detection = Detection {
        mistral: listed(&["mistral-small-latest", "mistral-large-2411"]),
        mammouth: KeyedCheck {
            key: KeyFound::Secret,
            ..KeyedCheck::default()
        },
        ..Detection::default()
    };
    let set = factory.build(&keyed, &detection).unwrap();
    let options = set.options();
    let ids: Vec<&str> = options.iter().map(|o| o.id.as_str()).collect();
    assert_eq!(ids, ["mistral", "mammouth"]);
    let mistral = &options[0];
    assert_eq!(mistral.models.len(), 2, "what Detect listed");
    assert_eq!(
        mistral.default_model, "mistral-small-latest",
        "medium not listed: the first"
    );
    assert_eq!(
        mistral.tier_defaults.get(&Tier::Best).map(String::as_str),
        Some("mistral-large-2411")
    );
    let mammouth = &options[1];
    assert_eq!(
        mammouth.models,
        papote_provider_mammouth::models(),
        "built-in"
    );
    assert_eq!(
        mammouth.default_model,
        papote_provider_mammouth::DEFAULT_MODEL
    );
    let tiers = papote_core::tiers::TierTable::new(&options, &[]);
    assert_eq!(
        tiers.provider("mammouth").mapped(Tier::Fast),
        Some("claude-haiku-5-5")
    );
    assert_eq!(
        tiers.provider("mistral").resolve(Tier::Balanced),
        Some((Tier::Best, "mistral-large-2411")),
        "the tier above stands in"
    );

    let again = factory.build(&keyed, &detection).unwrap();
    assert!(Arc::ptr_eq(
        set.get("mistral").unwrap(),
        again.get("mistral").unwrap()
    ));
    let relisted = Detection {
        mistral: listed(&["mistral-medium-latest"]),
        ..detection
    };
    let changed = factory.build(&keyed, &relisted).unwrap();
    assert!(!Arc::ptr_eq(
        set.get("mistral").unwrap(),
        changed.get("mistral").unwrap()
    ));
    assert_eq!(changed.options()[0].default_model, "mistral-medium-latest");
}

#[test]
fn openai_offers_its_builtin_models_with_effort_and_its_own_tiers() {
    use papote_core::agent_file::Tier;
    use papote_core::provider_list::{KeyFound, KeyedCheck};
    let (_dir, factory) = factory(None);
    let decision = Decision {
        default: Picked::OpenAi,
        reason: "OPENAI_API_KEY is set".into(),
        offered: vec![Picked::OpenAi],
    };
    let detection = Detection {
        openai: KeyedCheck {
            key: KeyFound::Env,
            ..KeyedCheck::default()
        },
        ..Detection::default()
    };
    let set = factory.build(&decision, &detection).unwrap();
    let options = set.options();
    let openai = &options[0];
    assert_eq!(
        (openai.id.as_str(), openai.label.as_str()),
        ("openai", "OpenAI")
    );
    assert_eq!(openai.models, papote_provider_openai::models(), "built-in");
    assert_eq!(openai.default_model, papote_provider_openai::DEFAULT_MODEL);
    assert!(openai.models.iter().all(|m| m.takes_effort));
    let tiers = papote_core::tiers::TierTable::new(&options, &[]);
    assert_eq!(
        tiers.provider("openai").mapped(Tier::Fast),
        Some("gpt-5-mini")
    );
    assert_eq!(tiers.provider("openai").mapped(Tier::Best), Some("gpt-5.2"));
    let again = factory.build(&decision, &detection).unwrap();
    assert!(Arc::ptr_eq(
        set.get("openai").unwrap(),
        again.get("openai").unwrap()
    ));
}

#[test]
fn codex_is_made_on_the_codex_found_and_kept_while_it_stays() {
    let (_dir, factory) = factory(None);
    let only = Decision {
        default: Picked::Codex,
        reason: String::new(),
        offered: vec![Picked::Codex],
    };
    let at = |path: &str| Detection {
        codex: papote_core::provider_list::CodexCheck {
            path: Some(PathBuf::from(path)),
            sign_in: Some("ChatGPT".into()),
            ..Default::default()
        },
        ..Detection::default()
    };
    let first = factory.build(&only, &at("/bin/codex")).unwrap();
    let options = first.options();
    assert_eq!(options[0].id, papote_provider_codex::PROVIDER);
    assert_eq!(
        options[0].default_model,
        papote_provider_codex::DEFAULT_MODEL
    );
    let again = factory.build(&only, &at("/bin/codex")).unwrap();
    let moved = factory.build(&only, &at("/opt/codex")).unwrap();
    let one = |set: &Providers| set.iter().next().cloned().unwrap();
    assert!(Arc::ptr_eq(&one(&first), &one(&again)));
    assert!(!Arc::ptr_eq(&one(&first), &one(&moved)));
}

#[test]
fn gemini_cli_is_made_on_the_gemini_found_and_kept_while_it_stays() {
    let (_dir, factory) = factory(None);
    let only = Decision {
        default: Picked::GeminiCli,
        reason: String::new(),
        offered: vec![Picked::GeminiCli],
    };
    let at = |path: &str| Detection {
        gemini: papote_core::provider_list::GeminiCheck {
            path: Some(PathBuf::from(path)),
            sign_in: Some("Google account".into()),
        },
        ..Detection::default()
    };
    let first = factory.build(&only, &at("/bin/gemini")).unwrap();
    let options = first.options();
    assert_eq!(options[0].id, papote_provider_gemini_cli::PROVIDER);
    assert_eq!(
        options[0].default_model,
        papote_provider_gemini_cli::DEFAULT_MODEL
    );
    let again = factory.build(&only, &at("/bin/gemini")).unwrap();
    let moved = factory.build(&only, &at("/opt/gemini")).unwrap();
    let one = |set: &Providers| set.iter().next().cloned().unwrap();
    assert!(Arc::ptr_eq(&one(&first), &one(&again)));
    assert!(!Arc::ptr_eq(&one(&first), &one(&moved)));
}

#[test]
fn ollama_offers_the_models_it_listed_with_no_default_tier_and_is_kept_while_they_stay() {
    let (_dir, factory) = factory(None);
    let only = Decision {
        default: Picked::Ollama,
        reason: String::new(),
        offered: vec![Picked::Ollama],
    };
    let listed = |names: &[&str]| Detection {
        ollama: Some(names.iter().map(|n| (*n).to_owned()).collect()),
        ..Detection::default()
    };
    let first = factory
        .build(&only, &listed(&["llama3.3:70b", "qwen3-coder:30b"]))
        .unwrap();
    let options = first.options();
    assert_eq!(options[0].id, papote_provider_ollama::PROVIDER);
    let ids: Vec<&str> = options[0].models.iter().map(|m| m.id.as_str()).collect();
    assert_eq!(ids, ["llama3.3:70b", "qwen3-coder:30b"], "nothing invented");
    assert_eq!(options[0].default_model, "llama3.3:70b", "the first listed");
    assert!(options[0].tier_defaults.is_empty());
    let again = factory
        .build(&only, &listed(&["llama3.3:70b", "qwen3-coder:30b"]))
        .unwrap();
    let one = |set: &Providers| set.iter().next().cloned().unwrap();
    assert!(Arc::ptr_eq(&one(&first), &one(&again)));
    let fewer = factory.build(&only, &listed(&["qwen3-coder:30b"])).unwrap();
    assert!(!Arc::ptr_eq(&one(&first), &one(&fewer)));
    assert_eq!(fewer.options()[0].default_model, "qwen3-coder:30b");
    // `--model` wins on the default provider.
    let (_dir, named) = self::factory(Some("mine:7b"));
    let set = named.build(&only, &listed(&["qwen3-coder:30b"])).unwrap();
    assert_eq!(set.options()[0].default_model, "mine:7b");
}

#[test]
fn the_demo_alone_needs_nothing() {
    let (_dir, factory) = factory(None);
    let only = Decision {
        default: Picked::Demo,
        reason: String::new(),
        offered: vec![Picked::Demo],
    };
    let set = factory.build(&only, &Detection::default()).unwrap();
    assert_eq!(set.options().len(), 1);
    assert_eq!(set.options()[0].default_model, crate::demo::DEMO_MODEL);
}
