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
//! `pty.ack` and `pty.detach` are not in the lanes: a write that waits must not hold back the
//! acks that let output flow, nor the release of a seat.

use crate::connection::answer;
use crate::hub::{ConnId, Outbox};
use crate::methods::App;
use crate::rpc::Request;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use tokio::task::JoinSet;

/// The methods that run in their stream's lane.
const IN_LANE: [&str; 3] = ["pty.input", "pty.resize", "pty.hold"];

type Map = Arc<Mutex<HashMap<String, UnboundedSender<Request>>>>;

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
    /// (its own task then answers the bad params).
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
            Some(lane) => match lane.send(req) {
                Ok(()) => return None,
                Err(back) => back.0,
            },
            None => req,
        };
        let (lane, queued) = unbounded_channel();
        // The receiver is alive: it is in hand.
        let _ = lane.send(req);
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
    queued: UnboundedReceiver<Request>,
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

fn lock(map: &Map) -> MutexGuard<'_, HashMap<String, UnboundedSender<Request>>> {
    map.lock().unwrap_or_else(|p| p.into_inner())
}
