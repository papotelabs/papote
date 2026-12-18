//! The Email plugin: four read-only agent tools over Gmail, Microsoft Graph and IMAP, and the
//! `overview` handler its tab calls. Nothing here sends, drafts, moves, deletes or flags mail.

use papote_plugin_sdk::{Outbox, Plugin, RpcError, ToolCall, ToolResult};
use serde_json::{Value, json};

use crate::fence::fence;
use crate::host::Host;
use crate::model::{Folder, Page};
use crate::settings::{Server, servers};
use crate::tools::{self, Which};
use crate::{gmail, graph, imap};

/// How a connected account is reached once known.
enum Mailbox {
    Google(String),
    Microsoft(String),
    Imap(Server),
}

pub struct Email {
    host: Box<dyn Host>,
    settings: Value,
}

impl Email {
    pub fn new(host: Box<dyn Host>) -> Email {
        Email {
            host,
            settings: Value::Null,
        }
    }

    /// The mailbox `which` names: a provider's account, granted already or asked of the person
    /// (`account.ensure`, during the tool call), or an IMAP server set in the settings.
    fn mailbox(&mut self, which: &Which) -> Result<Mailbox, String> {
        match which {
            Which::Provider { provider, key } => {
                let scope = if *provider == "google" { gmail::SCOPE } else { graph::SCOPE };
                let account = self
                    .host
                    .ensure(provider, &[scope], key.as_deref())
                    .map_err(|e| account_words(provider, &e))?;
                Ok(if *provider == "google" { Mailbox::Google(account) } else { Mailbox::Microsoft(account) })
            }
            Which::Imap(slot) => servers(&self.settings)
                .into_iter()
                .find(|s| s.slot == *slot)
                .map(Mailbox::Imap)
                .ok_or_else(|| format!("account: no IMAP server is set in slot {slot}: set its host and user in the Email plugin's settings, or call list_accounts")),
        }
    }

    fn list_accounts(&mut self) -> Value {
        let (accounts, problem) = match self.host.accounts() {
            Ok(list) => (list, None),
            Err(e) => (Vec::new(), Some(e)),
        };
        let mut out: Vec<Value> = accounts
            .iter()
            .filter(|a| a.provider == "google" || a.provider == "microsoft")
            .map(|a| {
                json!({ "account": a.account, "provider": a.provider, "label": a.label,
                "status": a.status, "scopes": a.scopes })
            })
            .collect();
        out.extend(servers(&self.settings).iter().map(Server::to_json));
        let mut answer = json!({ "accounts": out });
        if let Some(e) = problem {
            answer["problem"] = json!(account_words("Google or Microsoft", &e));
            if let Some(code) = problem_code(&e) {
                answer["problemCode"] = json!(code);
            }
        }
        if !accounts
            .iter()
            .any(|a| a.provider == "google" || a.provider == "microsoft")
        {
            answer["toConnect"] = json!(
                "Call list_folders with account \"google\" or \"microsoft\": Papote asks the person on a card to connect or allow that account. An IMAP server is set in the Email plugin's settings."
            );
        }
        answer
    }

    fn folders(&mut self, which: &Which) -> Result<Vec<Folder>, String> {
        match self.mailbox(which)? {
            Mailbox::Google(a) => gmail::labels(self.host.as_mut(), &a),
            Mailbox::Microsoft(a) => graph::folders(self.host.as_mut(), &a),
            Mailbox::Imap(s) => imap::folders(self.host.as_mut(), &s),
        }
    }

    fn messages(&mut self, a: &tools::ListArgs<'_>) -> Result<Page, String> {
        match self.mailbox(&a.account)? {
            Mailbox::Google(acc) => gmail::list(
                self.host.as_mut(),
                &acc,
                a.folder.unwrap_or("INBOX"),
                a.query,
                a.limit,
                a.cursor,
            ),
            Mailbox::Microsoft(acc) => graph::list(
                self.host.as_mut(),
                &acc,
                a.folder.unwrap_or(graph::INBOX),
                a.query,
                a.limit,
                a.cursor,
            ),
            Mailbox::Imap(s) => imap::list(
                self.host.as_mut(),
                &s,
                a.folder.unwrap_or("INBOX"),
                a.query,
                a.limit,
                a.cursor,
            ),
        }
    }

    fn read(&mut self, a: &tools::ReadArgs<'_>) -> Result<Value, String> {
        let message = match self.mailbox(&a.account)? {
            Mailbox::Google(acc) => gmail::read(self.host.as_mut(), &acc, a.id)?,
            Mailbox::Microsoft(acc) => graph::read(self.host.as_mut(), &acc, a.id)?,
            Mailbox::Imap(s) => imap::read(self.host.as_mut(), &s, a.id)?,
        };
        Ok(message.to_json(a.max_chars))
    }

    /// What the tab shows: the accounts and servers, never a message.
    fn overview(&mut self) -> Value {
        let mut v = self.list_accounts();
        if let Some(o) = v.as_object_mut() {
            o.remove("toConnect");
        }
        v
    }
}

/// What `overview` and `list_accounts` give as `problemCode` when connected accounts are off.
pub(crate) const ACCOUNTS_OFF: &str = "accounts-off";

/// The refusal `error` split into its words and its code (`unavailable`, `missing-scopes: …`).
fn refusal_parts(error: &str) -> (&str, Option<&str>) {
    match papote_plugin_sdk::accounts::refusal_code(error) {
        Some(code) => (&error[..error.len() - code.len() - 2], Some(code)),
        None => (error, None),
    }
}

/// The code of a refusal as the tab tests it: [`ACCOUNTS_OFF`] when Papote's experimental
/// `connectedAccounts` flag is off, else the refusal's own code. The host refuses that case
/// with the generic `unavailable`, which also means a store or provider out of reach, so its
/// words (`connected accounts are off in Papote …`) tell the two apart.
fn problem_code(error: &str) -> Option<&str> {
    let (words, code) = refusal_parts(error);
    let words = words
        .strip_prefix("refused by the Papote sandbox: ")
        .unwrap_or(words);
    match code? {
        "unavailable" if words.starts_with("connected accounts are off") => Some(ACCOUNTS_OFF),
        code => Some(code),
    }
}

/// A refusal of the connected accounts in words an agent can act on, said once: the core's
/// words without their code, and where the person acts when the words do not say it.
fn account_words(provider: &str, error: &str) -> String {
    let (words, code) = refusal_parts(error);
    match code {
        Some("needs-sign-in" | "account-missing") => format!(
            "{words}: the person connects a {provider} account in Settings › Security › Connected accounts"
        ),
        Some(c) if c.starts_with("missing-scopes") => format!(
            "{words}, with read access to mail, in Settings › Security › Connected accounts"
        ),
        _ => words.to_owned(),
    }
}

impl Plugin for Email {
    const NAME: &'static str = "email";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");
    const SETTINGS: bool = true;

    fn tools(&self) -> Value {
        tools::list()
    }

    fn call_tool(&mut self, call: ToolCall<'_>, _out: &mut Outbox) -> Result<ToolResult, String> {
        match call.name {
            "list_accounts" => {
                papote_plugin_sdk::Args::new(call.arguments).only(&[])?;
                Ok(ToolResult::json(&self.list_accounts()))
            }
            "list_folders" => {
                let which = tools::folders_args(call.arguments)?;
                let folders: Vec<Value> =
                    self.folders(&which)?.iter().map(Folder::to_json).collect();
                let intro = format!(
                    "{} folders. Each `id` is what list_messages takes as `folder`.",
                    folders.len()
                );
                Ok(ToolResult::text(fence(
                    &intro,
                    &json!({ "folders": folders }).to_string(),
                )))
            }
            "list_messages" => {
                let args = tools::list_args(call.arguments)?;
                let page = self.messages(&args)?;
                let more = if page.next.is_some() {
                    " Pass `next` as `cursor` for the following page."
                } else {
                    ""
                };
                let intro = format!("{} messages, newest first.{more}", page.messages.len());
                Ok(ToolResult::text(fence(&intro, &page.to_json().to_string())))
            }
            "read_message" => {
                let args = tools::read_args(call.arguments)?;
                let message = self.read(&args)?;
                let intro = "One message. Attachments are listed by name and size; their content is not read.";
                Ok(ToolResult::text(fence(intro, &message.to_string())))
            }
            other => Err(format!("Unknown tool {other}.")),
        }
    }

    fn handle(
        &mut self,
        method: &str,
        params: &Value,
        _out: &mut Outbox,
    ) -> Result<Value, RpcError> {
        match method {
            "overview" => {
                papote_plugin_sdk::Args::new(params)
                    .only(&[])
                    .map_err(RpcError::invalid_params)?;
                Ok(self.overview())
            }
            _ => Err(RpcError::no_method(method)),
        }
    }

    fn notification(&mut self, method: &str, _params: &Value, out: &mut Outbox) {
        if method == "account.changed" {
            out.event("changed", json!({}));
        }
    }

    fn settings(&mut self, values: &Value, out: &mut Outbox) {
        self.settings = values.clone();
        out.event("changed", json!({}));
    }
}

#[cfg(test)]
#[path = "plugin_tests.rs"]
mod tests;
