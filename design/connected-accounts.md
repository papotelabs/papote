# Connected accounts: design

Status: proposal, 2026-12-17. No code yet. Grounded in the code as read on that date; the
files named below are the ones to change or reuse.

The person signs in once, through their browser, to an outside service (Google, Microsoft,
Meta; later GitHub, Slack...). Papote keeps the tokens in its secret store and refreshes them.
Plugins (future mail, calendar and social plugins) use an account only when a permission item
grants it. A plugin never holds a refresh token, and in the recommended design it never holds
an access token either.

## 1. Goals and non-goals of the first PR

Goals:
- A **provider catalogue** built into Papote: Google, Microsoft (Entra, `common` tenant) and Meta.
- **Connect** an account: OAuth 2.x code flow with PKCE `S256` through the system browser and a
  one-shot loopback listener, reusing the MCP links' code. Several accounts per provider.
  Asking more scopes later (incremental consent). Reconnect, sign out, revoke.
- **Client ids**: Papote ships its own public client per provider. The person may enter their
  own client id per provider, and a client secret when the provider needs one. That secret
  is kept in the secret store.
- **Safe storage**: tokens only in the secret store, under an owner no plugin can take. The
  metadata that is not secret goes in SQLite. No token ever goes into a log, an Activity row,
  an error or a model's context.
- **Plugin access**: a new permission item kind `account`, declared in `plugin.json` with
  scopes, sized, granted per workspace on a card. Papote adds the `Authorization` header on the
  plugin's HTTPS requests to the provider's API hosts. Native backends get a short-lived token
  through one logged request.
- The **Settings › Connected accounts** section, the `accounts.*` methods, the `accounts` topic
  and the ts-rs types.

Non-goals (later PRs, §9): any mail, calendar or social plugin; GitHub, Slack and generic
OIDC providers; providers the person defines; handing a token to a wasm component (IMAP/SMTP
`XOAUTH2`); several audiences per Microsoft account; a hosted store; syncing accounts between
computers.

## 2. Provider catalogue

A provider is data, in `papote-core/src/accounts/catalogue.rs`: a built-in table of
`&'static` entries, with no IO. Later PRs add entries, then providers the person defines
(endpoints given or found by OIDC discovery) behind the same type.

```text
struct Provider {
    id: ProviderId,                 // "google" | "microsoft" | "meta"   ([a-z0-9-]+)
    name: &'static str,             // "Google"
    authorize: &'static str,        // https only
    token: &'static str,
    revoke: Revoke,                 // Rfc7009(url) | MetaPermissions | None
    identity: Identity,             // userinfo URL + how to read subject / email / name
    issuer: Option<&'static str>,   // for the RFC 9207 `iss` check; None: not checked
    iss_in_response: bool,
    client_auth: ClientAuth,        // None (PKCE public) | SecretPost (secret required)
    shipped_client: Option<ShippedClient>, // Papote's own client id (+ "public" secret)
    base_scopes: &'static [&'static str],  // identity + offline access, always asked
    scopes: &'static [ScopeInfo],   // short name, full value, words for the card, size
    extra_authorize: &'static [(&'static str, &'static str)], // e.g. access_type=offline
    api_hosts: &'static [&'static str], // where the token may be sent (§5.4)
    refresh: RefreshKind,           // RefreshToken | None (Meta: re-sign-in)
}
```

| | Google | Microsoft (Entra, `common`) | Meta (Facebook/Instagram) |
|---|---|---|---|
| Authorize | `accounts.google.com/o/oauth2/v2/auth` | `login.microsoftonline.com/common/oauth2/v2.0/authorize` | `www.facebook.com/v<N>/dialog/oauth` |
| Token | `oauth2.googleapis.com/token` | `…/common/oauth2/v2.0/token` | `graph.facebook.com/v<N>/oauth/access_token` |
| Revoke | `oauth2.googleapis.com/revoke` (RFC 7009) | none per app: local removal + a link to the person's consent page | `DELETE graph.facebook.com/me/permissions` |
| Identity | OIDC userinfo: `sub`, `email`, `email_verified`, `name` | Graph `/v1.0/me`: `id`, `userPrincipalName`, `mail` (+ `tid`) | `/me?fields=id,name,email` |
| Base scopes | `openid email profile` | `openid profile email offline_access User.Read` | `public_profile email` |
| Extra params | `access_type=offline`, `include_granted_scopes=true`, `prompt=consent select_account` | `prompt=select_account` | `auth_type=rerequest` when scopes are added |
| Client secret | the Desktop client's secret is required at the token endpoint. Google documents it as not confidential, so it ships in the binary. | none (public client) | **app secret required**: Papote cannot ship it (§10 Q1) |
| PKCE | yes | yes | to verify; asked when supported |
| Loopback | `http://127.0.0.1:<any port>` (Desktop client) | `http://127.0.0.1` registered; port ignored for loopback | `localhost` only while the app is in development mode; to verify |
| Refresh | refresh token, usually not rotated; 7-day lifetime while the client is in *Testing* | refresh token **rotated** at each refresh, 90 days sliding | none: a long-lived token (~60 days), then sign in again |
| API hosts | `www.googleapis.com`, `gmail.googleapis.com`, `people.googleapis.com` | `graph.microsoft.com` | `graph.facebook.com`, `graph.instagram.com` |

`iss` is not checked for the three (Google: to verify; Microsoft `common`: the issuer depends
on the tenant). The account's identity always comes from the identity endpoint, called over
TLS with the token just received. An unverified `id_token` is never trusted, so there is no
JWT signature check in PR 1.

Microsoft gives one access token per audience. PR 1 asks Graph scopes only, so one access
token per account is enough. Several audiences come later (§9).

## 3. Reuse of the MCP links' OAuth code

The flow already exists for MCP links. It is generalised, not copied:

| Today | Becomes |
|---|---|
| `papote-core/src/link/oauth.rs`: `OAuthTokens`, `REFRESH_MARGIN`, `needs_refresh`, `scopes_to_ask`, `hidden_parts` | moved to `papote-core/src/oauth/tokens.rs`, re-exported from `link::oauth`. `resource` becomes `Option<String>` (an old blob's string still reads). New fields, all `#[serde(default)]`: `subject`, `client: ClientRef` (`Shipped` / `Own`), `client_auth` |
| `papote-mcp-client/src/oauth/{pkce, authorize, listener, token, net}` (+ `pinned`) | a new adapter crate **`papote-oauth`**. `AuthorizeRequest::new` takes `Endpoints { authorize, token, issuer, iss_in_response }`, an optional `resource` and extra params instead of `Discovered`. `token::exchange`/`refresh` take an optional client secret (`client_secret_post`). `OAuthNet` (https, public addresses, no redirect, 64 KiB, 10 s) is unchanged |
| `challenge`, `discovery`, `registration`, `sign_in`, `flow`, link `renew` | stay in `papote-mcp-client`, now over `papote-oauth` |
| core `link::ports::OAuthSignIn::listen`, `SignInRedirect`, `SignInCallback`, `SignInEnd` | moved to `papote-core/src/oauth/ports.rs` (a `LoopbackListener` port), shared by `SignInDesk` and the new `ConnectDesk` |

The extraction comes first, as its own commit with no change in behaviour. The MCP OAuth
tests (`oauth_tests`, `oauth_refresh_tests`) must still pass unchanged.

## 4. Sign-in flow

### 4.1 Who starts it
Only a press by the person in the shell starts a sign-in:
- **Settings › Connected accounts › Connect** (a provider) or **Reconnect** (an account).
- The **Connect** button on a grant card (§5.3), when a plugin asks for a provider that has no
  connected account, or for scopes the account lacks.

An agent or a plugin can only cause a card. It never opens the browser itself (§8,
consent phishing).

### 4.2 Steps
`accounts.connect { provider, scopes?, account? }`, as `mcp.signIn` does for a link:
1. A locked store refuses at once with `locked`, and the shell offers Unlock. The tokens could
   not be saved anyway.
2. `ConnectDesk` (core) opens the loopback listener, `http://127.0.0.1:<OS port>/callback`:
   one callback, an exact `Host` check, 5 minutes, cancellable.
3. The adapter builds the authorize address: client (the person's override, else the shipped
   one), PKCE `S256`, a random `state`, base scopes ∪ asked scopes ∪ the account's current
   scopes, and the provider's extra params. On Reconnect it adds `login_hint=<email>`.
4. The method answers `{ address }` at once and the shell opens it in the system browser.
   The wait for the browser runs in the background (`SignInSpawn`).
5. The callback is checked with the existing `check_callback` (state, then `iss` when
   promised, then `error`). The code is exchanged at the token endpoint with the verifier,
   plus the client secret when the provider needs it.
6. The identity endpoint gives `subject`, email and name.
   - **Reconnect / more scopes**: the subject must equal the account's. Otherwise nothing is
     saved and the words are "you signed in as other@… in the browser; Papote kept
     me@gmail.com as it was". The shell then offers to add the other account instead.
   - **Connect**: a subject that is already connected updates that account and adds no copy.
7. The blob is saved under the account's key (§6), then the metadata row and its status. The
   topic `accounts` is published. Processes of plugins granted this account receive
   `account.changed`.
8. The browser tab shows the outcome through the existing page; its words never hold the code
   or the state.

How the sign-in ends is published on the topic as the account's status. A failure leaves the
account's previous status and words. A first connect that fails leaves no row.

### 4.3 Incremental scopes
The scopes granted are the token response's `scope` (Google lets the person untick some).
They are recorded on the account; `scopes_wanted` keeps those asked and not given. Asking for
more is a Reconnect with the union of scopes (Google `include_granted_scopes=true`, Microsoft
re-consent, Meta `auth_type=rerequest`). If the person grants fewer scopes than asked, the
outcome is `missingScopes`, which names them, and nothing breaks.

### 4.4 Multiple accounts
One row per `(provider, subject)`. The **account key** shown in items and the shell is the
lowercased email when the provider says it is verified (for Microsoft, the directory's
`mail`/`userPrincipalName`, which its tenant sets: used as the key, never as proof of who
signed in), else `<provider user id>`; an address another account already has as its key gives
`<provider user id>` too. Identity is the subject alone. It is
chosen at the first connect and never changes, even if the email does: the label follows the
email, the key does not. Google and Microsoft get `prompt=select_account`, so the browser
offers a choice of account.

### 4.5 Refresh and rotation
`AccountService::access_token(account)` returns the token to send:
- The blob is read. If `needs_refresh(now)` (60 s margin, as today), it is refreshed first.
  There is one refresh at a time per account: a per-account turn, as in `oauth/renew.rs`.
  A second waiter reads the blob again and uses the new token.
- A rotated refresh token is saved **before** the new access token is used. A save that fails
  (the store was locked meanwhile) is an error, not a silent loss.
- An access token is cached in memory until it expires. **Lock** and sign-out clear the cache,
  so a locked store serves no token.
- After a `401` to a request that carried the token (§5.4), the next call refreshes even if
  the token is not near expiry ("stale" mark, compared by value, as in `after_rejection`).
- Meta has no refresh token. The status turns `expiresSoon` 7 days before expiry and
  `needsSignIn` after it.

### 4.6 Failure and expiry

| Case | Account status | A plugin is told |
|---|---|---|
| Token endpoint refuses the refresh (`invalid_grant`: revoked, expired, password changed) | `needsSignIn`, with words | `needs-sign-in` |
| Endpoint unreachable, token not yet expired | unchanged; the token is used | — |
| Endpoint unreachable, token expired | unchanged | `unavailable` (try later) |
| Store locked | unchanged; the existing locked notice is raised | `store-locked` |
| The person's own client secret cleared while the account used it | `needsSignIn` | `needs-sign-in` |
| Account signed out | row gone | `account-missing` |

### 4.7 Sign out and revoke
`accounts.signOut { account, revoke: true }`:
1. Revoke at the provider, best effort. Google gets RFC 7009 on the refresh token; Meta gets
   `DELETE /me/permissions`. Microsoft has no per-app revoke: the result says so and gives the
   person's consent page.
2. Remove the blob, the cached token and the metadata row.
3. Remove every `account:<provider>/<key>` grant in every workspace, so reconnecting later asks
   again.
4. Publish the topic and send `account.changed { status: "missing" }`.

A failed revoke does not keep the account: it is removed locally, and the result says the
revoke failed.

## 5. Plugin side

### 5.1 Manifest
A plugin asks for a provider and scopes. It cannot know the person's accounts:

```json
"permissions": [
  { "item": "account:google", "scopes": ["gmail.readonly", "gmail.send"],
    "why": "Reads your mail and sends the replies you approve" },
  { "item": "account:microsoft", "scopes": ["Mail.Read", "Mail.Send"], "optional": true }
]
```

- `account:<provider>` with no account part is a **request**, just as `secret:<id>` is
  normalised to `secret:<plugin>/<id>` (`permission_items/request.rs::own_secret`). The card
  resolves it to the granted value `account:<provider>/<key>`.
- `scopes`: catalogue short names. A scope the catalogue does not list may be written in full;
  it is shown raw on the card and sized large. An unknown provider is refused at load, with
  words naming the entry (`permissions[i]`).
- `optional` is extended from programs to accounts, so a mail plugin can offer Google *or*
  Microsoft.
- `Request` gains `scopes: Vec<String>`. `check_fields_fit` allows `scopes` on `account` only.

### 5.2 The permission item
- New `Kind::Account`, written `account`, added to `Kind::ALL`, `requestable` and
  `permissions.md`.
- Target `<provider>/<key>`: lowercase, the key in `[a-z0-9._+@-]{1,128}`. A glob is allowed
  in lists that only restrict (Blocked list, size rows: `account:google/*`), never in a
  Granted list or an act. A grant or an act is always one account.
- Scopes are an **attribute of the grant**: the Granted entry records the scopes granted to
  that plugin for that account (`AccountGrant { item, scopes }`). The item string stays as the
  person proposed. A manifest that later asks more scopes asks again, the way a widened
  manifest does today.
- **Size**: a size row that covers the item gives it (the person's choice). Otherwise it is
  the largest size among the grant's scopes, from the catalogue. For a provider that cannot
  narrow a token (Meta, § 5.4), the grant's scopes include every scope the account holds:

| Scope class (examples) | Size |
|---|---|
| Identity: `openid`, `email`, `profile`, `User.Read`, `public_profile` | small |
| Read calendar or contacts: `calendar.readonly`, `Calendars.Read`, `Contacts.Read` | medium |
| Read mail: `gmail.readonly`, `Mail.Read` (mail resets every other password) | large |
| Write, send, delete, post: `gmail.send`, `gmail.modify`, `Mail.Send`, `Calendars.ReadWrite`, `pages_manage_posts`, `instagram_content_publish` | large |
| A scope the catalogue does not list | large |

  `Size::of_kind(Account)` is medium, used when there are no scopes. `RiskSizes` gains
  `size_of_account(item, scopes)`, so `size_of` keeps its signature.

### 5.3 The card
The add card and the on-demand card (step ③, through `broker.ask_grant`) show:

> **Mail** wants to use your **Google** account
> [ me@gmail.com ▾ ] · *Connect another Google account*
> to: **read your email** (large) · **send email as you** (large)
> *"Reads your mail and sends the replies you approve"*, in the plugin's words
> Papote keeps the sign-in: Mail never sees your password or tokens. Its requests reach only
> gmail.googleapis.com, www.googleapis.com.
> [Allow] [Allow once] [Deny]

- The scope words come from the catalogue, never from the plugin. The plugin's `why` is shown
  quoted, as its own words.
- With no account, or without the scopes, **Allow** becomes **Connect and allow**: it starts
  §4.2 with the scopes, and grants once the sign-in ends with them.
- Approval levels apply as for any item: a large item always needs the person's card. **Allow
  once** lends the account for the tool call being served, as it does today for other items.

### 5.4 Header injection (recommended) rather than handing out the token

| | Hand the access token to the plugin | Papote adds the header (**recommended**) |
|---|---|---|
| Exfiltration | the component holds a bearer token, valid ~1 h from anywhere; one bug or a malicious plugin with any other network item can send it out | the token never enters the component; it is sent only to the provider's API hosts, over TLS |
| Precedent | the WIT `secrets.read`, marked "for code that must hold the value" | `secret:` header references, resolved in `network.rs` (SDK `http.rs` design, option c) |
| Refresh / 401 | the plugin must handle expiry | Papote refreshes; a 401 marks the token stale |
| Audit | one read logged; its uses are invisible | every request is logged with the account, host and path |
| Cost | none for the plugin | HTTP only: IMAP/SMTP `XOAUTH2` cannot use it (Gmail API and Graph can) |

The reference reuses the existing form: `Authorization: Bearer account:google/me@gmail.com`.
`plugin::secrets::header_reference` generalises to the prefixes `secret:` and `account:`. In
`papote-plugin-runner/src/network.rs`, a request carrying an `account:` reference is sent only
when all of these hold:
1. It uses TLS (an account reference is never sent in clear, not even to loopback) and its
   host is **exactly** one of the provider's `api_hosts`. This is checked on each hop: the SDK
   already makes each redirect a new request and drops credentials across origins.
2. The plugin's Granted list in this workspace holds `account:<provider>/<key>`. If not, the
   broker asks (`ask_grant`), as it does for a secret.
3. The runner asks the core `account.token { account, host }`. The core checks the grant again
   from the record, reads the store, refreshes, and answers the token and its expiry. The
   header is set `sensitive`.
4. The account grant implies reaching its `api_hosts` **for requests carrying the reference**.
   Any other request to those hosts still needs a `network:` item.
5. A `401` answer is reported to the core (`account.rejected { account }`, no token), which
   marks the token stale. The SDK retries a `Get` once. A `Post` is retried by the plugin: its
   body was consumed.

**A token is never wider than the plugin's grant.** The account's own access token carries
every scope the account was given, by any plugin, so it is never handed to a plugin:
- **A provider that narrows** (`narrows` in the catalogue: Google; Microsoft is off until a real
  tenant shows that a Graph token carries only the scopes asked, so it is handled as Meta) is asked for a
  token of the grant's scopes only, by a refresh with `scope=<the grant's scopes>` (RFC 6749
  § 6: a subset of those granted). The narrowed token is cached in memory per (account, scope
  set), apart from the account's own. A rotated refresh token in the answer stands for the
  whole account and is saved before the token is used. An answer whose `scope` holds a scope
  above small that was not asked is not used (`unavailable`): the provider did not narrow.
- **A provider that cannot** (Meta: no refresh, one long-lived token) gives the account's one
  token. Its grants are therefore sized and recorded by the account's **actual** scopes, not
  only the declared ones (the card shows them all), and the token is refused
  (`account-not-granted`) while the account holds a scope the grant does not cover: when the
  account gains scopes, the runner asks again and the person sees a new card.

An account whose scopes do not cover the plugin's grant is `missing-scopes`. A finer check (an
API path mapped to its scope) is not attempted.

The person's Blocked `network:` items are checked first: an account grant never implies a host
the person blocked for that plugin (the core refuses the token, `host-not-allowed`). A `401`
forces at most one renewal per account every 30 s, and the runner reports at most one per
account in that time. While the experimental `connectedAccounts` flag is off, every `account.*`
request of a plugin is refused `unavailable`.

**Native (power) backends** run with no sandbox, so injection cannot be enforced for them.
They send `account.token { account }`, answered under the same rules as `secret.read`
(`papote-plugin-host/src/requests_secret.rs`): the grant recorded in their workspace, one
Activity row per read, never the value. Wasm components get no token in PR 1 (§10 Q4).

### 5.5 Host API
A new WIT interface `accounts` in `plugin.wit`, in the family style. It is added to the world
without bumping the package, as the file's rule allows:

```text
interface accounts {
  /// `account.list` {} -> { accounts: [{ account, provider, label, scopes, status }] }:
  ///   only the accounts granted to this plugin in its workspace.
  /// `account.ensure` { provider, scopes, why? } -> { account }: while serving a tool call
  ///   or the person's view, raises the card of §5.3 (with Connect); refused otherwise.
  /// `account.token` { account }: refused for a component ("use the reference in the
  ///   Authorization header"); answered for a native backend only.
  request: func(method: string, params: string) -> result<string, string>;
}
```

The core sends `account.changed { account, status }` to the running processes granted the
account, like `secret.changed` (`secret_changed.rs`). The SDK gets `accounts::list`,
`accounts::ensure` and `Get/Post::account("google/me@gmail.com")`, which writes the header.

Refusals start with `refused by the Papote sandbox: ` and end with one of these codes the
plugin can test: `account-not-granted`, `account-missing`, `needs-sign-in`,
`missing-scopes: <names>`, `store-locked`, `host-not-allowed`, `unavailable`.

### 5.6 Agent tools
No new core tool in PR 1. `papote.request_permission` accepts
`account:<provider>` with `scopes` and shows the card of §5.3. `papote.list_permissions`
reports account grants with their scopes. An agent never sees a token or a client secret, and
cannot start a sign-in without the person's press.

## 6. Storage

| What | Where | Key / shape |
|---|---|---|
| Tokens | secret store | `secret:account/<account id>.oauth`: the generalised `OAuthTokens` JSON (access, refresh, expiry, scopes, scopes wanted, issuer, token endpoint, client id, `client: Shipped/Own`, `subject`) |
| The person's client secret | secret store | `secret:account/<provider>.client-secret` |
| Accounts (not secret) | SQLite (`papote-store-sqlite`), app-wide like links | `accounts(id, provider, key, label, subject, scopes, scopes_wanted, status, status_words, expires_at, connected_at, refreshed_at, client)` |
| The person's client id | SQLite, `account_clients(provider, client_id, has_secret)` | a client id is not secret |
| Grants | the plugin's Granted list per workspace (existing record) | `account:<provider>/<key>` + scopes |

- The owner `account` is added to `RESERVED_IDS` (`plugin/names.rs`), as `mcp` is, so no plugin
  can declare, read or set these keys. A secret id cannot hold `@`, so the store key uses an
  opaque typed `AccountId` (`ac_<base32>`, per the prefixed-id rule) and never the email.
- Settings lists accounts while the store is locked, because metadata is in SQLite. Statuses
  are as last known, plus "locked".
- Never logged: the blob is `SecretText` throughout, and its `Debug` is redacted. The runner's
  header is `sensitive`. Activity logs the account, the host and the path without the query,
  never a token. `with_hidden_parts` already extracts an `OAuthTokens` blob's tokens from any
  store value, so account tokens join the values cleaned from server and plugin words that
  reach a model. Error words from the token endpoint go through `hide_secrets` as today.

## 7. Server methods, types and Settings

The methods live in `papote-server/src/account_methods.rs`. Every change is published on the
topic `accounts` as a snapshot (`set ["accounts"]` whole), like `mcpLinks`.

| Method | Params | Result |
|---|---|---|
| `accounts.list` | `{}` | `AccountsSnapshot { providers: [ProviderView], accounts: [AccountView] }` |
| `accounts.connect` | `{ provider, scopes?, account? }` | `{ address }` |
| `accounts.cancelConnect` | `{ provider }` | `{}` |
| `accounts.signOut` | `{ account, revoke }` | `{ revoked: bool, words? }` |
| `accounts.setClient` | `{ provider, clientId, clientSecret? }` | `ProviderView` |
| `accounts.clearClient` | `{ provider }` | `ProviderView` |
| `accounts.grants` | `{ account }` | `[{ workspace, plugin, scopes }]` |

ts-rs types, generated into `bindings/`: `ProviderView { id, name, ownClient: bool,
needsOwnClient: bool, scopes: [ScopeView] }`, `AccountView { id, provider, key, label, scopes,
scopesWanted, status: AccountStatus, words?, expiresAt? }`,
`AccountStatus = ready | needsSignIn | missingScopes | expiresSoon | connecting`,
`AccountsRefusal = locked | failed | wrongAccount | needsOwnClient`, and the params and
results above. A refusal is `-32002` with `AccountsRefusalData`. `locked` reuses the
secrets' words, so the shell's usual Unlock shows.

**Settings › Connected accounts** (ts-engineer), under Secrets: one group per provider with
its accounts. Each account row shows the label, status, scopes and which plugins use it.
Its actions are **Reconnect**, **Sign out** (with a "also revoke at <provider>" box, ticked)
and **Used by**. Each provider has **Connect** and an **Advanced** fold with the person's own
client id (and secret where needed), which takes precedence over Papote's. Meta reads "needs
your own app" until one is set.

## 8. Security analysis

| Threat | Mitigation |
|---|---|
| Malicious or compromised plugin steals tokens | No refresh token ever leaves the core. An access token is never in a component (§5.4) and is sent only to catalogue API hosts over TLS, re-checked at each hop, never to a host the plugin's Blocked list covers. Native backends are trusted by design (power), yet are logged per read |
| Plugin uses an account it was not given | The grant is checked twice, in the runner and again in the core from the record. It is per workspace and per account. Blocked lists accept `account:*`. With `connectedAccounts` off, no plugin reaches any account. `account.ensure` tells a plugin nothing of accounts it was not granted, not even whether none or several are connected |
| Plugin uses scopes another plugin was granted | The token a plugin gets carries only its grant's scopes: narrowed by a scoped refresh where the provider allows it (Google); where it cannot or is unverified (Meta, Microsoft), the grant is sized by the account's actual scopes and asked again when the account gains some (§5.4) |
| Scope creep | Scopes are recorded on the grant. More scopes mean a new card, and at the provider a new consent the person sees. Sizes come from the catalogue; an unlisted scope is large |
| A directory claims someone's address (a Microsoft tenant sets `mail` / `userPrincipalName`) | The address is shown and used as the key, never taken as verified. An account is its provider's subject: a connect finds an account by subject only (another subject with the same address gets a key of its own), and a reconnect whose subject differs saves nothing |
| Token kept or served after Lock | A read under way when the store is locked neither caches nor serves what it got (a generation counter bumped by Lock); a token in memory is served only while the store is unlocked |
| A plugin makes Papote refresh in a loop | A `401` forces at most one renewal per account every 30 s; the runner sends at most one report per account in that time |
| Data exfiltration through granted API (read mail, then send it elsewhere) | Read-mail and write scopes are large, so they always need the person's card. Sending elsewhere needs a separate `network:` item. Every request is in Activity |
| Redirect / code interception | Loopback on `127.0.0.1` with an OS-chosen port, bound before the address is built; exact `Host` check; one callback; 5-minute limit. PKCE `S256` makes an intercepted code useless. `state` is compared byte for byte. No custom URI scheme |
| Consent phishing (an agent or plugin tricks the person into granting) | Only the person's press starts a sign-in. Card words come from the catalogue. The provider's own consent screen shows the scopes. The subject check stops a sign-in from silently swapping accounts |
| Token leak through logs, errors or model context | `SecretText` everywhere, redacted `Debug`, `sensitive` headers, `hide_secrets` on server words, tokens in `values_to_hide` |
| Malicious override client (a typed client id pointing to someone else's app) | Only the person can set it, in Settings: no method takes it from an agent or a plugin. Endpoints are fixed per provider and cannot be overridden in PR 1 |
| Stolen disk | The secret store is encrypted, with its key in the OS vault or under a master password, as today. Lock clears cached tokens |
| Provider-side revocation unseen | The refresh fails, so the account turns `needsSignIn` and plugins get `needs-sign-in`; nothing retries in a loop |

## 9. How the work splits

**PR 1 (this feature): connection, storage, plugin access.** In commit order:
1. Extract `papote-oauth` and `papote-core::oauth`, with no change in behaviour; the MCP tests
   pass unchanged.
2. `papote-core::accounts`: catalogue (Google, Microsoft, Meta with its own app only), `AccountId`,
   `ProviderId`, `AccountKey`, `AccountStore` port, `AccountService` (token rules, single-flight
   refresh, statuses) and `ConnectDesk`, tested with fakes.
3. Adapters: SQLite `accounts` tables; `papote-accounts` (or a module of `papote-oauth`) for
   identity and revoke calls. Tests run against a fake provider on loopback
   (`OAuthNet::for_tests`).
4. `account_methods.rs`, the topic and the ts-rs bindings; the Settings section (ts-engineer).
5. Permission kind `account`: parse, request with `scopes` and `optional`, sizes, grant record,
   card words, `request_permission`.
6. Host and runner: `account.token`/`account.list`/`account.ensure`, header injection in
   `network.rs`, `account.changed`, WIT `accounts`, SDK helpers, the test plugin exercising
   it.
7. Docs: `permissions.md`, `plugin_authoring.md`, the wiki page *Connected accounts*.

Later:
- **PR 2**: GitHub and Slack (Slack needs an https redirect: to verify), generic OIDC by
  discovery, providers the person defines.
- **PR 3**: a mail plugin (Gmail API, Graph). **PR 4**: calendar. **PR 5**: social (Meta Pages,
  Instagram).
- **PR 6**: Microsoft audiences beyond Graph (several access tokens per blob).
- **PR 7**, if needed: an opt-in token hand-out to wasm, sized large, for IMAP/SMTP
  `XOAUTH2`.

## 10. Open questions

Decided by the person (2026-12-17):
- **Q1 Meta**: offered in PR 1 with the person's own app only.
- **Q3 Scopes**: all or nothing. The card lists the plugin's declared scopes in plain words with
  Allow and Deny only; no scope can be unticked (the card mockup drops its checkboxes).
- **Q6 Sign-out**: removes the account's grants in every workspace.
- **Q4 Token hand-out**: none to wasm plugins, ever: Papote swaps the `account:` reference for
  the token in the request header (§5.4). IMAP/SMTP mail is out of scope.
- **Q5 Account key**: the verified email.
- **Q7 Network**: an account grant implies its API hosts for requests carrying the reference.
- **Q8 Release**: built now, behind Settings › Experimental.

1. **Meta**: Papote cannot ship an app secret, and Meta's token exchange needs one. Should PR 1
   offer Meta with the person's own app only (recommended), or leave Meta out until a later PR?
   Meta's App Review also gates most page and Instagram permissions.
2. **Shipped clients**: who owns the Google Cloud project, the Entra registration and the Meta
   app, and under which publisher name? Google's Gmail scopes are *restricted*. A shipped
   client needs Google verification and a yearly security assessment. Until then the person
   sees an "unverified app" screen, there is a 100-user cap, and refresh tokens last 7 days
   while the app is in *Testing*.
3. **Scopes in the item**: an attribute of the grant (recommended, as proposed), or one item
   per scope (`account:google/me@gmail.com/gmail.send`)? One item per scope reuses the size
   rows and Blocked lists as they are, but puts several lines on a card.
4. **Wasm token hand-out**: none in PR 1 (recommended), or allowed behind a large item for
   protocols that cannot carry an injected header (IMAP/SMTP)?
5. **Account key**: the verified email (readable on cards, recommended), or an opaque id shown
   with its label?
6. **Sign-out**: remove the account's grants (recommended), or keep them for a reconnect?
7. **Network**: should an account grant imply its API hosts for requests carrying the
   reference (recommended), or need explicit `network:` items as well?
8. **Release**: behind Settings › Experimental (like `mcpServers`) until a mail plugin uses
   it?
