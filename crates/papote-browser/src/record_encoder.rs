//! A recording's encoder: a hidden page of the engine's own, made for one recording, that turns
//! the screencast's JPEG frames into WebM with the browser's own `MediaRecorder`, so no codec
//! is linked into Papote.
//!
//! The page is a throwaway target like `browser.check`'s ([`crate::check`]): in no owner's slot,
//! so never listed in `browser.pages`, never swept, never shown by a stream, and never an
//! agent's: it loads `about:blank` and runs only the script below, so nothing a site says
//! reaches it. Each frame is drawn into a `<canvas>` whose `captureStream(0)` feeds a
//! `MediaRecorder` (VP8: the cheapest of the codecs to encode live) that cuts a chunk each
//! second; the film pulls the chunks and appends them to the file, so what is held is a second
//! of video, and a crash loses at most that. One pull answers [`TAKE_MAX`] bytes at most, the
//! rest waiting for the next, so no answer nears what a message may carry, however much the page
//! holds (the end of a film drains it in as many answers as it takes).
//!
//! The page is a window of its own, as every page of the engine is, so the browser does not
//! hide it and throttle its timers.

use crate::client::{CALL_TIMEOUT, CdpClient};
use crate::record::{Encoder, TAKE_MAX, Taken};
use async_trait::async_trait;
use base64::Engine as _;
use serde_json::{Value, json};

/// The longest side of the video, in pixels: a larger frame is scaled down to it.
const MAX_SIDE: u32 = 1280;
/// The video's bit rate, in bits a second: sharp text at a page's pace of change.
const BITS_PER_SECOND: u32 = 1_500_000;
/// The milliseconds of video the `MediaRecorder` cuts a chunk at.
const SLICE_MS: u32 = 1000;

/// The encoder page's script: `window.__film`, which draws a frame, draws the last again, gives
/// the chunks cut so far as base64, `max` bytes at most and whether more waits (`take`), and
/// ends the recording, its last chunk left for `take` (`finish`). `blobs` holds what was cut and
/// not taken.
/// The canvas is made at the first frame, at its size within [`MAX_SIDE`]; a later frame of
/// another size is fitted in it, so the video keeps one size.
fn script() -> String {
    format!(
        r#"(() => {{
  let canvas, ctx, track, rec, last = null, ended = null;
  const blobs = [];
  const types = ['video/webm;codecs=vp8', 'video/webm;codecs=vp9', 'video/webm'];
  const encoded = blob => new Promise((resolve, reject) => {{
    const reader = new FileReader();
    reader.onload = () => {{ const s = String(reader.result); resolve(s.slice(s.indexOf(',') + 1)); }};
    reader.onerror = () => reject(reader.error);
    reader.readAsDataURL(blob);
  }});
  const even = n => Math.max(2, Math.round(n / 2) * 2);
  const paint = () => {{
    const scale = Math.min(canvas.width / last.width, canvas.height / last.height);
    const w = last.width * scale, h = last.height * scale;
    ctx.fillStyle = '#fff';
    ctx.fillRect(0, 0, canvas.width, canvas.height);
    ctx.drawImage(last, (canvas.width - w) / 2, (canvas.height - h) / 2, w, h);
    track.requestFrame();
  }};
  window.__film = {{
    blobs,
    async draw(data) {{
      const blob = await (await fetch('data:image/jpeg;base64,' + data)).blob();
      const bitmap = await createImageBitmap(blob);
      if (!canvas) {{
        const scale = Math.min(1, {MAX_SIDE} / Math.max(bitmap.width, bitmap.height));
        canvas = document.createElement('canvas');
        canvas.width = even(bitmap.width * scale);
        canvas.height = even(bitmap.height * scale);
        ctx = canvas.getContext('2d', {{ alpha: false }});
        const stream = canvas.captureStream(0);
        track = stream.getVideoTracks()[0];
        const mimeType = types.find(t => MediaRecorder.isTypeSupported(t));
        rec = new MediaRecorder(stream, {{ mimeType, videoBitsPerSecond: {BITS_PER_SECOND} }});
        rec.ondataavailable = e => {{ if (e.data && e.data.size) blobs.push(e.data); }};
        ended = new Promise(resolve => {{ rec.onstop = resolve; }});
        rec.start({SLICE_MS});
      }}
      if (last) last.close();
      last = bitmap;
      paint();
    }},
    repeat() {{ if (last) paint(); }},
    async take(max) {{
      const parts = [];
      let size = 0;
      while (blobs.length && size < max) {{
        const blob = blobs.shift(), room = max - size;
        if (blob.size > room) {{ blobs.unshift(blob.slice(room)); parts.push(blob.slice(0, room)); }}
        else parts.push(blob);
        size += Math.min(blob.size, room);
      }}
      return {{ data: parts.length ? await encoded(new Blob(parts)) : '', more: blobs.length > 0 }};
    }},
    async finish() {{
      if (rec && rec.state !== 'inactive') {{ rec.stop(); await ended; }}
      return 'ended';
    }},
  }};
  return 'ready';
}})()"#
    )
}

/// The encoder page of one recording.
pub(crate) struct PageEncoder {
    client: CdpClient,
    session: String,
    /// The page's target, until it is closed.
    target: Option<String>,
}

impl PageEncoder {
    /// Makes the hidden page in the engine of `client` and loads the script in it.
    pub(crate) async fn create(client: &CdpClient) -> Result<Self, String> {
        let call = |method: &'static str, params: Value| async move {
            client
                .call(None, method, params, CALL_TIMEOUT)
                .await
                .map_err(|e| e.to_string())
        };
        let created = call(
            "Target.createTarget",
            json!({ "url": "about:blank", "newWindow": true }),
        )
        .await?;
        let target = text(&created, "targetId")?;
        let mut encoder = Self {
            client: client.clone(),
            session: String::new(),
            target: Some(target.clone()),
        };
        // Dropped on a failure from here on, the page closes with it.
        let attached = call(
            "Target.attachToTarget",
            json!({ "targetId": target, "flatten": true }),
        )
        .await?;
        encoder.session = text(&attached, "sessionId")?;
        encoder.eval(script()).await?;
        Ok(encoder)
    }

    /// Runs `expression` in the page, waiting for the promise it gives; its value.
    async fn eval(&self, expression: String) -> Result<Value, String> {
        let answer = self
            .client
            .call(
                Some(&self.session),
                "Runtime.evaluate",
                json!({ "expression": expression, "awaitPromise": true, "returnByValue": true }),
                CALL_TIMEOUT,
            )
            .await
            .map_err(|e| e.to_string())?;
        if let Some(thrown) = answer.get("exceptionDetails") {
            let why = thrown
                .pointer("/exception/description")
                .or_else(|| thrown.get("text"))
                .and_then(Value::as_str)
                .unwrap_or("an error");
            return Err(format!("the encoder page failed: {why}"));
        }
        Ok(answer
            .pointer("/result/value")
            .cloned()
            .unwrap_or(Value::Null))
    }

    /// The chunks the page answers with as base64, decoded.
    fn chunks(value: &Value) -> Result<Vec<u8>, String> {
        let data = value.as_str().unwrap_or_default();
        base64::engine::general_purpose::STANDARD
            .decode(data)
            .map_err(|e| format!("the encoder page answered a bad chunk: {e}"))
    }
}

#[async_trait]
impl Encoder for PageEncoder {
    async fn draw(&mut self, jpeg_base64: &str) -> Result<(), String> {
        // Base64 holds no quote, backslash or line end: it sits in a string literal as it is.
        self.eval(format!("window.__film.draw('{jpeg_base64}')"))
            .await
            .map(|_| ())
    }

    async fn repeat(&mut self) -> Result<(), String> {
        self.eval("window.__film.repeat()".into()).await.map(|_| ())
    }

    async fn take(&mut self) -> Result<Taken, String> {
        let value = self.eval(format!("window.__film.take({TAKE_MAX})")).await?;
        Ok(Taken {
            bytes: Self::chunks(value.get("data").unwrap_or(&Value::Null))?,
            more: value.get("more").and_then(Value::as_bool).unwrap_or(false),
        })
    }

    async fn finish(&mut self) -> Result<(), String> {
        self.eval("window.__film.finish()".into()).await.map(|_| ())
    }

    async fn close(&mut self) {
        if let Some(target) = self.target.take() {
            close_target(&self.client, target).await;
        }
    }
}

impl Drop for PageEncoder {
    fn drop(&mut self) {
        let Some(target) = self.target.take() else {
            return;
        };
        // Dropped without a runtime (a test's end): the engine goes with it.
        if let Ok(runtime) = tokio::runtime::Handle::try_current() {
            let client = self.client.clone();
            runtime.spawn(async move { close_target(&client, target).await });
        }
    }
}

async fn close_target(client: &CdpClient, target: String) {
    // A target already gone is closed.
    let params = json!({ "targetId": target });
    let _ = client
        .call(None, "Target.closeTarget", params, CALL_TIMEOUT)
        .await;
}

fn text(value: &Value, key: &str) -> Result<String, String> {
    value
        .get(key)
        .and_then(Value::as_str)
        .map(str::to_owned)
        .ok_or_else(|| format!("the browser's answer has no {key}"))
}

#[cfg(test)]
#[path = "record_encoder_tests.rs"]
mod tests;
