# Secrets

How Papote keeps secrets and who may read them.

## What counts
- Provider API keys (Ollama needs none, [[Providers]]). The Anthropic key is read from the `ANTHROPIC_API_KEY` environment variable ([[Backend design#Starting the sidecar]]).
- Connector credentials: tokens, connection strings, OAuth tokens.
- A plugin's settings of type `secret` and the secrets it declares.

## Rules
- **The core owns the store.** Others hold a reference, `secret:<plugin id>/<secret id>`, declared in the plugin's `permissions.secrets` ([[Plugin manifest#7. Permissions]]); the person sees them when adding the plugin. A secret exists only if its plugin declared it; a reference to an undeclared or another plugin's secret is refused, and `secret:workspace/<id>` is refused.
- Values never appear in settings, manifests, conversations, LLM history or logs. The shell sees **names, never values**. A `secret` setting is kept in the store, never in `.papote/settings/<id>.json`; it is written through `secrets.set`, and `plugin.settings.set` refuses it ([[Plugin manifest#Stored values]]).
- **Agents never see a value**: tools use references, and the secret card shows it to the person ([[Core tools and cards#secret]]).
- The plugin host strips inherited variables that look like secrets from plugin processes ([[Plugin runtime]]).

## How a plugin uses one
The runner, which is trusted code, resolves them ([[Plugin sandbox#papote:secrets]]):
- **By reference (preferred):** a `wasi:http` header value, or an `env` value of a program run, written `secret:<plugin id>/<secret id>`, is replaced by the runner. **The plugin never sees the value.**
- **By read:** `secret.read` for a plugin whose own code needs the value, such as an in-process database driver. The host answers from the recorded grant, and **every read is logged** (never the value).
- **A native backend** (no sandbox, power plugins only) gets its declared secrets at call time and should not keep them.

## The store
`papote-secret-store` (`file.rs`, `envelope.rs`, `vault.rs`, `state.rs`) implements the interface held in `papote-core` (`secret_store/mod.rs`: `SecretStore`; the rules in `SecretService`, `service.rs`). One store interface, so a hosted store can drop in.

- **One file**, `<app data>/secrets.json`. Values **and names** are encrypted with XChaCha20-Poly1305; writes are atomic.
- **The file key** is in the **OS vault** by default (the `keyring` crate: Credential Manager, Keychain, Secret Service), or **wrapped by a master password** through Argon2id (64 MiB, 3 passes), chosen by the person or forced where there is no vault. A master password needs at least 8 characters. Every mode or password change draws a new file key.
- **Password mode locks the store** after Papote starts, until the person unlocks it. A read while it is locked (`secret.read`, a `secret:` reference, `show_secret`) gets a distinct **locked** answer, never "unset": the runner's request gets an error saying so, a tool gets its own error, and the core raises a `notice` with `secretStoreLocked: true`, at most once a minute per workspace, saved in the bell. A failed tool-result block carries `failure: "secretStoreLocked"`: `show_secret` sets it, and the host sets it on a plugin call during which a secret read was answered locked (a call queued behind another call to the same plugin may be marked for the other call's read).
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

The topic `secrets` has the snapshot `{ status, set }`. Types in `bindings/`: `SecretKeyMode` (`vault` or `password`), `SecretStoreStatus`, `SecretStoreProblem`, `PluginSecret`, `PluginSecrets`, `SecretsSnapshot`, `SecretsRefusalData`, `SecretOutcome`, `SecretRevealAction`.

## The shell
Code under `shell/src/`: `ui/settings/Secrets.tsx`, `SecretsForms.tsx`, `SecretSetting.tsx`, `ui/cards/SecretCard.tsx`, `state/secretReveal.ts`, `state/secretRules.ts`. Mockups: [papote/generic#settings-secrets](../../../.papote/design/papote/generic/settings-secrets.html), [papote/generic#plugin-settings](../../../.papote/design/papote/generic/plugin-settings.html), [papote/generic#core-cards](../../../.papote/design/papote/generic/core-cards.html).

- **Settings › Secrets** (`/settings/secrets`): the mode, **Unlock**, **Lock**, set and change the master password, **Switch to the vault** ("The OS vault").
- **The unlock prompt** opens from Settings, from the locked toast or bell entry, and from the locked line under a failed call.
- **A secret setting** on a plugin's settings page: **Set…**, **Replace…**, **Clear**, **Unlock…** while locked.
- **The secret card**: **Show** hides after 30 s, or on Hide, leaving or losing focus. **Copy** clears the clipboard after 30 s if it still holds the value: the shell keeps only a SHA-256 digest of the copied value to compare, clears anyway if the clipboard cannot be read, and the clear outlives the card.
