use super::*;
use crate::instructions::WorkspaceLayer;

fn layers(rules: &str, instructions: Option<&str>, agent: Option<&str>) -> Layers {
    Layers {
        rules: rules.to_owned(),
        setup: Default::default(),
        workspace: Some(WorkspaceLayer {
            permissions: "## Permissions\nYour approval level is \"Mine\".".into(),
            instructions: instructions.map(str::to_owned),
            ..Default::default()
        }),
        agent: agent.map(str::to_owned),
    }
}

#[test]
fn a_fingerprint_has_forty_lowercase_hex_digits() {
    assert!(is_fingerprint(&fingerprint("hello\n")));
    for not in [
        "",
        "ce013625030b",
        "CE013625030BA8DBA906F756967F9E9CA394464A",
        "ce013625030ba8dba906f756967f9e9ca394464g",
        "ce013625030ba8dba906f756967f9e9ca394464a0",
        "../../../../../../../../../../../etc/pass",
    ] {
        assert!(!is_fingerprint(not), "{not}");
    }
}

#[test]
fn each_file_named_comes_with_the_text_its_fingerprint_was_taken_from() {
    use PromptSourceKind::Agent;
    let own = "---\nname: x\n---\nBody\n";
    let agent = SourceText::workspace(Agent, ".papote/agents/x.md", own);
    // As read from a Windows checkout: kept as read, under the fingerprint of the LF text.
    let l = layers(crate::agents::RULES, Some("Be kind.\r\n"), Some("Body"));
    let files = IncludedFiles::of(&l, Some(&agent));

    assert_eq!(files.sources, included(&l, Some(&agent.source)));
    assert_eq!(files.sources.len(), 4);
    assert_eq!(files.texts.len(), 4);
    for (source, text) in files.sources.iter().zip(&files.texts) {
        assert_eq!(source.fingerprint, text.fingerprint, "{}", source.path);
        assert_eq!(fingerprint(&text.text), text.fingerprint, "{}", source.path);
    }
    let texts: Vec<&str> = files.texts.iter().map(|t| &*t.text).collect();
    assert_eq!(texts, [RULES_FILE, PERMISSIONS_FILE, "Be kind.\r\n", own]);
    assert_eq!(files.texts[2].fingerprint, fingerprint("Be kind.\n"));
}

#[test]
fn configured_rules_are_kept_as_configured_and_an_unwritten_file_has_no_text() {
    // Blank workspace instructions and an agent text from no file: neither is a source.
    let l = layers("Answer in one line.", Some(" \n"), Some("Body"));
    let files = IncludedFiles::of(&l, None);
    let texts: Vec<&str> = files.texts.iter().map(|t| &*t.text).collect();
    assert_eq!(texts, ["Answer in one line.", PERMISSIONS_FILE]);
    assert_eq!(files.sources[0].path, CONFIGURED_RULES);
    assert_eq!(files.texts[0], PromptText::of("Answer in one line."));
}

#[test]
fn the_record_names_the_text_sent_which_is_kept_whole_after_the_files() {
    let l = layers(crate::agents::RULES, None, None);
    let files = IncludedFiles::of(&l, None);
    let sources = files.sources.clone();
    let (record, texts) = files.record("The whole prompt.\n\nAs sent.");

    assert_eq!(
        record,
        PromptSources::new("The whole prompt.\n\nAs sent.", sources)
    );
    let named: Vec<&str> = record.fingerprints().collect();
    assert_eq!(named.len(), 3, "the prompt, the rules, the permissions");
    assert_eq!(named[0], record.fingerprint);
    // Every fingerprint the record names has its text, and nothing else is kept.
    let mut kept: Vec<&str> = texts.iter().map(|t| t.fingerprint.as_str()).collect();
    assert_eq!(kept.pop(), Some(record.fingerprint.as_str()));
    assert_eq!(kept, named[1..]);
    assert_eq!(&*texts[2].text, "The whole prompt.\n\nAs sent.");
}
