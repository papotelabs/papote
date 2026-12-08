//! The demo's handlers and tools, on `papote-plugin-sdk`: the SDK answers the protocol (MCP's
//! handshake, `tools/list`, errors) and calls [`Demo`] for the rest. Handlers for the status item
//! (`status`), the views (`roll`, `history`, `probe`, the Log tab's `log.ticker.*` and `log.flood`)
//! and Files' editor slots (`todos`). After each roll it tells the status bar (`status.changed`)
//! and every view of the plugin (`view.event` "rolled"); the Log tab's lines go out as `log.feed`,
//! the ticker's from the ticks of a timer (`Plugin::timer`), with no call.

use crate::dice::{self, Roll};
use crate::faces::{self, SlotCall};
use crate::journal::{self, Journal};
use crate::log;
use crate::probe::{self, Folders, Probe};
use crate::todos;
use papote_plugin_sdk::{Outbox, Plugin, RpcError, ToolCall, ToolResult};
use serde_json::{Value, json};

/// The event the views hear after each roll (`ROLLED` in shared/types.ts).
pub const ROLLED: &str = "rolled";

/// The event the views hear when the ticker starts or stops (`TICKER` in shared/types.ts).
pub const TICKER: &str = "log.ticker";

/// The plugin's state between messages. Lost when the component is restarted: the journal in
/// the data folder is read again on the next use.
pub struct Demo {
    folders: Folders,
    /// Random 64-bit numbers: the SDK's in the component, a test's own natively.
    random: Box<dyn FnMut() -> u64>,
    /// The core's `slot.call`, to ask the contributors of `demo.face` for the dice's faces.
    slot_call: SlotCall,
    journal: Option<Journal>,
    /// The Log tab's ticker lines sent so far, in memory: a restart starts again at 1.
    ticks: u64,
    /// The log the ticker feeds while it runs. In memory, as the timer is: both go with the
    /// instance (a timeout, a trap, Reload, the idle stop), so they never disagree.
    ticker: Option<String>,
}

impl Demo {
    pub fn new(folders: Folders, random: Box<dyn FnMut() -> u64>, slot_call: SlotCall) -> Demo {
        Demo {
            folders,
            random,
            slot_call,
            journal: None,
            ticks: 0,
            ticker: None,
        }
    }

    /// The journal, read from the data folder on first use.
    fn journal(&mut self) -> &mut Journal {
        let data = &self.folders.data;
        self.journal.get_or_insert_with(|| {
            journal::load(data).unwrap_or_else(|e| {
                eprintln!("demo: could not read the rolls in {}: {e}", data.display());
                Journal::default()
            })
        })
    }

    /// The status item. English only, with an English plural: a status handler and
    /// `status.changed` carry no locale to choose words or plural forms by (wiki: UI component
    /// guidelines › 1. Text: i18n), and Papote's host tests read this text as it is.
    fn status_value(&mut self) -> Value {
        let n = self.journal().count;
        json!({
            "text": if n == 1 { "1 roll".to_owned() } else { format!("{n} rolls") },
            "icon": "dices",
            "tooltip": "Dice rolled in this workspace, kept in the demo plugin's data folder",
        })
    }

    /// Rolls, records the roll in the data folder, and tells the status bar and the views.
    fn roll(&mut self, args: &Value, out: &mut Outbox) -> Result<Roll, String> {
        let (count, sides) = dice::read_dice(args)?;
        let mut roll = dice::roll(count, sides, &mut self.random);
        // The faces come from dice-faces; without them the roll stands, with its reason.
        faces::attach(&mut self.slot_call, &mut roll);
        self.journal().push(roll.clone());
        if let Err(e) = journal::append(&self.folders.data, &roll) {
            // The roll still counts for this session; the person sees why in the plugin's log.
            eprintln!("demo: could not record the roll: {e}");
        }
        out.status("rolls", self.status_value());
        out.event(ROLLED, self.journal().to_json());
        Ok(roll)
    }

    /// Whether the ticker runs, and its last line: what the ticker handlers answer and
    /// [`TICKER`] carries.
    fn ticker_state(&self) -> Value {
        json!({ "on": self.ticker.is_some(), "line": self.ticks })
    }

    /// Starts the ticker for `log` (again: the timer is set anew, the count goes on), or stops it.
    fn set_ticker(&mut self, log: Option<String>, out: &mut Outbox) -> Value {
        match &log {
            Some(_) => out.every(log::TIMER, log::TICK_MS),
            None => out.stop_timer(log::TIMER),
        }
        self.ticker = log;
        let state = self.ticker_state();
        out.event(TICKER, state.clone());
        state
    }
}

impl Plugin for Demo {
    const NAME: &'static str = "demo";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    fn tools(&self) -> Value {
        json!([
            {
                "name": "roll_dice",
                "description": "Rolls dice and shows the result as a card. Use it when the person asks to roll dice.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "count": { "type": "integer", "minimum": 1, "maximum": 10, "description": "How many dice; 1 by default." },
                        "sides": { "type": "integer", "minimum": 2, "maximum": 100, "description": "Sides per die; 6 by default." },
                    },
                    "additionalProperties": false,
                },
            },
            {
                "name": "probe_sandbox",
                "description": "Tries one file access in the plugin's sandbox, to show what the Activity pane reports: \
                    read-workspace lists the workspace folder (allowed, read-only), write-workspace writes in it \
                    (refused: read-only), leave-sandbox writes outside the plugin's folders (refused). \
                    Use it when the person asks to test or show the sandbox.",
                "inputSchema": {
                    "type": "object",
                    "properties": { "what": { "type": "string", "enum": probe::NAMES } },
                    "required": ["what"],
                    "additionalProperties": false,
                },
            },
        ])
    }

    fn call_tool(&mut self, call: ToolCall<'_>, out: &mut Outbox) -> Result<ToolResult, String> {
        match call.name {
            "roll_dice" => {
                let r = self.roll(call.arguments, out)?;
                let text = format!("Rolled {}: {} (total {}).", r.dice(), r.faces(), r.total);
                let fallback = format!("Dice {}: {} = {}", r.dice(), r.faces(), r.total);
                // Drawn by the `conversation.card` view for kind "dice", else `fallback`.
                Ok(ToolResult::text(text).with_card("dice", r.to_json(), fallback))
            }
            "probe_sandbox" => {
                let p = Probe::parse(call.arguments)?;
                Ok(ToolResult::text(probe::run(p, &self.folders).message))
            }
            other => Err(format!("Unknown tool {other}.")),
        }
    }

    fn handle(&mut self, method: &str, params: &Value, out: &mut Outbox) -> Result<Value, RpcError> {
        // The code says whose fault a failure is: `invalid_params` when the arguments are wrong,
        // `failed` (the SDK's `From<String>`) when the handler could not do what it was asked.
        let bad = RpcError::invalid_params;
        match method {
            "status" => Ok(self.status_value()),
            "history" => Ok(self.journal().to_json()),
            // A roll fails only on its arguments: a journal that cannot be written is logged.
            "roll" => self.roll(params, out).map(|r| r.to_json()).map_err(bad),
            "probe" => Probe::parse(params).map(|p| probe::run(p, &self.folders).to_json()).map_err(bad),
            // Files' editor slots, called through the core's slot.call (todos.rs), which picks its codes.
            "todos" => todos::handle(params, &self.folders.workspace),
            // The Log tab: lines sent as the notice its `ui-log` feeds on (log.rs).
            "log.ticker.start" => log::ticker_log(params).map(|log| self.set_ticker(Some(log), out)).map_err(bad),
            "log.ticker.stop" => Ok(self.set_ticker(None, out)),
            "log.ticker.state" => Ok(self.ticker_state()),
            "log.flood" => log::flood(params, now_ms())
                .map(|(notices, answer)| {
                    for data in notices {
                        out.event(log::FEED, data);
                    }
                    answer
                })
                .map_err(bad),
            _ => Err(RpcError::no_method(method)),
        }
    }

    /// The ticker's tick: its next line, straight to the log. A tick with no ticker (it cannot
    /// come, the timer going with the state) stops the timer.
    fn timer(&mut self, id: &str, out: &mut Outbox) {
        if id != log::TIMER {
            return;
        }
        match &self.ticker {
            Some(log) => {
                self.ticks += 1;
                out.event(log::FEED, log::tick(log, self.ticks, now_ms()));
            }
            None => out.stop_timer(id),
        }
    }
}

/// The time now, in epoch milliseconds: the lines' `ts` (0 if the clock reads before 1970).
fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

#[cfg(test)]
#[path = "plugin_tests.rs"]
mod tests;
