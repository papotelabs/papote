use super::*;
use papote_provider_http::text::MAX_ERROR_BODY;

fn chunks(sizes: &[usize]) -> impl futures_util::Stream<Item = Result<bytes::Bytes, ()>> {
    futures_util::stream::iter(
        sizes
            .iter()
            .map(|n| Ok(bytes::Bytes::from(vec![b'e'; *n])))
            .collect::<Vec<_>>(),
    )
}

#[tokio::test]
async fn an_error_body_is_read_up_to_its_cap_and_no_further() {
    let (body, exceeded) = read_capped(chunks(&[100, 200]), 1024).await;
    assert_eq!((body.len(), exceeded), (300, false));
    let (body, exceeded) = read_capped(chunks(&[1024]), 1024).await;
    assert_eq!((body.len(), exceeded), (1024, false), "exactly the cap");
    let (body, exceeded) = read_capped(chunks(&[1000, 25, 5000]), 1024).await;
    assert_eq!(
        (body.len(), exceeded),
        (1000, true),
        "the chunk over the cap is dropped"
    );
    // An endless body is left unread once over: the stream is not drained.
    let endless =
        futures_util::stream::repeat_with(|| Ok::<_, ()>(bytes::Bytes::from_static(&[b'x'; 4096])));
    let (body, exceeded) = read_capped(endless, MAX_ERROR_BODY).await;
    assert!(exceeded && body.len() <= MAX_ERROR_BODY);
}

#[tokio::test]
async fn a_stream_with_an_event_that_never_ends_fails_instead_of_growing() {
    let endless = futures_util::stream::repeat_with(|| {
        Ok::<_, reqwest::Error>(bytes::Bytes::from_static(&[b'x'; 65536]))
    });
    let mut stream = SseStream {
        body: endless.boxed(),
        decoder: SseDecoder::default(),
        ended: false,
        key: None,
    };
    let first = stream.next_frame().await.expect("an answer");
    let error = first.expect_err("the event is too long");
    assert_eq!(error.kind, ProviderErrorKind::Unavailable);
    assert!(error.message.contains("4 MiB"), "{}", error.message);
    assert!(
        stream.next_frame().await.is_none(),
        "nothing after the error"
    );
}

#[tokio::test]
async fn a_request_sent_and_timed_out_is_not_sent_again() {
    // Accepts, reads nothing back: the request went out, no answer comes.
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/v1/messages", listener.local_addr().unwrap());
    let holding = tokio::spawn(async move {
        let (socket, _) = listener.accept().await.unwrap();
        tokio::time::sleep(Duration::from_secs(30)).await;
        drop(socket);
    });
    let client = reqwest::Client::builder()
        .read_timeout(Duration::from_millis(200))
        .build()
        .unwrap();
    let timed_out = client.post(&url).body("{}").send().await.unwrap_err();
    assert!(timed_out.is_timeout(), "{timed_out}");
    assert!(
        !resend(&timed_out, false),
        "it may be running: not sent twice"
    );
    holding.abort();

    // Nothing listens: the request never left. Port 9 (discard) is closed on a test machine; a
    // port bound then freed could be taken by another test running beside this one.
    let url = "http://127.0.0.1:9/v1/messages";
    // Windows retries a refused connection for about 2 s: no read timeout to cut it short.
    // No proxy: one set in the environment would answer for the closed port.
    let direct = reqwest::Client::builder().no_proxy().build().unwrap();
    let refused = direct.post(url).send().await.unwrap_err();
    assert!(resend(&refused, false), "{refused:?}");
}
