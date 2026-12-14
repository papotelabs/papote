//! [`Get::send`] and [`Post::send`]: the request through `wasi:http`'s outgoing handler, in the
//! component only.

use super::{
    Get, Parts, Post, Response, duration_words, is_redirect, next_hop, phase_wait, split,
    total_left, with_length,
};
use std::time::{Duration, Instant};
use wasip2::clocks::monotonic_clock;
use wasip2::http::outgoing_handler;
use wasip2::http::types::{
    ErrorCode, Fields, IncomingResponse, Method, OutgoingBody, OutgoingRequest, RequestOptions,
    Scheme,
};
use wasip2::io::poll::{self, Pollable};
use wasip2::io::streams::StreamError;

/// The most bytes `blocking-write-and-flush` takes in one call (`wasi:io/streams`).
const WRITE_CHUNK: usize = 4096;

impl Get {
    /// Sends the GET and reads the whole answer, following redirects as allowed. `Err` says
    /// why in words: the runner's refusal as it wrote it, a timeout, a name that did not
    /// resolve, an answer larger than [`Get::max_bytes`].
    pub fn send(&self) -> Result<Response, String> {
        let parts = &self.parts;
        let mut url = parts.url.clone();
        let mut headers = parts.headers.clone();
        let mut hops = self.redirects;
        let started = Instant::now();
        loop {
            let response = parts.exchange(&Method::Get, &url, &headers, None, started)?;
            let status = response.status();
            let answer_headers = response.headers().entries();
            let location = answer_headers
                .iter()
                .find(|(n, _)| n.eq_ignore_ascii_case("location"))
                .and_then(|(_, v)| String::from_utf8(v.clone()).ok());
            match location {
                Some(location) if hops > 0 && is_redirect(status) => {
                    drop(response);
                    (url, headers) = next_hop(&url, &location, &headers)?;
                    hops -= 1;
                }
                _ => {
                    let body = parts.read(response, started)?;
                    return Ok(Response {
                        status,
                        headers: answer_headers,
                        body,
                    });
                }
            }
        }
    }
}

impl Post {
    /// Sends the POST with its body and reads the whole answer; a 3xx is the answer, never
    /// followed. `Err` says why in words, as [`Get::send`] does. An answer with an error status
    /// (a 401, a 422) is `Ok`: read [`Response::status`].
    pub fn send(&self) -> Result<Response, String> {
        let parts = &self.parts;
        let started = Instant::now();
        let headers = with_length(&parts.headers, self.body.len());
        let body = Some(self.body.as_slice());
        let response = parts.exchange(&Method::Post, &parts.url, &headers, body, started)?;
        let status = response.status();
        let headers = response.headers().entries();
        let body = parts.read(response, started)?;
        Ok(Response {
            status,
            headers,
            body,
        })
    }
}

/// Waits for `ready` no longer than `wait`; whether it became ready by then.
fn ready_within(ready: &Pollable, wait: Duration) -> bool {
    let ns = u64::try_from(wait.as_nanos()).unwrap_or(u64::MAX);
    let timer = monotonic_clock::subscribe_duration(ns);
    poll::poll(&[ready, &timer]);
    ready.ready()
}

/// Writes `bytes` as a request's body and ends it. Called once the request is handed over, so
/// a body larger than the host's buffer is read as it is written; each write waits no longer
/// than the runner lets the request connect and be answered. A failed write is not an error
/// here: the body's reader is gone (the runner refused the request, or the server answered
/// without reading it), and the response's future says which.
fn write_body(body: OutgoingBody, bytes: &[u8]) {
    let written = match body.write() {
        Ok(stream) => bytes
            .chunks(WRITE_CHUNK)
            .all(|chunk| stream.blocking_write_and_flush(chunk).is_ok()),
        Err(()) => false,
    };
    // The stream is dropped by now, as ending the body requires. Left unended, the host aborts
    // the request rather than send a short body.
    if written {
        let _ = OutgoingBody::finish(body, None);
    }
}

impl Parts {
    /// One request, with `body` when it has one, up to the response's head.
    fn exchange(
        &self,
        method: &Method,
        url: &str,
        headers: &[(String, Vec<u8>)],
        body: Option<&[u8]>,
        started: Instant,
    ) -> Result<IncomingResponse, String> {
        let (https, authority, path) = split(url)?;
        // A request's target starts with `/`, even when the address had only a query.
        let path = if path.starts_with('?') {
            format!("/{path}")
        } else {
            path.to_owned()
        };
        let fields = Fields::new();
        for (name, value) in headers {
            fields
                .append(name, value)
                .map_err(|e| format!("the header {name} was refused ({e:?})"))?;
        }
        let request = OutgoingRequest::new(fields);
        let scheme = if https { Scheme::Https } else { Scheme::Http };
        let built = request.set_scheme(Some(&scheme)).is_ok()
            && request.set_authority(Some(authority)).is_ok()
            && request.set_path_with_query(Some(&path)).is_ok()
            && request.set_method(method).is_ok();
        if !built {
            return Err("could not build the request".into());
        }
        // Taken before the request is handed over, written after.
        let outgoing = match body {
            Some(bytes) => Some((request.body().map_err(|()| "no request body")?, bytes)),
            None => None,
        };
        let wait = self.wait(started)?;
        let ns = u64::try_from(wait.as_nanos()).unwrap_or(u64::MAX);
        let options = RequestOptions::new();
        // Each is refused only by a host that does not take it; the runner bounds a request anyway.
        let _ = options.set_connect_timeout(Some(ns));
        let _ = options.set_first_byte_timeout(Some(ns));
        let _ = options.set_between_bytes_timeout(Some(ns));
        let said = |e| self.said(e, authority);
        let future = outgoing_handler::handle(request, Some(options)).map_err(said)?;
        if let Some((outgoing, bytes)) = outgoing {
            write_body(outgoing, bytes);
        }
        // Connecting and the first byte are each bounded by the runner; with a total budget, the
        // head is awaited no longer than what is left of it. The request is dropped, so aborted,
        // when the budget runs out first.
        let ready = future.subscribe();
        match self.total {
            Some(total) => {
                let left = total_left(total, started.elapsed()).ok_or_else(|| self.late())?;
                if !ready_within(&ready, left) {
                    return Err(self.late());
                }
            }
            None => ready.block(),
        }
        drop(ready);
        future
            .get()
            .ok_or("no answer")?
            .map_err(|()| "the answer was taken twice")?
            .map_err(said)
    }

    /// How long the next phase may wait, or the error when the total budget is spent.
    fn wait(&self, started: Instant) -> Result<Duration, String> {
        phase_wait(self.timeout, self.total, started.elapsed()).ok_or_else(|| self.late())
    }

    /// The words of a timeout: the total budget when there is one, else the phase's.
    fn late(&self) -> String {
        match self.total {
            Some(total) => format!("it did not finish within {}", duration_words(total)),
            None => format!("it did not answer within {}", duration_words(self.timeout)),
        }
    }

    /// The whole body, refused past `max_bytes`, and past the total budget when set.
    fn read(&self, response: IncomingResponse, started: Instant) -> Result<Vec<u8>, String> {
        let max = self.max_bytes;
        let body = response.consume().map_err(|()| "no body")?;
        let stream = body.stream().map_err(|()| "no body stream")?;
        let mut bytes = Vec::new();
        loop {
            if self.total.is_some() {
                // Wait for data no longer than what is left, so a slow body cannot overrun it.
                let wait = self.wait(started)?;
                if !ready_within(&stream.subscribe(), wait) {
                    return Err(self.late());
                }
            }
            match stream.blocking_read(64 * 1024) {
                Ok(chunk) => bytes.extend(chunk),
                Err(StreamError::Closed) => break,
                Err(e) => return Err(format!("the answer broke off ({e:?})")),
            }
            if bytes.len() > max {
                return Err(if max >= 1024 {
                    format!("the answer is larger than {} KiB", max / 1024)
                } else {
                    format!("the answer is larger than {max} bytes")
                });
            }
        }
        Ok(bytes)
    }

    /// The host's error in words: the runner's refusal as it wrote it.
    fn said(&self, e: ErrorCode, authority: &str) -> String {
        match e {
            ErrorCode::InternalError(Some(text)) => text,
            ErrorCode::DnsError(_) | ErrorCode::DestinationNotFound => {
                let host = match authority.rsplit_once(':') {
                    Some((host, port)) if port.bytes().all(|b| b.is_ascii_digit()) => host,
                    _ => authority,
                };
                format!("the name {host} did not resolve")
            }
            ErrorCode::ConnectionRefused => "the connection was refused".into(),
            ErrorCode::ConnectionTimeout
            | ErrorCode::ConnectionReadTimeout
            | ErrorCode::HttpResponseTimeout => self.late(),
            other => format!("{other:?}"),
        }
    }
}
