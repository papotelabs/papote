use super::*;
use crate::fake::Fake;

#[test]
fn a_cache_write_costs_as_much_as_input() {
    let p = price(2.0, 8.0, 0.2);
    assert_eq!(
        (p.input, p.output, p.cache_read, p.cache_write),
        (2.0, 8.0, 0.2, 2.0)
    );
}

#[test]
fn an_unlisted_model_is_priced_like_the_first_listed() {
    let table = prices::<Fake>();
    assert_eq!(table.price("small").output, 2.0);
    assert_eq!(table.price("default"), table.price("big"));
    assert_eq!(table.price("newer-than-this"), table.price("big"));
}

#[test]
fn the_default_comes_first_then_the_listed_models_with_the_cli_s_effort() {
    let models = models::<Fake>();
    let ids: Vec<&str> = models.iter().map(|m| m.id.as_str()).collect();
    assert_eq!(ids, ["default", "big", "small"]);
    assert!(models.iter().all(|m| m.takes_effort && !m.takes_images));
}
