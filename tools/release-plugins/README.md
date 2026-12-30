# The plugins the desktop release carries

Decided 2026-12-01 (wiki: Updates and distribution › What ships inside the app; mvp-scope row 124):
the installer carries the release's plugins as an **offline export** (the TUF layout
`papote-publish export` writes), registered by the server as a **built-in offline source**. Its
plugins are ordinary: installable, removable, updated from the Papote catalogue (a newer version
there wins, signature permitting). A new workspace gets none of them: the person, or an agent
through `papote.propose_plugin`, adds what is wanted.

## The set

`tools/catalogue/catalogue.json` is the one list of plugins (it replaced `plugins.json`, removed): the
release carries its entries marked `bundled: true` (25 today: files, git, wiki, claude, mistral, mammouth,
openai, anthropic, gemini, ollama, diagrams, mockups, screenshot, dashboard, browser, web-search, security, rust,
typescript, docker, terminal, monitor, runner, map, calendar). `list.mjs` reads them through
`tools/catalogue/list.mjs`, which refuses an invalid list. `demo` and `dice-faces` now live in
[papote-example-plugins](https://github.com/papotelabs/papote-example-plugins) and are never bundled:
that list refuses one that names them, and `tools/release-plugins/bundle.mjs` fails a bundle that
holds them. `tools/catalogue/build.mjs <id>...` builds any entry's package with no key.

## Make the export

```text
node tools/release-plugins/build.mjs [--out <dir>] [--plugins <dir>] [--skip-build | --build-only] [--require-keys] [--publish <exe>]
```

`tauri.conf.json`'s `beforeBuildCommand` runs it after the cargo build and rtk, before the shell
build (the release test). The production release (`tools/release/build.mjs`) runs it twice
instead: `--build-only` with no key in the environment, then `--skip-build --require-keys
--publish <exe>` with the TUF keys' paths only. It:

1. builds each plugin for release with `pnpm … run build` (the wasm backend with
   `cargo build --release --locked --target wasm32-wasip2`, held to `plugins/Cargo.lock`, the
   lockfile of the plugins' one Cargo workspace (Monitor's native backend has its own),
   through `PAPOTE_CARGO_LOCKED=1`, the views with esbuild; needs Rust with the `wasm32-wasip2`
   target), then writes its third-party notices (below) into
   `../papote-target/builtin-plugins-work/notices/<id>-<version>.txt`; `--build-only` stops here;
2. packs it as the zip Install from zip takes: `plugin.json`, `dist/`, and each file the manifest
   names (`zip.mjs`, deterministic), plus its notices as `THIRD-PARTY-NOTICES.txt` at the zip's
   root. Only regular files inside the plugin's folder are packed: a symbolic link or junction, a
   file reached through one that leads outside, or a `dist/` that is one, is left out;
3. makes a throwaway TUF repository in `../papote-target/builtin-plugins-work/repo`, signs it, `add-plugin`s
   each package (refused when installing it would be) and exports it with `papote-publish export
   --plugins-only` into `../papote-target/builtin-plugins/`.

**Keys** are given by path, as for the release test, and never read here: `PAPOTE_TUF_KEY` (one
Ed25519 PKCS#8 DER key for every role) or `PAPOTE_TUF_ROOT_KEY`, `…_TARGETS_KEY`, `…_SNAPSHOT_KEY`,
`…_TIMESTAMP_KEY`. The export gets the Papote badge only when its root names the Papote catalogue's
targets key. With none given, a **dev key** is made once in `../papote-target/builtin-plugins-work/dev-key/`
and a warning says so: the bundle still verifies against its own root. `--require-keys` (or
`PAPOTE_BUNDLE_REQUIRE_KEYS=1`) refuses the dev key: use it for a real release.

Metadata dates: a folder source enforces only the root's (3 years) and targets' (1 year) expiry, so
an installed copy reads for a year; Papote updates before that.

## Third-party notices

Decided by the person (2026-12-12): each plugin's package carries its own `THIRD-PARTY-NOTICES.txt`,
so a plugin installed or updated apart from the app (from the catalogue, a zip) still carries the
licences of what it bundles. `tools/notices/plugin.mjs` makes it from:

- the backend's crates, when the plugin has `backend/Cargo.toml`: cargo-about 0.9.3 with the root
  `about.toml`, on `plugins/Cargo.lock` (Monitor's: its own), for `wasm32-wasip2` (Monitor's native backend:
  Windows x64). Papote's own crates (`publish = false`: the plugin's, `papote-plugin-sdk`,
  `papote-plugin-common`, `plugins/shared/*`) are left out;
- the production npm packages of the plugin's `package.json` (`@types/*` left out), and esbuild
  when there are any (its helpers go into the bundle). Only Diagrams has some: Mermaid and what it
  pulls in. A package the bundle tree-shakes away is still listed;
- nothing vendored: no released plugin copies a script, icon set or font (Browser's audit runs the
  server's axe-core, listed in the app's notices).

A plugin with none of these (Screenshot) gets a two-line file saying it holds no third-party
software, so every package has one. A licence `about.toml` does not accept, a package without a
licence file, or a missing cargo-about fails the build; a `--skip-build` whose notices were not
made by an earlier build fails the packing. To make them alone:

```text
node tools/notices/build.mjs plugin <id> [--out <file>]
node tools/notices/build.mjs plugins
```

The zip is published and exported as packed, notices included. Installing it keeps only what
`plugin.json` names (`crates/papote-plugin-host/src/named_files.rs`): the installed copy does not
keep `THIRD-PARTY-NOTICES.txt` yet, which needs it added to that file's `CONVENTIONAL` list.

## Bundled and registered

`tauri.conf.json` `bundle.resources` maps `../papote-target/builtin-plugins` to `builtin-plugins/`, which the
NSIS installer puts beside `papote-server.exe`. `crates/papote-app/build.rs` makes an empty folder
when the export was not made (a debug or check build), because Tauri refuses a missing resource.
At start an installed (non-debug) server calls `papote_server::builtin_source::register_at_start`.

## Check

```text
node --test tools/release-plugins/build.test.mjs tools/release-plugins/bundle.test.mjs tools/notices/notices.test.mjs tools/notices/plugin.test.mjs
node tools/release-plugins/bundle.mjs check [folder...]
```
