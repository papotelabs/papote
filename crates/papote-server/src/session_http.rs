//! `POST /papote/session` (the access key in, a session out), `GET /papote/session` (is the
//! bearer session live: `{"expiresIn": seconds}`), `DELETE /papote/session` (sign out) and
//! `DELETE /papote/sessions` (sign out everywhere: every session ends, 204). No
//! cookie is ever set: the browser keeps the session itself and sends it as `token.<session>` on
//! the WebSocket, so a page's worker never inherits a credential.
//!
//! Neither answer carries a CORS header: only the page served from the public origin may call.
//!
//! What counts as a failure for the rate limiter: a wrong key at sign-in, and a wrong session
//! that came as a well-formed `Authorization: Bearer <64 lowercase hex>`. A request with no such
//! header counts for nothing (an `<img>` on any website can send it, and must not be able to
//! lock the person out). A right credential always passes, whatever the limiter says.

use crate::front::Front;
use crate::http::{Head, Response};
use crate::rate_limit::Door;
use crate::seats::Seat;
use crate::sessions::{SESSION_LIFE, looks_like_session};
use serde::Deserialize;
use serde_json::json;
use std::net::IpAddr;
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncReadExt};
use tokio::time::Instant;

/// The path of the session endpoint.
pub const SESSION_PATH: &str = "/papote/session";

/// The path that ends every session (`DELETE` only).
pub const SESSIONS_PATH: &str = "/papote/sessions";

/// Most bytes of the JSON body of a sign-in.
pub const MAX_BODY: usize = 4096;

#[derive(Deserialize)]
struct SignIn {
    key: String,
}

/// Answers a request to [`SESSION_PATH`]. `Host` is already checked. `reader` is the socket,
/// for the body bytes of a sign-in that did not come with its head: they must be in within
/// [`crate::front::Limits::body_deadline`] and by `deadline`, the connection's one deadline
/// before its handshake. Until they are, `seat` may be taken by a newcomer as before the head:
/// `None` then, and the connection closes without an answer.
pub async fn handle<R: AsyncRead + Unpin>(
    front: &Front,
    head: &Head,
    reader: &mut R,
    ip: IpAddr,
    deadline: Instant,
    seat: &Seat,
) -> Option<Response> {
    if let Some(answer) = without_body(front, head, ip) {
        return Some(answer);
    }
    let by = deadline.min(Instant::now() + front.limits.body_deadline);
    let body = match read_body(head, reader, by, seat).await {
        Ok(b) => b,
        Err(refused) => return refused,
    };
    let Ok(sign_in) = serde_json::from_slice::<SignIn>(&body) else {
        return Some(Response::text(400, "send {\"key\": \"...\"}"));
    };
    if !front.gate.token.matches(&sign_in.key) {
        return Some(wrong_credential(front, ip, "wrong access key at sign-in"));
    }
    Some(
        match front.gate.sessions.as_ref().and_then(|s| s.create()) {
            Some(session) => {
                front.limiter.success(ip);
                let body = json!({ "session": session, "expiresIn": SESSION_LIFE.as_secs() });
                Response::json(200, &body)
            }
            None => Response::text(500, "no session could be made"),
        },
    )
}

/// The answer to everything but a sign-in that passed its checks, which nothing more is read
/// for; `None` for that sign-in, whose body is still to read.
fn without_body(front: &Front, head: &Head, ip: IpAddr) -> Option<Response> {
    let Some(public) = front.public_origin.as_ref() else {
        return Some(Response::text(404, "not found"));
    };
    if !matches!(head.method.as_str(), "POST" | "DELETE" | "GET") {
        let allowed = Response::text(
            405,
            "use POST to sign in, GET to check, DELETE to sign out \
             (DELETE /papote/sessions signs out everywhere)",
        );
        return Some(allowed.with("Allow", "GET, POST, DELETE"));
    }

    // Exactly the page's own origin: another site's page, or no page at all, is refused. A GET
    // of the page itself (fetch, same origin) carries no `Origin` (the Fetch spec leaves it out
    // there), and the check sends no cookie and changes nothing: a missing one is let through, a
    // wrong or repeated one is not. The browser sends `Origin` on POST and DELETE.
    let origin = head.single("origin");
    let fine = match (head.method.as_str(), origin) {
        ("GET", Ok(None)) => true,
        (_, origin) => origin == Ok(Some(public.origin().as_str())),
    };
    if !fine {
        return Some(Response::text(403, "bad origin"));
    }
    match head.method.as_str() {
        "DELETE" => return Some(sign_out(front, head, ip)),
        "GET" => return Some(check_session(front, head, ip)),
        _ => {}
    }
    let json_type = head.single("content-type").ok().flatten().is_some_and(|v| {
        let media = v.split(';').next().unwrap_or_default().trim();
        media.eq_ignore_ascii_case("application/json")
    });
    (!json_type).then(|| Response::text(415, "send application/json"))
}

/// The answer to a wrong credential, which is counted: `429` with the wait while the address
/// (or everyone) is blocked, else `401`. The door is read before the failure is counted, so the
/// failure that starts a block is still answered `401`.
fn wrong_credential(front: &Front, ip: IpAddr, what: &'static str) -> Response {
    let door = front.limiter.door(ip);
    front.bad_credential(ip, what);
    refused(door)
}

fn refused(door: Door) -> Response {
    match door.wait() {
        Some(wait) => too_many(wait),
        None => Response::json(401, &json!({ "error": "unauthorized" })),
    }
}

/// The 429 with how long to wait.
pub fn too_many(wait: Duration) -> Response {
    Response::text(429, "too many failed sign-ins: wait before trying again")
        .with("Retry-After", wait.as_secs().max(1).to_string())
}

/// The session in `Authorization: Bearer <session>`: one header of exactly that shape (64
/// lowercase hex), else `None`.
fn bearer(head: &Head) -> Option<&str> {
    head.single("authorization")
        .ok()
        .flatten()
        .and_then(|v| v.strip_prefix("Bearer "))
        .filter(|s| looks_like_session(s))
}

/// `GET`: whether the bearer session is live, and for how long still. No well-formed bearer is a
/// plain `401` that counts for nothing; a wrong one counts as a failed sign-in.
fn check_session(front: &Front, head: &Head, ip: IpAddr) -> Response {
    let Some(session) = bearer(head) else {
        return Response::json(401, &json!({ "error": "unauthorized" }));
    };
    let left = front
        .gate
        .sessions
        .as_ref()
        .and_then(|s| s.time_left(session));
    match left {
        Some(left) => {
            front.limiter.success(ip);
            Response::json(200, &json!({ "expiresIn": left.as_secs() }))
        }
        None => wrong_credential(front, ip, "wrong session at a session check"),
    }
}

/// Answers a request to [`SESSIONS_PATH`]: only `DELETE`, with the `Host` and `Origin` rules of
/// the sign-out of one session. `Host` is already checked.
pub fn handle_all(front: &Front, head: &Head, ip: IpAddr) -> Response {
    let Some(public) = front.public_origin.as_ref() else {
        return Response::text(404, "not found");
    };
    if head.method != "DELETE" {
        return Response::text(405, "use DELETE to sign out everywhere").with("Allow", "DELETE");
    }
    if head.single("origin") != Ok(Some(public.origin().as_str())) {
        return Response::text(403, "bad origin");
    }
    let Some(session) = bearer(head) else {
        return Response::json(401, &json!({ "error": "unauthorized" }));
    };
    let live = front
        .gate
        .sessions
        .as_ref()
        .filter(|s| s.is_live(session))
        .is_some_and(|s| s.end_all() > 0);
    if live {
        front.limiter.success(ip);
        Response::new(204, "text/plain", Vec::new())
    } else {
        // As a sign-out with a session that is gone: no guess at a key, nothing counted.
        refused(front.limiter.door(ip))
    }
}

fn sign_out(front: &Front, head: &Head, ip: IpAddr) -> Response {
    let Some(session) = bearer(head) else {
        return Response::json(401, &json!({ "error": "unauthorized" }));
    };
    if front.gate.sessions.as_ref().is_some_and(|s| s.end(session)) {
        front.limiter.success(ip);
        Response::new(204, "text/plain", Vec::new())
    } else {
        // A session that expired or never was: signing out is no guess at a key, so nothing is
        // counted (the shell signs out with whatever it kept).
        refused(front.limiter.door(ip))
    }
}

/// The body: `Content-Length` required and at most [`MAX_BODY`]; no chunked bodies. It must be
/// in by `by`. The error is the refusal to answer, or `None` when `seat` was taken by a
/// newcomer while the body was awaited (the seats were all taken, and this connection was the
/// oldest still waiting on its peer): nothing is answered then.
async fn read_body<R: AsyncRead + Unpin>(
    head: &Head,
    reader: &mut R,
    by: Instant,
    seat: &Seat,
) -> Result<Vec<u8>, Option<Response>> {
    let refuse = |status, why| Err(Some(Response::text(status, why)));
    let length = match head.single("content-length") {
        Ok(Some(v)) if !v.is_empty() && v.bytes().all(|b| b.is_ascii_digit()) => {
            v.parse::<usize>().ok()
        }
        Ok(None) => return refuse(411, "Content-Length is required"),
        _ => return refuse(400, "bad Content-Length"),
    };
    let Some(length) = length.filter(|n| *n <= MAX_BODY) else {
        return refuse(413, "the body is at most 4 KiB");
    };
    let mut body = head.after_head().to_vec();
    body.truncate(length);
    let rest = length - body.len();
    if rest > 0 {
        let mut more = vec![0u8; rest];
        // Waiting on the peer again: a head costs nothing to send, so a connection that has
        // sent only that keeps its seat no more firmly than one that has sent nothing.
        seat.body_awaited();
        let read = tokio::select! {
            read = tokio::time::timeout_at(by, reader.read_exact(&mut more)) => read,
            () = seat.evicted() => return Err(None),
        };
        seat.head_in();
        if !matches!(read, Ok(Ok(_))) {
            return refuse(408, "the body did not arrive");
        }
        body.extend_from_slice(&more);
    }
    Ok(body)
}

#[cfg(test)]
#[path = "session_http_tests.rs"]
mod tests;
