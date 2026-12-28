# Email plugin

Lets agents **read** the person's mail from Gmail, Outlook and Microsoft 365, and IMAP servers. It
**never sends, drafts, replies to, moves, deletes, archives or flags** a message, and reading never
marks one as read. Sending is not part of this plugin: it asks for no send scope and holds no
send code.

## What it reads, and how

| Mailbox | Through | Scope or sign-in | Read only because |
|---|---|---|---|
| Gmail, the easy way | IMAP at `imap.gmail.com:993`, the provider **Gmail** of an IMAP server in the settings | the Gmail address and a Google **app password** (2-Step Verification on, made at https://myaccount.google.com/apppasswords); `network:tcp://imap.gmail.com:993` | as any IMAP server, below |
| Gmail through Google's API | Gmail REST API (`users.labels.list`, `users.messages.list`, `users.messages.get`) | `account:google` with `gmail.readonly`, for a person with their own Google client (the scope is restricted: Papote ships no client for it) | the scope allows nothing else; only GETs are sent |
| Outlook, Microsoft 365 | Microsoft Graph (`/me/mailFolders`, `/me/mailFolders/{id}/messages`, `/me/messages/{id}`, its `attachments` with `$select=name,contentType,size`) | `account:microsoft` with `Mail.Read` | the scope allows nothing else; only GETs are sent |
| Any IMAP server | IMAP4rev1 over implicit TLS (port 993), `LOGIN` | host, port and user in the settings; the password as the plugin's own secret `imap<n>Password` | folders are opened with `EXAMINE`, never `SELECT`; messages fetched with `BODY.PEEK`; no `STORE`, `COPY`, `MOVE`, `EXPUNGE` or `APPEND` is ever written |

It reads folder and label names, each message's sender, recipients, subject, date and text (HTML
made plain), and its attachments' **names, types and sizes**. It never fetches an attachment's
content (Gmail's `attachmentId` is ignored, Graph's `contentBytes` never selected, an IMAP part is
measured and dropped).

**No token in the plugin.** A Google or Microsoft request is sent with
`http::Get::account(...)`: the runner swaps the reference for the account's token, only over https
to that provider's API hosts. Such a request needs no `network:` item, so the manifest declares
none. During a tool call the plugin calls `accounts::ensure`, which shows the person the
connect-and-allow card the first time. Connected accounts are behind the experimental flag
`connectedAccounts`.

**IMAP.** TLS runs inside the component (rustls with the pure-Rust `rustls-rustcrypto` provider
and `webpki-roots`), over a TCP socket from `wasi:sockets`. Up to three servers can be set (settings
`imap1…`–`imap3…`; slots 2 and 3 under **Advanced**). Each slot's `imap<n>Provider` is a select
(`oneOf`): `custom` (the default) reads the host and port, `gmail` sets `imap.gmail.com:993` and
ignores them, so the person types only the Gmail address and pastes an app password
(`preset.rs`). When Gmail refuses the sign-in (`AUTHENTICATIONFAILED`, or its message about
application-specific passwords), the tool answers how to make an app password and where to set it.

The runner allows a connection when a `tcp://` item names a host that resolves to the address now,
and the component may resolve a name only while the plugin holds a `tcp://` grant. The manifest
declares one, `network:tcp://imap.gmail.com:993` (a `network:` item cannot be `optional`), so
adding the plugin grants Gmail by name: one answer covers all of Gmail's addresses. In a workspace
that added the plugin before 0.2.0 and holds no `tcp://` grant, an agent's first call answers that
the name could not be looked up, naming that item for `papote.request_permission`. Any other
server is asked of the person per address (`network:tcp://<ip>:<port>`, by the runner) once a
`tcp://` grant is held; with none, the first call names `network:tcp://<host>:<port>` the same way.

## Agent tools

| Tool | Size | What it answers |
|---|---|---|
| `list_accounts` | small | the granted Google and Microsoft accounts, and the IMAP servers set, each with the `account` the other tools take (`google/me@gmail.com`, `microsoft/…`, `imap/1`) |
| `list_folders` | medium | a mailbox's folders or labels, with counts where the server gives them |
| `list_messages` | medium | one page, newest first, at most 25; `query` searches (Gmail `q`, Graph `$search`, IMAP `TEXT`); `next` is the following page's `cursor` |
| `read_message` | medium | headers, the text (cut at `maxChars`, default 20,000), the attachments' names and sizes |

`account` may also be `google` or `microsoft` alone: the provider's one connected account. Every
answer that holds text from mail puts it between `[untrusted email content…]` and
`[end of untrusted email content]`, a forged marker inside defused, as the Runner fences program
output. A Graph `cursor` is taken only when it is a next page of `https://graph.microsoft.com/v1.0/me/mailFolders/`,
so it can never carry the account's token elsewhere.

## The tab

**Email** lists the mailboxes the plugin can read, with their state, and a link to the plugin's
settings to add or change a mail server. With no mailbox it shows "No mailbox connected": its one
action, **Add a mail server**, opens the plugin's settings (Gmail with an app password or any IMAP
server, which need no experimental feature); a quieter link goes to Settings › Security › Connected
accounts for a Google or Microsoft account, or to Settings › Experimental while connected accounts
are off; under it, the Gmail app-password steps in one line. A failed read is a toast with Retry;
the tab says "Mailboxes not loaded" only when nothing was read before. It shows no message. It sits right after the Browser plugin's tabs (`"after": "browser"`), beside the
other tab that reaches outside sources for agents. Like every bundled plugin, it shows only once the
person adds the plugin to a workspace; once added it is visible, and the person may hide it.

## Layout

- `backend/`: the Rust crate (`wasm32-wasip2` component). `host.rs` is what Papote gives, behind a
  trait so `gmail.rs`, `graph.rs`, `imap.rs` and `plugin.rs` are tested natively against a fake;
  `imap_parse.rs` the IMAP grammar, `preset.rs` Gmail's server and sign-in words, `tls.rs` the server's TLS connection (its live tests run with
  `cargo test -- --ignored`), `mime.rs` the message parser, `decode.rs` base64,
  quoted-printable, charsets and encoded words, `text.rs` HTML to text, `fence.rs` the untrusted
  markers.
- `views/`: the tab (`email.ts`), its answer check (`model.ts`) and its words (`strings.ts`).

Build with `pnpm build` (the view by esbuild, the backend for `wasm32-wasip2`); `pnpm test` runs
vitest, `cargo fmt --check` and `cargo test`; `pnpm lint` runs clippy.
