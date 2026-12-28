# OpenAI plugin

Goes with Papote's OpenAI provider (crate `papote-provider-openai`), which runs conversations on OpenAI's API.

- **API key**: the plugin declares the secret `apiKey` (`secret:openai/apiKey`) as a `"type": "secret"` setting, so the person types the key in the plugin's settings; the provider reads `OPENAI_API_KEY` first, else that secret. The plugin never reads the key.
- **OpenAI tab**: the provider's state, detail and problem, where the key was found (or where to set it), a key OpenAI refused (`problem: "bad-key"`) apart from a missing one with where to replace it, the models (from OpenAI's API or the built-in list, which also stands in when the list could not be read) with their prices in US dollars per million tokens (Not known where Papote has none), the tier mapping, when it was last detected, **Refresh** (the providers' Detect, at most one per 10 s), and a link to status.openai.com.
- **Tab place**: the shell groups the provider plugins' tabs where the first of them sorts and orders them by plugin id, so OpenAI sits just after Mistral. A new workspace gets no bundled plugin, so the tab shows only once the person adds the plugin (it is experimental: the Marketplace lists it while "Experimental plugins" is on) and turns on **Show the tab** in its settings (off by default: the Dashboard panel shows the essentials).
- **Dashboard panel** `openai.status`: state, key found, refused or missing (with where to set or replace it), model count, default model (the balanced tier's).

The backend (`backend/`, a wasm component on `papote-plugin-sdk`) has one handler, `status.read { refresh? }`, which passes on the core's `provider.status`; the core answers it only to the plugin whose id is `openai`. No network, file, program or tool.

The views are thin: `views/plugin.ts` says what the plugin is (its id, its key's variable, its links and its own words), and the tab and the panel themselves are the ones the key-based provider plugins share, `@papote/plugin-common/keyed` (`packages/plugin-common/src/keyed`), bundled into `dist/views` by esbuild and tested here.

Build: `pnpm build` here (views with esbuild, then `scripts/build-backend.mjs`); tests: `pnpm test` (vitest, then `cargo fmt --check` and `cargo test` of the backend).
