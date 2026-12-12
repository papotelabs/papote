//! The lanes of a connection's terminal streams: `pty.input`, `pty.resize` and `pty.hold` of
//! one stream run in the order sent, so two quick keystrokes never swap and a resize never
//! overtakes the input typed before it (wiki: Terminal widget, Attaching).
//!
//! One lane **per stream**, not per connection: a program that stops reading its input keeps
//! its own stream's writes waiting, and the other terminals of the window still type. A lane
//! lives only while its stream has requests queued or running: its task removes it once it
//! finds nothing more under the map's lock, which every send takes too, so no request is left
//! in a lane that is ending, and ids a client makes up leave nothing behind.
//!
//! A lane holds at most [`MAX_LANE_QUEUED`] requests waiting: past it a request is answered
//! `-32003` (busy) at once, so a client cannot queue without end behind a program that stopped
//! reading, nor hold back the connection's other streams by waiting for room.
//!
//! `pty.ack` and `pty.detach` are not in the lanes: a write that waits must not hold back the
//! acks that let output flow, nor the release of a seat.

use crate::connection::answer;
use crate::hub::{ConnId, Outbox};
use crate::methods::App;
use crate::rpc::{Request, RpcError, codes, response};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};
use tokio::sync::mpsc::error::TrySendError;
use tokio::sync::mpsc::{Receiver, Sender, channel};
use tokio::task::JoinSet;

/// The methods that run in their stream's lane.
const IN_LANE: [&str; 3] = ["pty.input", "pty.resize", "pty.hold"];

/// Most requests one stream's lane holds waiting; the widget sends one at a time, so only a
/// client that does not wait for its answers reaches it.
pub(crate) const MAX_LANE_QUEUED: usize = 64;

type Map = Arc<Mutex<HashMap<String, Sender<Request>>>>;

/// One connection's stream lanes.
pub(crate) struct StreamLanes {
    lanes: Map,
    app: Arc<App>,
    conn: ConnId,
    outbox: Outbox,
}

impl StreamLanes {
    pub(crate) fn new(app: &Arc<App>, conn: ConnId, outbox: &Outbox) -> Self {
        Self {
            lanes: Map::default(),
            app: Arc::clone(app),
            conn,
            outbox: outbox.clone(),
        }
    }

    /// Queues `req` in its stream's lane, starting the lane in `requests` when it has none.
    /// Gives `req` back when it runs in no lane: another method, or no `stream` to order by
    /// (its own task then answers the bad params). A lane already full answers `req` busy.
    pub(crate) fn send(&self, requests: &mut JoinSet<()>, req: Request) -> Option<Request> {
        if !IN_LANE.contains(&req.method.as_str()) {
            return Some(req);
        }
        let Some(stream) = req.params.get("stream").and_then(|s| s.as_str()) else {
            return Some(req);
        };
        let stream = stream.to_owned();
        let mut lanes = lock(&self.lanes);
        // A lane in the map is running: its task removes it, under this lock, before it ends.
        let req = match lanes.get(&stream) {
            Some(lane) => match lane.try_send(req) {
                Ok(()) => return None,
                Err(TrySendError::Full(req)) => {
                    let busy = format!(
                        "this terminal has {MAX_LANE_QUEUED} requests waiting: send the next once one is answered"
                    );
                    let busy = RpcError::new(codes::BUSY, busy);
                    let _ = self.outbox.send(response(&req.id, Err(busy)));
                    return None;
                }
                Err(TrySendError::Closed(req)) => req,
            },
            None => req,
        };
        let (lane, queued) = channel(MAX_LANE_QUEUED);
        // The receiver is alive, in hand, and the lane empty.
        let _ = lane.try_send(req);
        lanes.insert(stream.clone(), lane);
        let run = Lane {
            map: Arc::clone(&self.lanes),
            stream,
            queued,
            app: Arc::clone(&self.app),
            conn: self.conn,
            outbox: self.outbox.clone(),
        };
        requests.spawn(run.run());
        None
    }
}

/// One stream's lane: answers its requests one after another, then leaves the map.
struct Lane {
    map: Map,
    stream: String,
    queued: Receiver<Request>,
    app: Arc<App>,
    conn: ConnId,
    outbox: Outbox,
}

impl Lane {
    async fn run(mut self) {
        loop {
            let next = {
                let mut lanes = lock(&self.map);
                match self.queued.try_recv() {
                    Ok(req) => req,
                    Err(_) => {
                        lanes.remove(&self.stream);
                        return;
                    }
                }
            };
            answer(&self.app, self.conn, &self.outbox, &next).await;
        }
    }
}

fn lock(map: &Map) -> MutexGuard<'_, HashMap<String, Sender<Request>>> {
    map.lock().unwrap_or_else(|p| p.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::provider_admin::ProviderAdmin;
    use crate::system::{SystemClock, UlidIds};
    use papote_core::engine::{DEFAULT_SYSTEM_PROMPT, EngineConfig};
    use papote_core::fakes::ScriptedProvider;
    use papote_core::providers::Providers;
    use papote_store_sqlite::SqliteStore;
    use serde_json::{Value, json};

    async fn app() -> Arc<App> {
        let store = Arc::new(SqliteStore::open_in_memory().expect("store"));
        let provider = Providers::new(Arc::new(ScriptedProvider::default()), "test-model");
        let providers = ProviderAdmin::fixed(provider, Arc::new(SystemClock))
            .await
            .expect("providers");
        crate::app(
            crate::Stores::sqlite(store),
            Arc::new(providers),
            Arc::new(SystemClock),
            Arc::new(UlidIds::default()),
            EngineConfig {
                system_prompt: DEFAULT_SYSTEM_PROMPT.into(),
                max_tokens: 256,
            },
            papote_plugin_host::Catalog::default(),
            None,
        )
    }

    fn input(id: usize) -> Request {
        Request {
            jsonrpc: "2.0".into(),
            id: json!(id),
            method: "pty.input".into(),
            params: json!({ "stream": "pty_1", "data": "YQ==" }),
        }
    }

    // One thread, never yielded to: the lane's task cannot take a request while they are sent.
    #[tokio::test(flavor = "current_thread")]
    async fn a_full_lane_answers_busy_at_once_rather_than_queue() {
        let app = app().await;
        let (outbox, mut sent) = Outbox::new(16);
        let lanes = StreamLanes::new(&app, 1, &outbox);
        let mut requests = JoinSet::new();
        for id in 0..=MAX_LANE_QUEUED {
            assert!(lanes.send(&mut requests, input(id)).is_none());
        }
        let busy: Value = serde_json::from_str(&sent.try_recv().expect("an answer")).expect("json");
        assert_eq!(busy["id"], MAX_LANE_QUEUED, "{busy}");
        assert_eq!(busy["error"]["code"], codes::BUSY, "{busy}");
        assert!(sent.try_recv().is_err(), "only the one past the bound");
    }
}
