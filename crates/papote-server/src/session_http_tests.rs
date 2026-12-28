//! The body of a sign-in: its own short deadline, and a seat that a newcomer may take while it
//! is awaited. Time is paused, so a wait ends the moment nothing else can run.

use super::*;
use crate::auth::Token;
use crate::front_limits::BODY_DEADLINE;
use crate::http::read_head;
use crate::listen::build_front;
use crate::network::{Network, PublicOrigin};
use crate::seats::{Full, Seats};
use tokio::io::{AsyncWriteExt, DuplexStream};

const KEY: &str = "00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff";
const ORIGIN: &str = "https://p.example";

fn front() -> Front {
    let network = Network {
        public_origin: Some(PublicOrigin::parse(ORIGIN).unwrap()),
        ..Network::local(7420)
    };
    build_front(&network, Token::parse(KEY).unwrap(), Vec::new(), 7420).unwrap()
}

fn ip(text: &str) -> IpAddr {
    text.parse().unwrap()
}

/// A sign-in's head announcing `length` bytes of body, with `sent` of it behind: the head as
/// the server read it, the server's end and the client's (kept open).
async fn sign_in(length: usize, sent: &str) -> (Head, DuplexStream, DuplexStream) {
    let (mut client, mut server) = tokio::io::duplex(8192);
    let request = format!(
        "POST /papote/session HTTP/1.1\r\nHost: p.example\r\nOrigin: {ORIGIN}\r\n\
         Content-Type: application/json\r\nContent-Length: {length}\r\n\r\n{sent}"
    );
    client.write_all(request.as_bytes()).await.unwrap();
    let head = read_head(&mut server).await.unwrap();
    (head, server, client)
}

fn body() -> String {
    json!({ "key": KEY }).to_string()
}

#[tokio::test(start_paused = true)]
async fn a_body_that_never_comes_is_given_up_on_at_its_own_deadline_not_the_connections() {
    let front = front();
    let seats = Seats::new(1, 8);
    let seat = seats.take(ip("203.0.113.1"), false).unwrap();
    seat.head_in();
    let (head, mut server, _client) = sign_in(body().len(), "").await;
    let started = Instant::now();
    let whole = started + front.limits.deadline;
    let answer = handle(&front, &head, &mut server, ip("203.0.113.1"), whole, &seat).await;
    assert_eq!(answer.map(|a| a.status()), Some(408));
    let took = started.elapsed();
    assert!(
        took >= BODY_DEADLINE && took < front.limits.deadline,
        "{took:?}"
    );
    assert!(took < BODY_DEADLINE + Duration::from_millis(50), "{took:?}");
    // The connection's own deadline still bounds it when it is the nearer one.
    let (head, mut server, _client) = sign_in(body().len(), "{\"key\":").await;
    let started = Instant::now();
    let soon = started + Duration::from_secs(1);
    let answer = handle(&front, &head, &mut server, ip("203.0.113.1"), soon, &seat).await;
    assert_eq!(answer.map(|a| a.status()), Some(408));
    assert!(started.elapsed() < BODY_DEADLINE, "{:?}", started.elapsed());
}

#[tokio::test(start_paused = true)]
async fn a_newcomer_takes_the_seat_of_a_sign_in_whose_body_has_not_come() {
    let front = front();
    let seats = Seats::new(1, 8);
    let seat = seats.take(ip("203.0.113.1"), false).unwrap();
    seat.head_in();
    let (head, mut server, _client) = sign_in(body().len(), "").await;
    let whole = Instant::now() + front.limits.deadline;
    let started = Instant::now();
    // The connection, as the front door runs it: the seat goes back when it ends.
    let waiting = async {
        let answer = handle(&front, &head, &mut server, ip("203.0.113.1"), whole, &seat).await;
        drop(seat);
        answer
    };
    // Polled in this order: the sign-in is waiting for its body when the newcomer arrives.
    let (answer, newcomer) = tokio::join!(waiting, seats.take_or_evict(ip("203.0.113.2"), false));
    assert!(answer.is_none(), "closed without an answer");
    assert!(newcomer.is_ok(), "the newcomer was turned away");
    assert_eq!(
        started.elapsed(),
        Duration::ZERO,
        "at once, not at a deadline"
    );
}

#[tokio::test(start_paused = true)]
async fn once_its_body_is_in_a_sign_in_keeps_its_seat_and_is_answered() {
    let front = front();
    let seats = Seats::new(1, 8);
    let seat = seats.take(ip("203.0.113.1"), false).unwrap();
    seat.head_in();
    // Half the body with the head, the rest a second later.
    let sent = body();
    let (first, rest) = sent.split_at(10);
    let (head, mut server, mut client) = sign_in(sent.len(), first).await;
    let whole = Instant::now() + front.limits.deadline;
    let sending = async {
        tokio::time::sleep(Duration::from_secs(1)).await;
        client.write_all(rest.as_bytes()).await.unwrap();
    };
    let signing_in = handle(&front, &head, &mut server, ip("203.0.113.1"), whole, &seat);
    let (answer, ()) = tokio::join!(signing_in, sending);
    assert_eq!(answer.map(|a| a.status()), Some(200));
    // The request is whole: the seat is no longer one to take.
    let newcomer = seats.take_or_evict(ip("203.0.113.2"), false).await;
    assert_eq!(newcomer.err(), Some(Full::Everywhere));
    // A body that came whole with its head never put the seat up at all.
    let (head, mut server, _client) = sign_in(body().len(), &body()).await;
    let signing_in = handle(&front, &head, &mut server, ip("203.0.113.1"), whole, &seat);
    let (answer, newcomer) =
        tokio::join!(signing_in, seats.take_or_evict(ip("203.0.113.2"), false));
    assert_eq!(answer.map(|a| a.status()), Some(200));
    assert_eq!(newcomer.err(), Some(Full::Everywhere));
}

#[tokio::test(start_paused = true)]
async fn a_request_refused_before_its_body_waits_for_none() {
    let front = front();
    let seats = Seats::new(1, 8);
    let seat = seats.take(ip("203.0.113.1"), false).unwrap();
    seat.head_in();
    let whole = Instant::now() + front.limits.deadline;
    let started = Instant::now();
    // No body announced, then one too long: answered at once, the seat never put up.
    for (length, status) in [(MAX_BODY + 1, 413), (0, 400)] {
        let (head, mut server, _client) = sign_in(length, "").await;
        let answer = handle(&front, &head, &mut server, ip("203.0.113.1"), whole, &seat).await;
        assert_eq!(answer.map(|a| a.status()), Some(status));
    }
    assert_eq!(started.elapsed(), Duration::ZERO);
    let newcomer = seats.take_or_evict(ip("203.0.113.2"), false).await;
    assert_eq!(newcomer.err(), Some(Full::Everywhere));
}
