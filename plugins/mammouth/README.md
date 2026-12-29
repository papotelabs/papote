# Mammouth plugin

Goes with Papote's Mammouth provider (mammouth.ai: one API key for several vendors' models, at `https://api.mammouth.ai/v1`). Its Mammouth tab shows the provider as Papote last detected it: its state and what is wrong, where its API key was found, the models (table: Model, Id, Input, Output; the Id is the model id in code text) with their prices in US dollars per million tokens (where Papote's price table has them), the tier mapping, and a link to Mammouth's API docs. Refresh runs the providers' Detect again. Its Dashboard panel shows the state, whether a key was found, the model count and the default model.

- **API key**: the plugin declares the secret `apiKey` (`secret:mammouth/apiKey`) as a `"type": "secret"` setting, so the person types the key in the plugin's settings; the provider reads `MAMMOUTH_API_KEY` first, else that secret. The plugin never reads the key: the core's `provider.status` says only where it was found. Keys come from `https://mammouth.ai/app/account/settings/api`; API credits are separate from the chat subscription.
- **No status page**: none could be found for Mammouth (status.mammouth.ai does not resolve), so the tab shows none.
- **Tab place**: the shell orders plugin tabs by plugin id, so Mammouth sits just before Mistral. A new workspace gets no bundled plugin, so the tab shows only once the person adds the plugin and turns on **Show the tab** in its settings (off by default: the Dashboard panel shows the essentials).

The views are thin: `views/plugin.ts` says what the plugin is (its id, its key's variable, its links and its own words), and the tab and the panel themselves are the ones the key-based provider plugins share, `@papote/plugin-common/keyed` (`packages/plugin-common/src/keyed`), bundled into `dist/views` by esbuild and tested here.

Build with `pnpm build` (views by esbuild, the backend for `wasm32-wasip2`); `pnpm test` runs vitest, `cargo fmt --check` and `cargo test`.
