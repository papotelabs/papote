//! The pacing of one page's cast: who watches it, which frame each holds, when the browser may
//! draw the next. Pure: it answers what to do ([`CastAction`]); the engine does it.

use super::{CastSettings, Frame, FrameMeta, StreamId};
use std::collections::BTreeMap;
use std::sync::Arc;

/// What the engine does after a step of the [`Pacer`], in order.
#[derive(Debug, Clone, PartialEq)]
pub enum CastAction {
    /// Start the browser's cast of the page with these settings (`Page.startScreencast`); when
    /// one runs, it is replaced by one with the new settings.
    Start(CastSettings),
    /// Stop the browser's cast (`Page.stopScreencast`): nobody watches.
    Stop,
    /// Acknowledge to the browser the frame it sent with this cast session
    /// (`Page.screencastFrameAck`), so it draws the next.
    AckBrowser(i64),
    /// Hand this frame to this viewer.
    Send(StreamId, Frame),
    /// Tell this viewer the page opened (`true`) or closed.
    Live(StreamId, bool),
}

#[derive(Debug)]
struct Viewer {
    settings: CastSettings,
    /// The frame sent and not acknowledged yet: the viewer takes no other meanwhile.
    outstanding: Option<u64>,
    /// The last frame sent to it: a frame it already has is never sent again.
    seen: u64,
}

/// One page's cast: its viewers and the browser's frames between them.
///
/// The browser draws a frame only when the page changes, and its next only once the last is
/// acknowledged. A viewer takes a frame only when it holds none unacknowledged. A frame is
/// acknowledged to the browser as soon as one viewer takes it; one no viewer can take yet is
/// kept as the latest, its browser acknowledgement held until a viewer is free, and then sent to
/// that viewer: a page that stops changing still ends on its last picture for every viewer.
#[derive(Debug, Default)]
pub struct Pacer {
    viewers: BTreeMap<StreamId, Viewer>,
    /// Whether the owner has a page the browser can cast.
    live: bool,
    /// The settings the browser casts with now; `None` while it does not cast.
    casting: Option<CastSettings>,
    latest: Option<Frame>,
    /// The browser's frames no viewer could take yet: their acknowledgements wait for one. The
    /// browser may send a second frame before the first is acknowledged, so there may be two.
    held: Vec<i64>,
    numbered: u64,
}

impl Pacer {
    /// Whether anyone watches.
    pub fn watched(&self) -> bool {
        !self.viewers.is_empty()
    }

    /// Whether the owner has a page open.
    pub fn live(&self) -> bool {
        self.live
    }

    /// Whether `stream` watches this page.
    pub fn has(&self, stream: StreamId) -> bool {
        self.viewers.contains_key(&stream)
    }

    /// A viewer starts watching: it gets the latest frame at once, and the cast starts or grows
    /// to its settings.
    pub fn join(&mut self, stream: StreamId, settings: CastSettings) -> Vec<CastAction> {
        self.viewers.insert(
            stream,
            Viewer {
                settings,
                outstanding: None,
                seen: 0,
            },
        );
        let mut actions = Vec::new();
        self.offer_latest(stream, &mut actions);
        self.recast(&mut actions);
        actions
    }

    /// A viewer stops: the cast shrinks to the others' settings, or stops with the last one.
    pub fn leave(&mut self, stream: StreamId) -> Vec<CastAction> {
        let mut actions = Vec::new();
        if self.viewers.remove(&stream).is_none() {
            return actions;
        }
        self.recast(&mut actions);
        self.release(&mut actions);
        actions
    }

    /// The owner's page opened (or a new one replaced it): the cast starts on it when watched.
    pub fn attached(&mut self) -> Vec<CastAction> {
        self.reset();
        self.live = true;
        let mut actions: Vec<_> = self
            .viewers
            .keys()
            .map(|&s| CastAction::Live(s, true))
            .collect();
        self.recast(&mut actions);
        actions
    }

    /// The owner's page closed: no cast until another opens. Each viewer is told, and its
    /// unacknowledged frame forgotten.
    pub fn detached(&mut self) -> Vec<CastAction> {
        let was = self.live;
        self.reset();
        self.live = false;
        if !was {
            return Vec::new();
        }
        self.viewers
            .keys()
            .map(|&s| CastAction::Live(s, false))
            .collect()
    }

    /// The browser sent a frame, under its cast session `session`.
    pub fn frame(&mut self, session: i64, data: Arc<str>, meta: FrameMeta) -> Vec<CastAction> {
        if self.casting.is_none() {
            // A frame of a cast just stopped: acknowledged, so a restart does not wait on it.
            return vec![CastAction::AckBrowser(session)];
        }
        self.numbered += 1;
        let frame = Frame {
            number: self.numbered,
            data,
            meta,
        };
        self.latest = Some(frame);
        self.held.push(session);
        let mut actions = Vec::new();
        let free: Vec<StreamId> = self
            .viewers
            .iter()
            .filter(|(_, v)| v.outstanding.is_none())
            .map(|(&s, _)| s)
            .collect();
        for stream in free {
            self.offer_latest(stream, &mut actions);
        }
        actions
    }

    /// The viewer of `stream` drew frame `number`: it is free for the next, and gets the latest
    /// at once when newer than what it has. `None` when `stream` does not watch this page.
    pub fn ack(&mut self, stream: StreamId, number: u64) -> Option<Vec<CastAction>> {
        let viewer = self.viewers.get_mut(&stream)?;
        let mut actions = Vec::new();
        if viewer.outstanding != Some(number) {
            return Some(actions);
        }
        viewer.outstanding = None;
        self.offer_latest(stream, &mut actions);
        self.release(&mut actions);
        Some(actions)
    }

    /// Sends the latest frame to `stream` when it is free and has not seen it; a frame taken
    /// releases the browser's held acknowledgement.
    fn offer_latest(&mut self, stream: StreamId, actions: &mut Vec<CastAction>) {
        let (Some(frame), Some(viewer)) = (self.latest.as_ref(), self.viewers.get_mut(&stream))
        else {
            return;
        };
        if viewer.outstanding.is_some() || viewer.seen >= frame.number {
            return;
        }
        viewer.outstanding = Some(frame.number);
        viewer.seen = frame.number;
        actions.push(CastAction::Send(stream, frame.clone()));
        self.ack_held(actions);
    }

    /// Acknowledges the held frames when a viewer is free to take the next.
    fn release(&mut self, actions: &mut Vec<CastAction>) {
        if self.viewers.values().any(|v| v.outstanding.is_none()) {
            self.ack_held(actions);
        }
    }

    fn ack_held(&mut self, actions: &mut Vec<CastAction>) {
        actions.extend(self.held.drain(..).map(CastAction::AckBrowser));
    }

    /// Starts, changes or stops the browser's cast to match the viewers.
    fn recast(&mut self, actions: &mut Vec<CastAction>) {
        let wanted = if self.live {
            self.viewers
                .values()
                .map(|v| v.settings)
                .reduce(CastSettings::widest)
        } else {
            None
        };
        if wanted == self.casting {
            return;
        }
        match wanted {
            Some(settings) => {
                // Whatever the old cast still waits on is acknowledged first, so the new one
                // never starts behind it.
                self.ack_held(actions);
                actions.push(CastAction::Start(settings));
            }
            None => {
                self.held.clear();
                self.latest = None;
                actions.push(CastAction::Stop);
            }
        }
        self.casting = wanted;
    }

    fn reset(&mut self) {
        self.casting = None;
        self.latest = None;
        self.held.clear();
        for viewer in self.viewers.values_mut() {
            viewer.outstanding = None;
        }
    }
}
