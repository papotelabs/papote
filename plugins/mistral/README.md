# Mistral plugin

Goes with Papote's Mistral provider (crate `papote-provider-mistral`), which runs conversations on Mistral's API.

- **API key**: the plugin declares the secret `apiKey` (`secret:mistral/apiKey`) as a `"type": "secret"` setting, so the person types the key in the plugin's settings; the provider reads `MISTRAL_API_KEY` first, else that secret. The plugin never reads the key.
- **Mistral tab**, hidden until **Show the tab** is on in the plugin's settings: the provider's state, detail and problem, where the key was found (or where to set it), a key Mistral refused (`problem: "bad-key"`) apart from a missing one with where to replace it, the models (from Mistral's API or the built-in list, which also stands in when the list could not be read) with their prices in US dollars per million tokens (Not known where Papote has none), the tier mapping, when it was last detected, **Refresh** (the providers' Detect, at most one per 10 s), and a link to status.mistral.ai.
- **Dashboard panel** `mistral.status`: state, key found, refused or missing (with where to set or replace it), model count, default model (the balanced tier's).

The backend (`backend/`, a wasm component on `papote-plugin-sdk`) has one handler, `status.read { refresh? }`, which passes on the core's `provider.status`; the core answers it only to the plugin whose id is `mistral`. No network, file, program or tool.

The views are thin: `views/plugin.ts` says what the plugin is (its id, its key's variable, its links and its own words), and the tab and the panel themselves are the ones the key-based provider plugins share, `@papote/plugin-common/keyed` (`packages/plugin-common/src/keyed`), bundled into `dist/views` by esbuild and tested here.

Build: `pnpm build` here (views with esbuild, then `scripts/build-backend.mjs`); tests: `pnpm test` (vitest, then `cargo fmt --check` and `cargo test` of the backend).
