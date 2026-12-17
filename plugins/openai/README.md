# OpenAI plugin

Shows the state of Papote's OpenAI provider and of OpenAI's services. Its OpenAI tab has three sections: OpenAI provider (its state, whether an API key is set and where it comes from, never the key), Models, and Service status (from status.openai.com, the plugin's one network grant). A **Status** panel for the Dashboard shows the services that are not operational and the provider's state.

The provider's part comes from the runner's `providers.status` import (`papote:plugin@0.1.0`, open to every plugin, no permission item): the backend asks `{ "id": "openai" }`, or `{ "id": "openai", "refresh": true }` on **Look again** (Papote runs its providers' Detect first, at most every 10 s), and reads `{ "provider": <the OpenAI row of providers.list, or null> }` (see `backend/src/provider.rs`). When the answer is `null`, the tab says Papote lists no OpenAI provider and points to Settings › Providers & models. Only `id`, `label`, `state`, `detail`, `problem`, `models[].id`/`label` and `key.variable`/`variableSet`/`saved` reach the views.

Build with `pnpm build` in this folder; test with `pnpm test` (vitest, then `cargo fmt --check` and `cargo test` on `backend/`).
