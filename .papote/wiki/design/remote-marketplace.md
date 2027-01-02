# Remote marketplace

Design decided with the person on 2026-12-28. Not built. It builds on what [[Marketplace and updates]] describes. The goal of the first milestone: **the catalogue works end to end**. A plugin is published to the Papote catalogue apart from an app release, a person with the remote marketplace on finds it in the Marketplace, installs it and later gets its update.

## Decisions

- **Curated, Papote only.** Only the Papote team publishes. No author accounts, no upload, no self-service.
- **Reviewed outside plugins too.** A plugin whose code lives outside papotelabs can enter the catalogue: someone asks, the Papote team reviews it and adds it. Papote stays the only signer.
- **Built from pinned source.** An outside plugin is built by Papote from the exact commit that was reviewed. Papote never signs a zip the author built: what is signed is what was read.
- **Shown as its author's, reviewed by Papote.** The card names the author as publisher and carries a "Reviewed by Papote" mark. Papote's own plugins name Papote.
- **Static files only.** The catalogue stays a TUF repository of static files on GitHub Pages (`papotelabs.github.io/releases`). No server, no database, no download counts.
- **The list lives in this repository**, beside `tools/release-plugins/plugins.json`. An outside plugin arrives as a pull request that adds its entry.
- **A listing on the website** (decided 2026-12-29, replacing "no website for now"). https://papotelabs.com/plugins/ shows the catalogue's plugins, read live from the signed `targets.json` ([plugins-page.html](file:tools/release/plugins-page.html)). It only displays them: installing stays in the app's Marketplace, which checks the signatures.

## What exists (checked 2026-12-28)

The client side is mostly built, behind the `remoteMarketplace` experimental flag (off by default):

- Sources in priority order, the Papote catalogue among them, with its root embedded in `papote-server` at build time (`PAPOTE_CATALOGUE_ROOT`) and its addresses from `crates/release-repositories.json` ([catalogue.rs](file:crates/papote-server/src/catalogue.rs), [sources.rs](file:crates/papote-core/src/plugin/sources.rs)).
- Checking a source verifies its TUF metadata and keeps the index; the listing is read from that index only ([remote_read.rs](file:crates/papote-server/src/remote_read.rs)). The flag gate is in [source_gate.rs](file:crates/papote-server/src/source_gate.rs).
- The Marketplace screen, the install plan with permissions, updates by policy, Undo.
- Each card carries a `publisher` name read from the plugin's manifest ([ops_plugin.rs](file:crates/papote-artifacts/src/ops_plugin.rs), [index.rs](file:crates/papote-artifacts/src/client/index.rs)), and the source's badge.

The publishing side exists too, but only as part of an app release: `tools/release/release.mjs publish` runs `papote-publish add-plugin` for the plugins in `plugins.json` alongside the installer ([tools/release/README.md](file:tools/release/README.md)). There is **no way to publish a plugin without releasing Papote**, no list for plugins outside this repository, and no "reviewed" mark.

## Architecture

```mermaid
flowchart LR
  subgraph repo[papotelabs/papote]
    list[tools/catalogue/catalogue.json]
    own[plugins/*]
  end
  outside[(outside git repository at a pinned commit)]
  build[catalogue build: fetch, build, pack, check]
  publish[release.mjs plugins: add-plugin, refresh, pages]
  site[(papotelabs/releases on GitHub Pages: TUF metadata and targets)]
  app[Papote: source check, Marketplace, install, update]
  list --> build
  own --> build
  outside --> build
  build --> publish
  publish --> site
  site --> app
```

### 1. The catalogue list

`tools/catalogue/catalogue.json`, one entry per plugin. It replaces `plugins.json` as the one list (the installer's set becomes a flag on an entry), so the app's own plugins and outside ones follow the same path.

- A Papote plugin: its `id`, `path` under `plugins/`, `bundled: true` when the installer carries it.
- An outside plugin: its `id`, `repository` (an https git URL), `commit` (a full hash, never a branch or tag), `path` inside that repository, `publisher` (the name shown), and the review record: `reviewedBy`, `reviewedOn`, and the `permissions` the reviewer accepted, copied from its manifest.

The list is reviewed like code: a change to an outside entry (a new commit for an update) is a pull request, and its review is the plugin's review.

### 2. Building

`tools/catalogue/build.mjs <id>...`, run by the person (or CI later), never with keys:

- A Papote plugin is built as today (`tools/release-plugins/build.mjs`).
- An outside plugin is fetched at its pinned commit into a new, empty folder, checked (the commit is the one listed), built with Papote's toolchain, and packed with its third-party notices into the same zip shape.
- Checks before a package is accepted: the manifest's `id` is the entry's; its permissions are exactly the reviewed ones (one more fails the build, so a new grant always comes back to review); `"power": true` is refused for outside plugins, since a native backend runs outside every sandbox; the id does not clash with another entry.

Building runs the plugin's own build scripts (`build.rs`, npm scripts): for outside code that is running untrusted code, so **an outside plugin is built by a GitHub Actions job** of papotelabs/papote (decided 2026-12-28), started by hand with the plugin's id. It reads the entry, builds the pinned commit, runs the checks and uploads the zip as an artifact; the job holds no key. The person downloads the zip and publishes it. Papote's own plugins can still be built locally.

Plugin ids are **first come, first served** (decided 2026-12-28): any free id, with no author prefix, checked against the list at review.

### 3. Publishing

A new command, `release.mjs plugins <id>...`, run by the person with the targets, snapshot and timestamp keys, as the other release commands: `add-plugin` each package to papotelabs/releases on a channel, `refresh`, then `pages` and a read-back. It needs no installer and no app version. The app release keeps publishing the bundled plugins as it does now.

### 4. Trust and the "Reviewed by Papote" mark

- One signer: the catalogue's targets key signs every package. No TUF delegations to authors in this milestone.
- The publisher name comes from the **catalogue list**, never from the author's manifest, so an outside plugin cannot claim to be Papote's.
- `add-plugin` writes two signed fields in the package's targets custom metadata: `publisher` (from the list) and `reviewed: true` for an outside plugin. The client reads them from the verified index and shows the mark on the card, the details and the install plan. A source other than the Papote catalogue never shows the mark, whatever its metadata says.
- Taking a plugin down is `papote-publish yank`, which exists.

### 5. The client

- The Marketplace card shows "by <publisher>" and, for an outside plugin, the "Reviewed by Papote" mark.
- `remoteMarketplace` is turned on by default once the milestone passes its end-to-end test; until then it stays experimental.

## How an outside plugin gets in

1. The author asks (a GitHub issue on papotelabs/papote).
2. The Papote team reads the code at one commit: manifest and permissions, backend, views, what it reaches on the network.
3. A pull request adds the entry with that commit and the accepted permissions.
4. Once merged, the person builds and publishes it (`build.mjs`, then `release.mjs plugins`).
5. An update is the same loop with a new commit: the diff since the last reviewed commit is what is read.

## Milestone: catalogue live end to end

- Write `tools/catalogue/catalogue.json` with the current 24 plugins, and make the release read it instead of `plugins.json`.
- `tools/catalogue/build.mjs`: build Papote plugins from the list; outside plugins from a pinned commit, with the id, permissions and power checks.
- A GitHub Actions workflow, started by hand with an id, that runs that build for an outside plugin and uploads the zip.
- `release.mjs plugins`: publish chosen plugins without an app release; tested first with `tools/release-test/` on localhost.
- `papote-publish add-plugin`: take `publisher` and `reviewed` from the caller, sign them; the client reads them and drops them from any source that is not the Papote catalogue.
- Marketplace card, details and install plan: "by <publisher>" and the "Reviewed by Papote" mark.
- End-to-end test against the real catalogue: a plugin version published alone, found and installed from the Marketplace with the flag on, then updated.
- Add one outside plugin as the first real case (a test repository of papotelabs is enough).
- Then turn `remoteMarketplace` on by default.

## Open points

- **An outside plugin's own lockfiles.** Its `Cargo.lock` and `package-lock` must be committed and used with `--locked`, or the build cannot be the reviewed one.
- **Takedown.** A yank stops new installs; whether Papote should also warn people who have it installed.
