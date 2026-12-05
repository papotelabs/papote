//! The `pty.*` methods, input half (wiki: Terminal widget, Attaching and Input; Terminal plugin,
//! step 10 of the build order): `pty.input` and `pty.resize` from the stream that holds the
//! session, and `pty.hold` ("Hold here") from any stream of this connection.
//!
//! The rules are the seat's ([`Seat::input`], [`Seat::resize`], [`Seat::hold`]): a viewer's
//! input or size is refused `-32002`, and the person's typing through a seat is recorded as the
//! person's write whatever the share or a take-over. Who answers the program's queries follows
//! the hold inside the seat code; nothing here sets it.
//!
//! [`Seat::input`]: papote_terminal::session::Seat::input
//! [`Seat::resize`]: papote_terminal::session::Seat::resize
//! [`Seat::hold`]: papote_terminal::session::Seat::hold

use crate::hub::ConnId;
use crate::methods::App;
use crate::pty_methods::no_stream;
use crate::pty_rpc::{PTY_INPUT_MAX_BYTES, PtyHoldParams, PtyInputParams, PtyResizeParams};
use crate::rpc::{RpcError, codes, parse_params};
use base64::Engine as _;
use papote_terminal::emulator::TermSize;
use papote_terminal::session::SessionError;
use serde_json::{Value, json};
use std::ops::RangeInclusive;

/// The columns a holder may set: those `terminal.create` allows.
const COLS: RangeInclusive<u16> = 20..=400;
/// The rows a holder may set.
const ROWS: RangeInclusive<u16> = 5..=200;

/// A seat's refusal: `-32002` for what the session's state forbids (a viewer, an ended
/// program), `-32603` for a failure of the terminal itself.
fn refused(e: SessionError) -> RpcError {
    let code = match e {
        SessionError::Seat(_) | SessionError::Ended => codes::CONFLICT,
        _ => codes::INTERNAL,
    };
    RpcError::new(code, e.to_string())
}

/// The bytes of `pty.input`'s base64, at most [`PTY_INPUT_MAX_BYTES`].
fn input_bytes(data: &str) -> Result<Vec<u8>, RpcError> {
    let too_large = || {
        RpcError::new(
            codes::INVALID_PARAMS,
            format!("pty.input carries at most {PTY_INPUT_MAX_BYTES} bytes"),
        )
    };
    // Checked before decoding, so an over-long string is never decoded.
    if data.len() > PTY_INPUT_MAX_BYTES.div_ceil(3) * 4 {
        return Err(too_large());
    }
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(data)
        .map_err(|e| RpcError::new(codes::INVALID_PARAMS, format!("data is not base64: {e}")))?;
    if bytes.len() > PTY_INPUT_MAX_BYTES {
        return Err(too_large());
    }
    Ok(bytes)
}

impl App {
    pub(crate) async fn pty_input(&self, conn: ConnId, params: Value) -> Result<Value, RpcError> {
        let p: PtyInputParams = parse_params(params)?;
        let bytes = input_bytes(&p.data)?;
        let seat = self
            .pty
            .seat(conn, &p.stream)
            .ok_or_else(|| no_stream(&p.stream))?;
        seat.input(&bytes).await.map_err(refused)?;
        Ok(json!({}))
    }

    pub(crate) async fn pty_resize(&self, conn: ConnId, params: Value) -> Result<Value, RpcError> {
        let p: PtyResizeParams = parse_params(params)?;
        if !COLS.contains(&p.cols) || !ROWS.contains(&p.rows) {
            return Err(RpcError::new(
                codes::INVALID_PARAMS,
                format!(
                    "the size must be {} to {} columns and {} to {} rows",
                    COLS.start(),
                    COLS.end(),
                    ROWS.start(),
                    ROWS.end()
                ),
            ));
        }
        let seat = self
            .pty
            .seat(conn, &p.stream)
            .ok_or_else(|| no_stream(&p.stream))?;
        seat.resize(TermSize::new(p.cols, p.rows))
            .await
            .map_err(refused)?;
        Ok(json!({}))
    }

    pub(crate) fn pty_hold(&self, conn: ConnId, params: Value) -> Result<Value, RpcError> {
        let p: PtyHoldParams = parse_params(params)?;
        let seat = self
            .pty
            .seat(conn, &p.stream)
            .ok_or_else(|| no_stream(&p.stream))?;
        seat.hold();
        Ok(json!({}))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn input_is_base64_of_at_most_64_kib() {
        let b64 = |n: usize| base64::engine::general_purpose::STANDARD.encode(vec![b'a'; n]);
        assert_eq!(input_bytes(&b64(3)).ok(), Some(b"aaa".to_vec()));
        assert!(input_bytes(&b64(PTY_INPUT_MAX_BYTES)).is_ok());
        let over = input_bytes(&b64(PTY_INPUT_MAX_BYTES + 1));
        assert_eq!(over.err().map(|e| e.code), Some(codes::INVALID_PARAMS));
        let bad = input_bytes("not base64!");
        assert_eq!(bad.err().map(|e| e.code), Some(codes::INVALID_PARAMS));
    }
}
