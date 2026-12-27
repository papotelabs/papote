//! `status.read { fresh? }`: a status page read over `wasi:http`, answering `{ status, readAt }`.
//! An answer read less than a minute ago is shared between the views, unless `fresh`.

use crate::Web;
use papote_plugin_sdk::{Args, RpcError};
use serde_json::{Value, json};

/// How long a read of the status page is shared between the views, in milliseconds.
pub const SHARE_MS: u64 = 60_000;

/// Where a plugin's status is read and how its answer is turned into what the views draw.
pub struct StatusPage {
    url: &'static str,
    host: &'static str,
    max_body: usize,
    parse: fn(&[u8]) -> Result<Value, String>,
}

impl StatusPage {
    /// The page at `url` on `host` (named in the error of a refused read), at most `max_body`
    /// bytes of it read, turned into the views' status by `parse`.
    pub const fn new(
        url: &'static str,
        host: &'static str,
        max_body: usize,
        parse: fn(&[u8]) -> Result<Value, String>,
    ) -> Self {
        StatusPage {
            url,
            host,
            max_body,
            parse,
        }
    }

    fn fetch(&self, web: &mut dyn Web) -> Result<Value, String> {
        let (code, body) = web.get(self.url, self.max_body)?;
        if code != 200 {
            return Err(format!("{} answered HTTP {code}", self.host));
        }
        (self.parse)(&body)
    }
}

/// The last status read and when it was read.
#[derive(Default)]
pub struct StatusCache {
    shared: Option<(u64, Value)>,
}

impl StatusCache {
    /// `status.read { fresh? }` of `page`. Params that are not `{ fresh?: bool }` read nothing.
    pub fn read(
        &mut self,
        params: &Value,
        web: &mut dyn Web,
        page: &StatusPage,
    ) -> Result<Value, RpcError> {
        let args = Args::new(params);
        args.only(&["fresh"]).map_err(RpcError::invalid_params)?;
        let fresh = args.flag("fresh").map_err(RpcError::invalid_params)?;
        let now = web.now_ms();
        if !fresh
            && let Some((at, status)) = &self.shared
            && now.saturating_sub(*at) < SHARE_MS
        {
            return Ok(json!({ "status": status, "readAt": at }));
        }
        let status = page.fetch(web)?;
        self.shared = Some((now, status.clone()));
        Ok(json!({ "status": status, "readAt": now }))
    }
}
