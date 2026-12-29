# Gemini plugin

Shows the state of the Google Gemini CLI (`gemini`) for people who chat through Papote's Gemini provider. Its Gemini tab, hidden until **Show the tab** is on in the plugin's settings, has four sections: Gemini CLI (found, version from `gemini --version`), Sign-in (from the files of `~/.gemini`), Quota (none reported) and Service status (Google Cloud's status feed). A Dashboard panel shows the services and the CLI in small.

## What it reads

- `gemini --version`, its one program (`program:gemini`, optional). The backend asks `programs::state` first and runs `gemini` only when it is ready, so a CLI that is not there raises no refusal: `cli.inspect` answers `state` `notGranted` (`gemini` is not in the plugin's live grant: the views say to install it and press Grant again beside `program:gemini`, or Detect again when it is granted with no path, on the plugin's page), `blocked` (on the plugin's Blocked list: press Unblock, then Grant again) or `missing` (granted, nothing at its path: install it, then Detect again), and the views draw it as not set up with the shared `cliEmpty` of `@papote/plugin/provider`. The component cannot read the path Papote recorded for `gemini`, so the tab and the panel link to the plugin's permissions, where it is shown.
- `~/.gemini` (`files.read:${home}/.gemini`, `/roots/.gemini` inside the component): `settings.json` (`security.auth.selectedType`, or `selectedAuthType` of older versions, JSON with comments), `google_accounts.json` (`active`), `.env` (which of `GEMINI_API_KEY`, `GOOGLE_API_KEY`, `GOOGLE_CLOUD_PROJECT`, `GOOGLE_CLOUD_LOCATION`, `GOOGLE_GENAI_USE_VERTEXAI`, `GOOGLE_GENAI_USE_GCA` it sets, by name; values are dropped in the backend), and whether `oauth_creds.json` is there (never read).
- `https://status.cloud.google.com/incidents.json`: the open incidents of Gemini Code Assist (`deUeOEPYanfJ9w8cpyBJ`) and the Vertex Gemini API (`Z0FZJAMvEB4j3NbCJs6B`), by their stable product ids.

## What it cannot see

- Environment variables: a wasm component gets none of the person's (only `PAPOTE_PLUGIN` and `PAPOTE_WORKSPACE`), so a key set there shows as "Not checked". A project's `.env` and the system settings file are not read either.
- A quota: the CLI reports none (only a 429 error once one is used up).
- The status of the Gemini API reached with an AI Studio key: `aistudio.google.com/status` is a page drawn by a script, with no public machine-readable feed.

## When `~/.gemini` is missing

On a computer where `gemini` never ran, the runner shows the plugin an empty, read-only stand-in for `~/.gemini`: the plugin starts and finds no sign-in. A folder created later is seen after the plugin restarts.

## Build and test

`pnpm build` (views with esbuild, backend with `cargo build --target wasm32-wasip2`), `pnpm test` (vitest, `cargo fmt --check`, `cargo test`), `pnpm lint` (clippy).
