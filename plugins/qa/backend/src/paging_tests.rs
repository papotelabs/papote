use super::*;

fn shape(part: &str, next: Value) -> Value {
    json!({ "text": part, "next": next })
}

#[test]
fn parts_joined_give_the_text_back_and_each_answer_fits_however_it_is_escaped() {
    let text: String = (0..60_000)
        .map(|i| match i % 6 {
            0 => '"',
            1 => '\n',
            2 => '\u{1}',
            3 => 'é',
            4 => '\\',
            _ => '日',
        })
        .collect();
    let (mut from, mut joined, mut parts) = (0, String::new(), 0);
    loop {
        let part = text_part(&text, from, shape).unwrap();
        assert!(json_len(&part) <= PAGE, "{}", json_len(&part));
        joined.push_str(part["text"].as_str().unwrap());
        parts += 1;
        match part["next"].as_u64() {
            Some(next) => {
                assert!(next as usize > from);
                from = next as usize;
            }
            None => break,
        }
    }
    assert_eq!(joined, text);
    assert!(parts > 3, "{parts}");
}

#[test]
fn an_empty_text_is_one_empty_part_and_a_from_past_the_end_is_refused() {
    assert_eq!(
        text_part("", 0, shape).unwrap(),
        json!({ "text": "", "next": null })
    );
    assert_eq!(text_part("aé", 1, shape).unwrap()["text"], "é");
    let why = text_part("ab", 2, shape).unwrap_err();
    assert!(why.contains("past the end"), "{why}");
    assert!(text_part("", 1, shape).is_err());
}
