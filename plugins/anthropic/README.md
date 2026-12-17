# Anthropic API plugin

For Papote's **Anthropic API** provider: Papote calls `api.anthropic.com` itself with an API key, billed per token. The **Claude** plugin (`plugins/claude`) is for the other one, Claude Code on a Claude subscription; the two show nothing in common but the status page, and there each keeps to its own part (Claude: every service; this plugin: the API).

## What it does

- Declares the secret `apiKey` (`secret:anthropic/apiKey`) and its `"type": "secret"` setting, so the person saves the key on the plugin's settings page. The provider (`crates/papote-provider-anthropic`) reads it first, then `ANTHROPIC_API_KEY`.
- `api.read`: `GET https://api.anthropic.com/v1/models?limit=100` with `x-api-key: secret:anthropic/apiKey`. The runner resolves the reference in the header; the component never holds the key. The outcome says where the key stands (`stored`, `missing`, `locked`; accepted or refused), the body gives the models, the headers the rate limits (`anthropic-ratelimit-{requests,tokens,input-tokens,output-tokens}-{limit,remaining,reset}`).
- `status.read`: `https://status.claude.com/api/v2/summary.json`, keeping the overall indicator, the services named as the API, and the open incidents that touch them.
- `secret.changed` for `apiKey` drops the shared answer and sends the views the event `key`.

A wasm component cannot see Papote's environment, so a key that comes only from `ANTHROPIC_API_KEY` shows as "not configured in Papote", and the tab says so and links to Settings › Providers & models.

## Layout

- `backend/`: the Rust component (`api.rs`, `rate_limits.rs`, `service_status.rs`, `plugin.rs`; tests in `tests.rs`).
- `views/`: the tab (`anthropic.ts`) and the Dashboard panel (`panel.ts`), with `draw.ts`, `model.ts`, `strings.ts`.
- `shared/types.ts`: the answers and their checks. `test/`: vitest against the common fake shell.

## Build and test

`pnpm build` (views with esbuild, then the component), `pnpm typecheck`, `pnpm test` (vitest, `cargo fmt --check`, `cargo test`), `pnpm lint` (clippy).
