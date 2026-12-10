# Secrets

How Papote keeps secrets and who may read them.

## What counts
- Provider API keys (Ollama needs none, [[Providers]]). The Anthropic key is read from the `ANTHROPIC_API_KEY` environment variable ([[Backend design#Starting the sidecar]]).
- Connector credentials: tokens, connection strings, OAuth tokens.
- A plugin's settings of type `secret` and the secrets it declares.
- **The credentials of an MCP link** *(built 2026-12-08)*: a bearer token, a header value, or the OAuth tokens of a link to an outside MCP server, kept under the owner `mcp` as `secret:mcp/<link id>.token`, `.header` or `.oauth`. The `.oauth` value is one JSON blob (`OAuthTokens`, `crates/papote-core/src/link/oauth.rs`): `access_token`, `refresh_token`, `expires_at`, `scopes` (granted), `scopes_wanted` (named by a 403 since), `issuer`, `token_endpoint`, `client_id` and `resource`; the tokens are never printed, a corrupt blob reads as "not signed in", and a rotated refresh token is saved at once. A link has no manifest, so the owner and the link's kind name them rather than a declaration; they are shared by every workspace and cleared with the link. The owner `mcp` is reserved so no plugin takes it ([[External MCP servers#What a link is]]).

## Rules
- **The core owns the store.** Others hold a reference, `secret:<plugin id>/<secret id>`, declared in the plugin's `permissions.secrets` ([[Plugin manifest#7. Permissions]]); the person sees them when adding the plugin. A secret exists only if its plugin declared it; a reference to an undeclared or another plugin's secret is refused, and `secret:workspace/<id>` is refused. A secret an update stops declaring keeps its value in the store until the person clears it, but reads as **not set**: the core's read of it and its "is it set" check both answer as if there were no value (a `secret.read` or a `secret:` reference finds nothing), so the plugin cannot read what it no longer asks for.
- Values never appear in settings, manifests, conversations, LLM history or logs. The shell sees **names, never values**. A `secret` setting is kept in the store, never in `.papote/settings/<id>.json`; it is written through `secrets.set`, and `plugin.settings.set` refuses it ([[Plugin manifest#Stored values]]).
- **Agents never see a value**: tools use references, and the secret card shows it to the person ([[Core tools and cards#secret]]).
- The plugin host strips inherited variables that look like secrets from plugin processes ([[Plugin runtime]]).

## How an MCP link uses one
**Built 2026-12-08** (`link/secrets.rs`, `secret_store/links.rs`, `papote-mcp-client/src/auth.rs`); the rules of the link are on [[External MCP servers#Authentication]].
- **The port.** The core reaches a link's secrets through `LinkSecrets`, which `SecretService` implements: `get`, `put` (a value, or `None` to clear), `which_set` (names only), `values_to_hide` and `clear_all`. `put` refuses an empty value and one over `MAX_VALUE_BYTES`; a bearer token or header value must also be visible ASCII.
- **Read at each request, never cached.** The client reads the credential from the store every time it sends a request and keeps it nowhere, not on the connection or in the record, so a value cleared or replaced takes effect on the next request. The header is marked sensitive, so it is never printed.
- **Hidden from what a server says.** Every value in the store of **6 or more characters**, of any owner, is replaced by `‹hidden›` in an error's words and in the strings of a tool result, except the bytes of an image or a resource (`data`, `blob`). A shorter value is not hidden, since it would blank ordinary words. A value of a draft being tested is hidden too.
- **A locked store** answers every read, `which_set` and `put` with its own **locked** words, never "not set", and `values_to_hide` is empty (no value could have been sent). At a turn's start no notice is raised for a link whose server was not asked; a link with a cache is still offered and its calls fail with the locked text, `failure: "secretStoreLocked"`. The `mcp.*` methods and the `link-mcp` card's **Link** answer `-32002` with `SecretsRefusalData { reason: "locked" }`, so the shell offers its usual unlock. A locked **remove** removes nothing, so no secret is left without its link.
- **By name in the topic.** A change publishes the topic `secrets`, whose `set` lists a link's secrets by name under the owner `mcp` (`"mcp": ["acme.token"]`), as it lists a plugin's. The list of links shows only whether each is set (`token`, `header`, `oauth`), and `null` while the store is locked.

## How a plugin uses one
The runner, which is trusted code, resolves them ([[Plugin sandbox#papote:secrets]]):
- **By reference (preferred):** a `wasi:http` header value, or an `env` value of a program run, written `secret:<plugin id>/<secret id>`, is replaced by the runner. **The plugin never sees the value.**
- **By read:** `secret.read` for a plugin whose own code needs the value, such as an in-process database driver. The host answers from the recorded grant, and **every read is logged** (never the value).
- **A native backend** (no sandbox, power plugins only) *(built 2026-12-10)* sends the host `secret.read { id }` itself and is answered `{ value }` by the same rules as a runner (`crates/papote-plugin-host/src/requests_secret.rs`, one path for both):
  - only an id its recorded grant **in that workspace** declares, read at each request; another is refused `-32001` `the secret "<id>" is not declared in permissions.secrets`, before anything is read. A missing `id` is `-32602`.
  - a secret with no value, or one the manifest no longer declares (it reads as not set), is refused `-32001` `the secret "<id>" has no value: the person has not set it`.
  - a locked store is refused `-32001` with its own words (`… cannot be read: the secret store is locked; ask the person to unlock it`), never "no value"; the locked notice is raised, and a tool call during which it happened is marked `failure: "secretStoreLocked"`.
  - the host logs **every read** to Activity, since a native backend reports nothing itself: `interface: "secrets"`, the id as target, outcome `allowed`, `refused` (undeclared) or `failed` (with the refusal's words), never the value. A refusal is not marked `notGranted`: a native plugin's permissions are recorded, not enforced, so no card offers a grant ([[Plugin sandbox#Power plugins]]).
  - it should not keep a value: after a successful `secrets.set` or `secrets.clear` the core sends each running process of a plugin whose grant declares the id the notification `secret.changed { id, set }` (`SecretChangedParams`, `crates/papote-core/src/plugin/secrets.rs`; `set` is `true` after a set, `false` after a clear), never the value. A stopped plugin gets nothing and reads the secret at its next call. A wasm component receives it too: its runner forwards core messages ([[Plugin runtime#Protocol]]).

## The store
`papote-secret-store` (`file.rs`, `envelope.rs`, `vault.rs`, `state.rs`) implements the interface held in `papote-core` (`secret_store/mod.rs`: `SecretStore`; the rules in `SecretService`, `service.rs`). One store interface, so a hosted store can drop in.

- **One file**, `<app data>/secrets.json`. Values **and names** are encrypted with XChaCha20-Poly1305; writes are atomic. A change (a value set or cleared, a password set or changed, a switch to the vault) runs to its end in a task of its own that holds the store's state from its first read to its last write, so a request dropped half-way (the server drops a request when its connection closes) cannot leave memory and file apart. When the key moves from the vault to a password, the old vault key is deleted only after the new file is in use.
- **The file key** is in the **OS vault** by default (the `keyring` crate: Credential Manager, Keychain, Secret Service), or **wrapped by a master password** through Argon2id (64 MiB, 3 passes), chosen by the person or forced where there is no vault. A master password needs at least 8 characters. Every mode or password change draws a new file key. A file that asks Argon2 for more than 1 GiB of memory, 10 passes or 16 lanes is reported **unreadable** rather than run.
- **Password mode locks the store** after Papote starts, until the person unlocks it. A read while it is locked (`secret.read`, a `secret:` reference, `show_secret`) gets a distinct **locked** answer, never "unset": the runner's request gets an error saying so, a tool gets its own error, and the core raises a `notice` with `secretStoreLocked: true`, at most once a minute per workspace, saved in the bell. A failed tool-result block carries `failure: "secretStoreLocked"`: `show_secret` sets it, and the host sets it on a plugin call during which a secret read was answered locked (a call queued behind another call to the same plugin may be marked for the other call's read).
- **A vault store whose key is gone has no way out yet** (open point): the file says its key is in the OS vault, the vault answers but holds none (`VaultKeyMissing`: removed by hand, or the file came from another computer), and nothing in Papote replaces the file. The only way is to delete `secrets.json` by hand and set the secrets again; a "reset store" method, or `secrets.setPassword` with no current password replacing an unopenable file after a confirmation, is not decided.
- With **no vault and no file**, the status is *password, locked, not created*, and `secrets.set` is refused with `noPassword` until the person sets a password.

### Methods
All in [[Backend design#The methods]].

| Method | What it does |
|---|---|
| `secrets.status` | `SecretStoreStatus`: mode, locked or not, created or not, a problem if any |
| `secrets.unlock`, `secrets.lock` | Open the store with the master password; lock it again |
| `secrets.setPassword` | Set or change the master password |
| `secrets.useVault` | Move the key into the OS vault |
| `secrets.list` | A plugin's declared secrets and which are set: `PluginSecrets` |
| `secrets.set`, `secrets.clear` | Set or clear one value |
| `secrets.reveal { card, action: show\|copy }` | The only answer that holds a value, sent to the window on the press of **Show** or **Copy**. Records `SecretOutcome { shown, copied }` on the card and logs the access to Activity, never the value |
| `secrets.revealSetting { workspace, plugin, id }` | *(built 2026-12-10)* `SecretsRevealResult { value }`: a secret setting's value, to the window that pressed **Show** on the plugin's settings page (`secret_methods.rs`; the engine's `reveal_setting`, `engine/secret_reveal.rs`). Logs the access to Activity with the reason "shown in Settings", never the value. Refused `-32002` with `SecretsRefusalData`: `unavailable` for a plugin not added to that workspace, an id its grant does not declare, or no value; `locked` for a locked store. Only the shell sends it, on the person's press: no agent tool reaches it |

The topic `secrets` has the snapshot `{ status, set }`. Types in `bindings/`: `SecretKeyMode` (`vault` or `password`), `SecretStoreStatus`, `SecretStoreProblem`, `PluginSecret`, `PluginSecrets`, `SecretsSnapshot`, `SecretsRefusalData`, `SecretOutcome`, `SecretRevealAction`, `SecretsRevealParams`, `SecretsRevealSettingParams`, `SecretsRevealResult`, and `SecretChangedParams` (`{ id, set }`, the params of the core's `secret.changed` to a plugin).

## The shell
Code under `shell/src/`: `ui/settings/Secrets.tsx`, `SecretsForms.tsx`, `SecretSetting.tsx`, `ui/cards/SecretCard.tsx`, `state/secretReveal.ts`, `state/secretRules.ts`. Mockups: [papote/generic#settings-secrets](../../../.papote/design/papote/generic/settings-secrets.html), [papote/generic#plugin-settings](../../../.papote/design/papote/generic/plugin-settings.html), [papote/generic#core-cards](../../../.papote/design/papote/generic/core-cards.html).

- **Settings › Secrets** (`/settings/secrets`): the mode, **Unlock**, **Lock**, set and change the master password, **Switch to the vault** ("The OS vault").
- **The unlock prompt** opens from Settings, from the locked toast or bell entry, and from the locked line under a failed call.
- **A secret setting** on a plugin's settings page: **Set…**, **Replace…** and **Clear** go to the store (`secrets.set`, `secrets.clear`, never `plugin.settings.set`); **Show** beside Replace… (when set; *being built 2026-12-10*) asks `secrets.revealSetting { workspace, plugin, id }` and shows the value in place with the card's rules (`ui/secrets/revealWindow.ts`, shared with the card): hidden after 30 s, on Hide, on leaving the page, when Papote loses focus, and when the store locks or the secret is cleared. A locked store opens the unlock prompt; `unavailable` says the value cannot be shown. No Copy there (the method has no action, and Activity records it as shown). **Unlock…** while locked.
- **The secret card**: **Show** hides after 30 s, or on Hide, leaving or losing focus. **Copy** clears the clipboard after 30 s if it still holds the value: the shell keeps only a SHA-256 digest of the copied value to compare, clears anyway if the clipboard cannot be read, and the clear outlives the card.
