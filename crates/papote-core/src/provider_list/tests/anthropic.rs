use super::*;

#[test]
fn a_key_the_api_refused_is_not_available_nor_the_default_and_its_row_says_so() {
    let with = |check: ApiKeyCheck| Detection {
        anthropic_key: ApiKeyFound::Stored,
        anthropic_check: check,
        ..with_claude()
    };
    let refused = with(ApiKeyCheck::Refused("invalid x-api-key".into()));
    let d = decide(None, None, &refused, false);
    assert_eq!(d.default, Picked::ClaudeCode, "a refused key is not chosen");
    assert!(!d.offered.contains(&Picked::Anthropic));
    assert!(!can_be_default(Picked::Anthropic, &refused, false));
    let row = |det: &Detection| {
        let listed = view_of(det, &decide(None, None, det, false), None);
        let row = listed.providers.into_iter().find(|p| p.id == "anthropic");
        row.map(|r| (r.state, r.detail, r.problem))
    };
    assert_eq!(
        row(&refused),
        Some((
            ProviderState::NotConfigured,
            "an API key is saved in Papote's secret store, but the Anthropic API refused the key: invalid x-api-key"
                .into(),
            Some(ProviderProblem::BadKey)
        ))
    );
    // Accepted: the same place, said checked; and a key whose check did not settle stays usable.
    assert_eq!(
        row(&with(ApiKeyCheck::Accepted)),
        Some((
            ProviderState::Available,
            "an API key is saved in Papote's secret store; the Anthropic API accepted it".into(),
            None
        ))
    );
    assert!(can_be_default(
        Picked::Anthropic,
        &with(ApiKeyCheck::NotChecked),
        false
    ));
}
