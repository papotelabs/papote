# Secrets

A secret is a token, key or password a plugin needs, which the person types in Settings and Papote keeps encrypted. It reaches the plugin that declared it at the moment of a call, and never an agent or another plugin.

**Checked against the code on 2026-12-18.**

## What a secret is

- A plugin declares it as a `secret:<id>` item, with a `label` and a `why`, in its manifest's `permissions` list, as Git's [plugin.json](file:plugins/git/plugin.json) does; a plugin setting of type `secret` must be declared there too ([schema.rs](file:crates/papote-core/src/plugin/settings/schema.rs)). Settings lists the declared secrets and the person gives each a value; `secrets.set` refuses an id that is not declared, an empty value and one over 64 KiB.
- The store is the person's, not a workspace's. A value is kept under `secret:<plugin id>/<secret id>` ([mod.rs](file:crates/papote-core/src/secret_store/mod.rs)). The owner `mcp` is the credentials of an outside MCP link, not a plugin.
- A setting of type `secret` is never kept in the plugin's settings: it goes to the store only.
- The `secret:<id>` item in the plugin's grant is what a read is checked against ([[Plugin grants]]).

## Where it is kept

| Part | Rule |
|---|---|
| File | One file, `secrets.json`, in the server's data folder; writes are atomic ([lib.rs](file:crates/papote-secret-store/src/lib.rs)) |
| Encryption | Values and their names are sealed with XChaCha20-Poly1305 under a random 32-byte file key; the file holds neither in clear ([envelope.rs](file:crates/papote-secret-store/src/envelope.rs)) |
| Key in the OS vault | The default when a vault answers (Credential Manager, Keychain, Secret Service): the store opens by itself ([vault.rs](file:crates/papote-secret-store/src/vault.rs)) |
| Key under a master password | At least 8 characters, stretched with Argon2id (64 MiB, 3 passes). Chosen by the person, or the only way where there is no vault |
| Change of mode or password | Draws a new file key and seals the values again; a file asking Argon2 for more than 1 GiB, 10 passes or 16 lanes is reported unreadable |

## Locking

- In password mode the store is locked from the start until the person unlocks it in Settings; **Lock** locks it again. In vault mode there is no lock.
- A read while locked gets a **locked** answer, never "not set". The core raises a notice offering **Unlock** (at most once a minute per workspace), and a tool call during which a read was answered locked ends with `failure: "secretStoreLocked"`.
- The file's key may be missing from the vault, or the vault unreachable: the status carries a `problem` and no read succeeds ([service.rs](file:crates/papote-core/src/secret_store/service.rs)).

## Who can read a value

| Reader | Can it? |
|---|---|
| The plugin that declared the secret | Yes, at the call that needs it, through `secret.read` or a `secret:` reference, for an id its recorded grant declares |
| Another plugin | No: a reference to another plugin's secret is refused before anything is asked ([secrets.rs](file:crates/papote-core/src/plugin/secrets.rs)) |
| An agent | No tool returns a value. `papote.show_secret` shows a card to the person and tells the agent only that it was shown ([show_secret.rs](file:crates/papote-core/src/show_secret.rs)) |
| The client | Names and whether each is set, on the topic `secrets`; a value only when the person presses **Show** or **Copy** (`secrets.reveal`, `secrets.revealSetting`) |

A secret an update stops declaring keeps its value but reads as not set. An undeclared id for the plugin's own secret is a missing grant item: the runner asks the core, which can let the person allow it ([[Plugin grants#An item missing at run time]]).

## How a value reaches a call

```mermaid
flowchart LR
  P[Plugin] -->|"secret:id or secret.read"| R[Runner or native backend]
  R -->|secret.read| C[Core: grant check]
  C --> S[(Store)]
  S -->|value| C
  C -->|"value, logged in Activity"| R
```

| Plugin | How |
|---|---|
| Wasm | The runner resolves a `secret:<plugin id>/<id>` header value (alone or after `Bearer`, `token` or `Basic`) or a program's `env` value, so the component never holds it; a request in clear carrying one goes only to this machine's loopback ([network.rs](file:crates/papote-plugin-runner/src/network.rs)). Code that needs the value itself calls `papote:plugin/secrets` `read` |
| Native (power) | The backend sends `secret.read { id }` and gets `{ value }`; the id is checked at each request against the grant of its workspace, and the host logs every read in Activity ([requests_secret.rs](file:crates/papote-plugin-host/src/requests_secret.rs)) |

Every read asks the core: nothing is cached or handed over in bulk. After a set or a clear, a running plugin process is sent `secret.changed { id, set }`, never the value, so a native backend should not keep one.

## What keeps it out of sight

- A value is a `SecretText`, whose `Debug` prints `‹redacted›`; errors of the store carry no value, key or password.
- Activity records a read by its id and outcome, never the value.
- A plugin's process starts with an allow-listed environment, so a token in the person's shell does not reach it ([native_env.rs](file:crates/papote-plugin-host/src/native_env.rs)).
- A conversation export and the window console are cleaned of secret-looking keys and token-shaped text ([secret_text.rs](file:crates/papote-core/src/secret_text.rs), [redact.rs](file:crates/papote-core/src/export/redact.rs)). This is best effort; a secret in an unknown shape goes through.
- An MCP link's tokens are hidden (`‹hidden›`) from an error's words and a tool result when any stored value of 6 or more characters appears in them ([secrets.rs](file:crates/papote-core/src/link/secrets.rs)).

## Removing a value

The person clears it in Settings (`secrets.clear`); an agent can ask Papote to clear one with `papote.set_security_settings`, which never reads it ([security_settings.rs](file:crates/papote-core/src/security_settings.rs)). The value is removed and saved, every window follows, and the plugin's running processes hear `secret.changed` with `set: false`.
