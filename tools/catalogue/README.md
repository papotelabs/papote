# Catalogue tools

`catalogue.json` lists the plugins of the Papote catalogue, Papote's own and reviewed outside ones.
`build.mjs <id>...` packs them (see its header); `node --test tools/catalogue` tests these tools.

## Building an outside plugin

An outside plugin's own build scripts run when it is built: untrusted code. So it is built by a
GitHub Actions job of papotelabs/papote, never on a person's machine. The job holds no key and no
secret (`contents: read` only) and publishes nothing.

1. On GitHub, Actions, **Catalogue build**, **Run workflow**, with the plugin's `id` (an entry of
   `catalogue.json` with a `repository`; a Papote plugin is refused). The id is lower case letters,
   digits and `-`, starting with a letter.
2. The job fetches the entry's pinned commit, checks the manifest (the id, exactly the reviewed
   permissions, no `power`), builds with locked dependencies and packs the zip with its notices.
3. Download the artifact `catalogue-<id>` and check, before publishing:
   - `<id>-<version>.json`: `repository` and `commit` are the entry's, `version` is the one
     expected, and `sha256` is the zip's (`sha256sum <id>-<version>.zip`).
   - The zip opens with `plugin.json`, `dist/` and `THIRD-PARTY-NOTICES.txt`, and its
     `plugin.json` has the reviewed permissions.
4. Publish the zip with the release tools (`tools/release/README.md`). The artifact is kept 14 days.
