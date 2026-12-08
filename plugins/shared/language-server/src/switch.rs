//! Stopping the running server from outside its session. The common crate's `Backend` owns the
//! session and has no stop; the plugin owns the host, so the host it gives the backend
//! ([`Switched`]) keeps a hold on the server it spawned, and the plugin's [`Switch`] kills it.
//! The session then reads the end of the server's output, marks itself ended, and the next call
//! starts a new server.

use std::cell::RefCell;
use std::rc::Rc;

use papote_plugin_common::host::{Host, Pipe};
use papote_plugin_sdk::programs::{Request, RunError, RunOutput};

/// A spawned server's pipes, and whether the plugin stopped it.
struct Held {
    pipe: Box<dyn Pipe>,
    stopped: bool,
}

type Latest = Rc<RefCell<Option<Rc<RefCell<Held>>>>>;

/// The plugin's hold on the server its host spawned last.
pub struct Switch(Latest);

impl Switch {
    /// Kills the server spawned last, if any; `true` when there was one to kill.
    pub fn stop(&self) -> bool {
        let Some(held) = self.0.borrow_mut().take() else { return false };
        let mut held = held.borrow_mut();
        held.pipe.kill();
        held.stopped = true;
        true
    }
}

/// `inner`, keeping a hold on each program it spawns.
pub struct Switched {
    inner: Box<dyn Host>,
    latest: Latest,
}

/// The host `inner` with a [`Switch`] on what it spawns.
pub fn switched(inner: Box<dyn Host>) -> (Switched, Switch) {
    let latest = Latest::default();
    (Switched { inner, latest: Rc::clone(&latest) }, Switch(latest))
}

impl Host for Switched {
    fn run(&mut self, request: &Request) -> Result<RunOutput, RunError> {
        self.inner.run(request)
    }

    fn spawn(&mut self, request: &Request) -> Result<Box<dyn Pipe>, RunError> {
        let held = Rc::new(RefCell::new(Held { pipe: self.inner.spawn(request)?, stopped: false }));
        *self.latest.borrow_mut() = Some(Rc::clone(&held));
        Ok(Box::new(HeldPipe(held)))
    }

    fn read(&self, path: &str) -> Result<String, String> {
        self.inner.read(path)
    }

    fn exists(&self, path: &str) -> bool {
        self.inner.exists(path)
    }

    fn env(&self, name: &str) -> Option<String> {
        self.inner.env(name)
    }

    fn project_file(&self) -> Option<String> {
        self.inner.project_file()
    }
}

/// A spawned server's pipes, as the session sees them: closed once stopped.
struct HeldPipe(Rc<RefCell<Held>>);

impl Pipe for HeldPipe {
    fn write(&mut self, bytes: &[u8]) -> Result<(), String> {
        let mut held = self.0.borrow_mut();
        if held.stopped {
            return Err("stopped by the plugin".to_owned());
        }
        held.pipe.write(bytes)
    }

    fn read(&mut self, max: u32, wait_ms: u32) -> Option<Vec<u8>> {
        let mut held = self.0.borrow_mut();
        if held.stopped {
            return None;
        }
        held.pipe.read(max, wait_ms)
    }

    fn drain_stderr(&mut self) -> Vec<u8> {
        let mut held = self.0.borrow_mut();
        if held.stopped { Vec::new() } else { held.pipe.drain_stderr() }
    }

    fn ended(&mut self) -> bool {
        let mut held = self.0.borrow_mut();
        held.stopped || held.pipe.ended()
    }

    fn kill(&mut self) {
        self.0.borrow_mut().pipe.kill();
    }
}
