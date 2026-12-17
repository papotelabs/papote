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
fn openai_is_made_once_with_its_models_and_tiers() {
    let (_dir, factory) = factory(None);
    let factory = factory.with_openai_base_url("http://127.0.0.1:9/v1".into());
    let openai_first = Decision {
        default: Picked::OpenAi,
        reason: "OPENAI_API_KEY is set".into(),
        offered: vec![Picked::OpenAi, Picked::Demo],
    };
    let first = factory.build(&openai_first, &found(None)).unwrap();
    let again = factory.build(&openai_first, &found(None)).unwrap();
    assert!(Arc::ptr_eq(
        first.iter().next().unwrap(),
        again.iter().next().unwrap()
    ));
    let option = &first.options()[0];
    assert_eq!(
        (option.id.as_str(), option.label.as_str()),
        ("openai", "OpenAI")
    );
    assert_eq!(option.default_model, default_model(Picked::OpenAi));
    assert!(option.models.iter().any(|m| m.id == option.default_model));
    let tiers = papote_core::tiers::TierTable::new(&first.options(), &[]).provider("openai");
    use papote_core::agent_file::Tier;
    assert_eq!(tiers.mapped(Tier::Fast), Some("gpt-5-mini"));
    assert_eq!(tiers.mapped(Tier::Balanced), Some("gpt-5.1"));
    assert_eq!(tiers.mapped(Tier::Best), Some("gpt-5.2"));
}

#[test]
fn one_model_list_read_at_a_time_and_none_once_read() {
    let list = Arc::new(ModelList::default());
    let reading = list.start().unwrap();
    assert!(list.start().is_none(), "one under way");
    drop(reading);
    let reading = list.start().expect("a failed read lets the next build try");
    reading.succeeded();
    drop(reading);
    assert!(list.start().is_none(), "read once: never again");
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
