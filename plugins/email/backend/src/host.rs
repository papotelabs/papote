//! What the plugin asks of Papote, behind a trait so the logic runs natively in the tests: the
//! connected accounts (`papote:plugin/accounts`), a GET sent as an account (the runner adds the
//! token), the plugin's own secrets, and a TLS connection to a mail server (`wasi:sockets`).

use std::io::{Read, Write};

use papote_plugin_sdk::accounts::Account;
use serde_json::Value;

/// A byte stream to a mail server, TLS already set up.
pub trait Stream: Read + Write {}
impl<T: Read + Write> Stream for T {}

pub trait Host {
    /// The accounts granted to the plugin in its workspace.
    fn accounts(&mut self) -> Result<Vec<Account>, String>;
    /// An account of `provider` with `scopes`, granted already or asked of the person (during a
    /// tool call): `<provider>/<key>`.
    fn ensure(
        &mut self,
        provider: &str,
        scopes: &[&str],
        key: Option<&str>,
    ) -> Result<String, String>;
    /// A GET of `url` sent as `account`, with `headers`: the status and the body.
    fn get(
        &mut self,
        url: &str,
        account: &str,
        headers: &[(&str, &str)],
    ) -> Result<(u16, Vec<u8>), String>;
    /// The value of the plugin's own secret `id`.
    fn secret(&mut self, id: &str) -> Result<String, String>;
    /// A TLS connection to `host:port`, the certificate checked against Mozilla's roots.
    fn connect(&mut self, host: &str, port: u16) -> Result<Box<dyn Stream>, String>;
}

/// A GET whose answer is JSON: the value, or why not in words (the API's own message, cut).
pub fn get_json(
    host: &mut dyn Host,
    url: &str,
    account: &str,
    headers: &[(&str, &str)],
) -> Result<Value, String> {
    let (status, body) = host.get(url, account, headers)?;
    let value: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
    if !(200..300).contains(&status) {
        return Err(status_words(status, &value));
    }
    if value.is_null() {
        return Err("the server answered something that is not JSON".into());
    }
    Ok(value)
}

/// An HTTP failure in words: the status, what it usually means here, and the API's message.
pub fn status_words(status: u16, body: &Value) -> String {
    let said = body["error"]["message"]
        .as_str()
        .or_else(|| body["error"].as_str())
        .map(|m| crate::text::cut(m, 300).0)
        .unwrap_or_default();
    let meaning = match status {
        401 => {
            "the account's sign-in was refused: reconnect it in Settings › Security › Connected accounts"
        }
        403 => "the account does not allow this (a scope missing, or the API turned off for it)",
        404 => "not found: check the folder or message id",
        429 => "too many requests: wait a little and try again",
        _ => "the request failed",
    };
    if said.is_empty() {
        format!("HTTP {status}: {meaning}.")
    } else {
        format!(
            "HTTP {status}: {meaning}. The server said: {}",
            crate::fence::defuse(&said)
        )
    }
}

#[cfg(test)]
pub mod fake {
    //! A host whose answers the test writes: GETs by URL prefix, an IMAP server's script.
    use super::*;
    use std::collections::VecDeque;

    /// One GET as sent: the URL, the account, the headers.
    pub type Sent = (String, String, Vec<(String, String)>);

    #[derive(Default)]
    pub struct FakeHost {
        pub accounts: Vec<Account>,
        /// (URL prefix, status, body), the first that fits answers.
        pub answers: Vec<(String, u16, String)>,
        /// Each GET: the URL, the account, the headers.
        pub sent: Vec<Sent>,
        pub secrets: Vec<(String, String)>,
        /// The bytes the server sends, all at once, and what the plugin wrote, shared.
        pub server: Option<FakeStream>,
        pub ensured: Vec<String>,
        /// When set, what `account.list` is refused with.
        pub refusal: Option<String>,
        /// Each `host:port` the plugin connected to.
        pub connected: Vec<String>,
    }

    impl Host for FakeHost {
        fn accounts(&mut self) -> Result<Vec<Account>, String> {
            match &self.refusal {
                Some(why) => Err(why.clone()),
                None => Ok(self.accounts.clone()),
            }
        }
        fn ensure(
            &mut self,
            provider: &str,
            _: &[&str],
            key: Option<&str>,
        ) -> Result<String, String> {
            let account = format!("{provider}/{}", key.unwrap_or("me@example.org"));
            self.ensured.push(account.clone());
            Ok(account)
        }
        fn get(
            &mut self,
            url: &str,
            account: &str,
            headers: &[(&str, &str)],
        ) -> Result<(u16, Vec<u8>), String> {
            let headers = headers
                .iter()
                .map(|(n, v)| ((*n).to_owned(), (*v).to_owned()))
                .collect();
            self.sent
                .push((url.to_owned(), account.to_owned(), headers));
            self.answers
                .iter()
                .find(|(prefix, _, _)| url.starts_with(prefix.as_str()))
                .map(|(_, s, b)| (*s, b.clone().into_bytes()))
                .ok_or_else(|| format!("no answer for {url}"))
        }
        fn secret(&mut self, id: &str) -> Result<String, String> {
            self.secrets
                .iter()
                .find(|(i, _)| i == id)
                .map(|(_, v)| v.clone())
                .ok_or_else(|| format!("the secret {id} is not set"))
        }
        /// With no server: what the sandbox answers a plugin that holds no `tcp://` grant yet,
        /// a name that cannot be looked up.
        fn connect(&mut self, host: &str, port: u16) -> Result<Box<dyn Stream>, String> {
            self.connected.push(format!("{host}:{port}"));
            self.server
                .clone()
                .map(|s| Box::new(s) as Box<dyn Stream>)
                .ok_or_else(|| crate::tls::lookup_words(host, port, "permanent resolver failure"))
        }
    }

    /// A server that answers from a script: its bytes are read in order; what is written is kept.
    #[derive(Clone, Default)]
    pub struct FakeStream {
        pub input: std::rc::Rc<std::cell::RefCell<VecDeque<u8>>>,
        pub written: std::rc::Rc<std::cell::RefCell<Vec<u8>>>,
    }

    impl FakeStream {
        pub fn new(script: &str) -> FakeStream {
            let s = FakeStream::default();
            s.input.borrow_mut().extend(script.as_bytes());
            s
        }
        pub fn written(&self) -> String {
            String::from_utf8_lossy(&self.written.borrow()).into_owned()
        }
    }

    impl Read for FakeStream {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            let mut input = self.input.borrow_mut();
            // A few bytes at a time, as a network would.
            let n = buf.len().min(input.len()).min(7);
            for (i, b) in input.drain(..n).enumerate() {
                buf[i] = b;
            }
            Ok(n)
        }
    }

    impl Write for FakeStream {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.written.borrow_mut().extend_from_slice(buf);
            Ok(buf.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    pub fn account(account: &str, label: &str) -> Account {
        let provider = account.split('/').next().unwrap_or_default().to_owned();
        Account {
            account: account.into(),
            provider,
            label: label.into(),
            scopes: vec![],
            status: "ready".into(),
        }
    }
}
