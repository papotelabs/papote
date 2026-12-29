# Anthropic API plugin

For Papote's **Anthropic API** provider: Papote calls `api.anthropic.com` itself with an API key, billed per token. The **Claude** plugin (`plugins/claude`) is for the other one, Claude Code on a Claude subscription; the two show nothing in common but the status page, and there each keeps to its own part (Claude: every service; this plugin: the API).

## What it does

- Declares the secret `apiKey` (`secret:anthropic/apiKey`) and its `"type": "secret"` setting, so the person saves the key on the plugin's settings page. The provider (`crates/papote-provider-anthropic`) reads it first, then `ANTHROPIC_API_KEY`.
- `api.read`: first the core's `anthropic.status` (`papote_plugin_sdk::component::anthropic::status("{}")`, no permission), which says where the provider finds the key: `stored` (Papote's secret store, which wins), `env` (`ANTHROPIC_API_KEY`), `locked` (store locked, variable unset) or `missing`; never the key. The answer's `apiKey` is that word, or `unknown` when the core could not say. Then, only for a key in the store (or an unknown place), `GET https://api.anthropic.com/v1/models?limit=100` with `x-api-key: secret:anthropic/apiKey`. The runner resolves the reference in the header from the secret store alone; the component never holds the key. The reply says whether the API accepts the key, the body gives the models, the headers the rate limits (`anthropic-ratelimit-{requests,tokens,input-tokens,output-tokens}-{limit,remaining,reset}`).
- `status.read`: `https://status.claude.com/api/v2/summary.json`, keeping the overall indicator, the services named as the API, and the open incidents that touch them.
- `secret.changed` for `apiKey` drops the shared answer and sends the views the event `key`.

A key that comes only from `ANTHROPIC_API_KEY` shows as **Key from ANTHROPIC_API_KEY** (state `environment`). The reference resolves only from the secret store, so the plugin sends no request then: the tab and the panel say plainly that the models and the rate limits need the key saved in Papote's secret store, with no error.

With no key found the state is **No key found**, drawn as a warning in the words every provider tab shares (`setUpBadge` of `@papote/plugin/provider`), and the panel says where to set the key, with a link to this plugin's settings. The panel's **API status** heading, pill and link to status.claude.com are laid out as the other providers' **Services**.

## Layout

- `backend/`: the Rust component (`api.rs`, `rate_limits.rs`, `service_status.rs`, `plugin.rs`; tests in `tests.rs`).
- `views/`: the tab (`anthropic.ts`) and the Dashboard panel (`panel.ts`), with `draw.ts`, `model.ts`, `strings.ts`.
- `shared/types.ts`: the answers and their checks. `test/`: vitest against the common fake shell.

## Build and test

`pnpm build` (views with esbuild, then the component), `pnpm typecheck`, `pnpm test` (vitest, `cargo fmt --check`, `cargo test`), `pnpm lint` (clippy).
