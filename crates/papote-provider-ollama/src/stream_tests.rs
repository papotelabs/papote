use super::*;
use std::time::Duration;

fn body_of(
    chunks: Vec<&'static [u8]>,
    endless: bool,
) -> BoxStream<'static, Result<bytes::Bytes, String>> {
    let head = futures_util::stream::iter(
        chunks
            .into_iter()
            .map(|c| Ok::<_, String>(bytes::Bytes::from_static(c))),
    );
    if endless {
        head.chain(futures_util::stream::pending()).boxed()
    } else {
        head.boxed()
    }
}

fn first() -> RawFrame {
    RawFrame {
        event: Some(CALL.to_owned()),
        data: "{}".to_owned(),
    }
}

async fn datas(s: &mut NdjsonStream) -> Vec<String> {
    let mut out = Vec::new();
    while let Some(frame) = s.next_frame().await {
        out.push(frame.expect("no error").data);
    }
    out
}

#[test]
fn lines_are_split_across_chunks_blank_ones_skipped() {
    let mut d = LineDecoder::default();
    d.push(b"{\"a\":");
    assert_eq!(d.next_line(), Ok(None));
    d.push(b"1}\r\n\n{\"b\"");
    assert_eq!(d.next_line(), Ok(Some("{\"a\":1}".into())));
    assert_eq!(d.next_line(), Ok(None));
    d.push(b":2}");
    assert_eq!(d.next_line(), Ok(None));
    assert_eq!(
        d.finish(),
        Some("{\"b\":2}".into()),
        "a last line with no newline"
    );
    assert_eq!(d.finish(), None);
}

#[test]
fn a_character_cut_between_chunks_is_whole_in_its_line() {
    let mut d = LineDecoder::default();
    let text = "{\"content\":\"é\"}\n".as_bytes();
    let cut = text.iter().position(|&b| b == 0xC3).expect("é") + 1;
    d.push(&text[..cut]);
    assert_eq!(d.next_line(), Ok(None));
    d.push(&text[cut..]);
    assert_eq!(d.next_line(), Ok(Some("{\"content\":\"é\"}".into())));
}

#[test]
fn a_line_that_never_ends_fails_instead_of_growing() {
    let mut d = LineDecoder::default();
    d.push(&vec![b'x'; MAX_LINE + 1]);
    assert_eq!(d.next_line(), Err(LineTooLong));
}

#[tokio::test]
async fn the_call_frame_comes_first_and_the_stream_stops_at_done_though_the_server_holds_on() {
    let body = body_of(
        vec![
            b"{\"message\":{\"content\":\"a\"},\"done\":false}\n{\"done\":",
            b"true}\n",
        ],
        true,
    );
    let mut s = NdjsonStream::new(body, first(), None);
    let frame = s.next_frame().await.expect("first").expect("ok");
    assert_eq!(frame.event.as_deref(), Some(CALL));
    let next = tokio::time::timeout(Duration::from_secs(5), datas(&mut s)).await;
    assert_eq!(
        next.expect("nothing read after the done line"),
        [
            "{\"message\":{\"content\":\"a\"},\"done\":false}",
            "{\"done\":true}"
        ]
    );
}

#[tokio::test]
async fn a_body_that_ends_without_done_ends_the_frames_for_the_parser_to_judge() {
    let body = body_of(vec![b"{\"done\":false}\n{\"done\":false}"], false);
    let mut s = NdjsonStream::new(body, first(), None);
    s.next_frame().await;
    assert_eq!(
        datas(&mut s).await,
        ["{\"done\":false}", "{\"done\":false}"]
    );
}

#[tokio::test]
async fn a_transport_error_ends_the_stream() {
    let body = futures_util::stream::iter([
        Ok(bytes::Bytes::from_static(b"{\"done\":false}\n")),
        Err("connection reset".to_owned()),
    ])
    .boxed();
    let mut s = NdjsonStream::new(body, first(), None);
    s.next_frame().await;
    assert!(s.next_frame().await.expect("line").is_ok());
    let e = s.next_frame().await.expect("error").unwrap_err();
    assert_eq!(
        (e.kind, e.message.as_str()),
        (ProviderErrorKind::Unavailable, "connection reset")
    );
    assert!(s.next_frame().await.is_none(), "nothing after the error");
}

#[tokio::test]
async fn the_done_line_raises_the_model_s_floor_from_ollama_s_count() {
    let models = Arc::new(Mutex::new(Models::default()));
    let learn = |max| Learn {
        models: models.clone(),
        model: "qwen3:4b".into(),
        answer: 8192,
        max,
    };
    // 60,000 prompt tokens and 8,192 of room: past 65,536.
    let body = body_of(
        vec![b"{\"done\":true,\"prompt_eval_count\":60000}\n"],
        false,
    );
    let mut s = NdjsonStream::new(body, first(), Some(learn(Some(262_144))));
    datas(&mut s).await;
    let floor = |m: &Arc<Mutex<Models>>| m.lock().expect("lock").floor.get("qwen3:4b").copied();
    assert_eq!(floor(&models), Some(131_072));
    // A small call after it does not lower it.
    let body = body_of(vec![b"{\"done\":true,\"prompt_eval_count\":300}\n"], false);
    let mut s = NdjsonStream::new(body, first(), Some(learn(Some(262_144))));
    datas(&mut s).await;
    assert_eq!(floor(&models), Some(131_072));
}
