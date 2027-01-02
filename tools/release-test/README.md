# Release test: Papote's self-update, end to end, on this machine

Builds a signed Papote **N**, installs it, publishes **N+1** to a TUF release repository served
over HTTPS on `https://localhost:8443/`, and watches N update itself to N+1. The design is
`.papote/wiki/backend/updates-and-distribution.md` (Papote updates); this test is the first run of the updater, the
installer and `papote-publish` together.

- **N = 0.1.0**, the workspace version (`[workspace.package] version` in `Cargo.toml`;
  `tauri.conf.json` sets none, so the app takes papote-app's). **N+1 = 0.1.1**, given to the
  build with `--config`: no file of the checkout changes. `node tools/release-test/release.mjs
  versions` prints both from the current `Cargo.toml`.
- Everything the test makes lives in `%LOCALAPPDATA%\papote-release-test\` (or the folder in
  `PAPOTE_RELEASE_TEST_DIR`): `repo\` (the release repository, served), `tls\` (certificates),
  `build\` (the `--config` files, holding the public key only), `installers\` (the signed
  installers and their `.sig`).
- The scripts take keys **by path** and never open, print or copy a private key. Only the
  update key's `.pub` is read, to merge it into the build.
- The scripts are Node (`.mjs`), not PowerShell: this machine's execution policy is
  `Restricted`, and Node needs no change to it.

## 1. Make the keys (you, once)

Keep them outside the checkout, e.g. in `%USERPROFILE%\.papote-keys\`. In PowerShell, from the
checkout's root:

```powershell
New-Item -ItemType Directory -Force "$env:USERPROFILE\.papote-keys"

# Papote's update key (minisign). It asks for a password: give one.
# The path must be absolute: the `tauri` script runs from crates/papote-app.
pnpm --dir shell tauri signer generate -w "$env:USERPROFILE\.papote-keys\papote-update.key"

# The TUF key: one Ed25519 key shared by the four roles is enough for this test.
openssl genpkey -algorithm ed25519 -outform DER -out "$env:USERPROFILE\.papote-keys\tuf-test.der"
```

`signer generate -w` writes `papote-update.key` and `papote-update.key.pub` beside it. For one
TUF key per role instead, make four and set the per-role variables below.

## 2. Set the environment (each new terminal)

| Variable | Holds | Used by |
|---|---|---|
| `TAURI_SIGNING_PRIVATE_KEY` | **Path** of the update key, e.g. `%USERPROFILE%\.papote-keys\papote-update.key` | `build` |
| `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` | Its password | `build` |
| `PAPOTE_UPDATE_PUBKEY` | Optional: path of the `.pub`; default the key's path + `.pub` | `build` |
| `PAPOTE_TUF_KEY` | **Path** of the TUF key every role uses | `init`, `publish`, and `build` (signs the export of the plugins the installer carries; unset, `build` uses a throwaway dev key) |
| `PAPOTE_TUF_ROOT_KEY`, `PAPOTE_TUF_TARGETS_KEY`, `PAPOTE_TUF_SNAPSHOT_KEY`, `PAPOTE_TUF_TIMESTAMP_KEY` | Optional: a path per role, over `PAPOTE_TUF_KEY` | `init`, `publish`, `build` |
| `PAPOTE_RELEASE_TEST_DIR` | Optional: another root than `%LOCALAPPDATA%\papote-release-test` | all |
| `PORT` | Optional: another port than 8443 (the build bakes it into the app's URL) | all |

```powershell
$env:TAURI_SIGNING_PRIVATE_KEY = "$env:USERPROFILE\.papote-keys\papote-update.key"
$pw = Read-Host -AsSecureString "Update key password"
$env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD = [Runtime.InteropServices.Marshal]::PtrToStringAuto(
  [Runtime.InteropServices.Marshal]::SecureStringToBSTR($pw))
$env:PAPOTE_TUF_KEY = "$env:USERPROFILE\.papote-keys\tuf-test.der"
```

Do not leave `CARGO_TARGET_DIR` set: the installer takes `papote-server.exe` from
`..\papote-target\release` (`crates/papote-app/windows/installer-hooks.nsh`), and `build` refuses it.

## 3. The HTTPS certificate (once)

```powershell
node tools/release-test/cert.mjs
```

Makes a local CA and a `localhost` certificate (SAN `DNS:localhost`, `IP:127.0.0.1`, 90 days)
in `tls\`, deletes the CA's private key once the certificate is signed, then runs
`certutil -user -addstore Root`: **Windows shows a security warning; answer Yes.** The CA goes
into your user's Trusted Root store only, not the machine's. The updater (reqwest 0.13 with
rustls-platform-verifier) asks Windows to verify the server, so it trusts that store; it
ignores the unknown revocation status of a CA without a CRL. Schannel `curl` does not: test by
hand with `curl --ssl-no-revoke https://localhost:8443/...`.

## 4. The release repository (once)

```powershell
node tools/release-test/release.mjs init
```

Runs `papote-publish --repo <root>\repo init --root-key … --targets-key … --snapshot-key …
--timestamp-key …` (cargo builds `papote-publish` in `..\papote-target\debug` the first time).

## 5. Build N and install it

```powershell
node tools/release-test/release.mjs build
```

Runs `tauri build --config <root>\build\tauri-0.1.0.json` from `crates/papote-app` with
`PAPOTE_RELEASE_URL=https://localhost:8443`; the config file merges `version` and
`plugins.updater.pubkey` (your `.pub`) over `tauri.conf.json`. It copies
`..\papote-target\release\bundle\nsis\Papote_0.1.0_x64-setup.exe` and its `.sig` into `installers\`.
**Time:** no `..\papote-target\release` exists yet, so the first build compiles papote-server,
papote-plugin-runner and papote-app with every dependency in release, plus the shell and NSIS
(Tauri downloads NSIS the first time): **expect roughly 15 to 30 minutes** (not measured).

**The plugins the installer carries.** `beforeBuildCommand` also runs
`node tools/release-plugins/build.mjs` (see its README): the plugins listed in
the bundled entries of `tools/catalogue/catalogue.json`, built for release, packed and signed into an offline export,
bundled by Tauri as `builtin-plugins/` beside the executables. `build` then checks the copy Tauri
made in `..\papote-target\release\builtin-plugins` holds exactly those (no demo, no dice-faces) and stops
if not. The same check, by hand, on the export or an installed Papote:

```powershell
node tools/release-plugins/bundle.mjs check
node tools/release-plugins/bundle.mjs check "$env:LOCALAPPDATA\Papote\builtin-plugins"
```

After installing, Settings › Marketplace lists **Papote (built in)** and its plugins, even with
`remoteMarketplace` off; no workspace has any of them added.

Close any development Papote, then run
`%LOCALAPPDATA%\papote-release-test\installers\Papote_0.1.0_x64-setup.exe`. It installs for
your user only. The installed app keeps its data in `%APPDATA%\app.papote\` itself (a debug
build uses the `dev` folder inside it), so your development conversations are not touched.
Open Settings › General: the Papote card shows 0.1.0.

## 6. Serve the repository

In a terminal of its own:

```powershell
node tools/release-test/serve.mjs
```

It serves `<root>\repo` on `https://localhost:8443/` (listening on 127.0.0.1 only), with
`Cache-Control: no-store`, and logs each request: time, method, path, status. A failed TLS
handshake logs its time, the client's address and port, and the name it asked for (SNI). Leave it
running.

*Optional, to see "up to date" first:* `node tools/release-test/release.mjs publish --version
0.1.0`, then **Check now** in Settings › General: "Papote is up to date".

## 7. Build and publish N+1

```powershell
node tools/release-test/release.mjs build --version next
node tools/release-test/release.mjs publish --version next
```

The build is the same with `version` 0.1.1 merged. **Time:** papote-app recompiles (its config
changed), papote-server does not; with the shell build and NSIS, **expect a few minutes**.
`publish` runs `papote-publish add-release <installers>\Papote_0.1.1_x64-setup.exe --channel
stable --notes … --key <targets/snapshot/timestamp keys>`, then `papote-publish feed --base-url
https://localhost:8443`, which writes `updater\stable\latest.json` pointing at
`https://localhost:8443/targets/papote/0.1.1/Papote_0.1.1_x64-setup.exe`.

## 7b. Publish a plugin alone

The production command `release.mjs plugins` (`tools/release/`) tried on this repository, with the
test keys: no installer, no app version, no Pages.

```powershell
node tools/catalogue/build.mjs wiki            # a Papote plugin of tools/catalogue/catalogue.json; zip in ..\papote-target\catalogue-packages
node tools/release-test/release.mjs plugins wiki [--channel beta]    # or the zip's path
```

It runs the production checks (the zip's id must have an entry in the list; an outside entry's
permissions must be the reviewed ones), then `papote-publish add-plugin <zip> --channel … --id … --version … --publisher …`
(`Papote`, or the entry's publisher with `--reviewed`) and `refresh` with the targets, snapshot and
timestamp keys. Run it again: a package already published is skipped. With `serve.mjs` running, the
test Papote (`remoteMarketplace` on) finds the plugin in the Marketplace, with its publisher. To try
an outside plugin, give the zip the Actions job built; its entry must be in the list.

## 8. Watch the update (in the installed Papote 0.1.0)

1. The first check runs 20 s after start; or open **Settings › General** and press **Check
   now**. The server logs `GET /updater/stable/latest.json 200`.
2. The card says 0.1.1 is ready to download, and the **Settings gear shows a dot**.
3. **Download**: the bar fills; the server logs `GET /targets/papote/0.1.1/Papote_0.1.1_x64-setup.exe 200`.
   The updater checks the installer against the `.sig` with the compiled-in public key.
4. **Install and restart**: Papote stops papote-server, closes, the installer runs in passive
   mode (a progress window, no questions), and Papote reopens.
5. Settings › General shows **0.1.1** and, after a check, "Papote is up to date". Your
   conversations and settings are still there.

Things that can go wrong, and where they show: a TLS refusal (the CA not trusted), a server that
is not running or a wrong URL all appear as the same card error, `error sending request for url
(…)`, and the app's log stays empty. Tell them apart from the server's side: no line at all means
nothing reached it (`netstat -ano | findstr :8443` shows whether it listens); `TLS handshake
failed from 127.0.0.1:… (SNI localhost): … unknown ca` at the moment of the check means the CA is
not trusted; a signature refusal means the `.pub`
merged into N is not the pair of the key that signed N+1; "This build cannot update itself"
means the pubkey did not reach the build.

## 9. Clean up

1. Uninstall Papote: Settings › Apps › Installed apps › Papote › Uninstall. Delete
   `%APPDATA%\app.papote\` except its `dev` folder if you want the test's data gone.
2. Stop the server (Ctrl+C).
3. Stop trusting the CA: `node tools/release-test/cert.mjs remove` (runs `certutil -user
   -delstore Root <serial>`; Windows may ask again).
4. Delete `%LOCALAPPDATA%\papote-release-test\`.
5. Keep or delete `%USERPROFILE%\.papote-keys\`. The update key is the one whose public half a
   real release would ship; a test key should not become the real one, so make a new pair for
   real releases unless you decide this one is it.

## The files

| File | Does |
|---|---|
| `paths.mjs` | The test's folders and the port, shared by the others |
| `serve.mjs` | The HTTPS static server (no dependencies) |
| `cert.mjs` | The local CA and `localhost` certificate; trusts and removes the CA |
| `release.mjs` | `versions`, `init`, `build [--version V\|next]`, `publish --version V\|next [--channel stable]`, `plugins <zip\|id>... [--channel C]` |
| `clean-install.ps1`, `clean-install-window.ps1` | Not part of this test: a released installer on a throwaway GitHub runner ([CLEAN-INSTALL.md](CLEAN-INSTALL.md)) |
| `bundle.mjs` | `check [folder...]`: the bundle holds exactly the bundled plugins `tools/catalogue/catalogue.json` lists (`bundle.test.mjs`: `node --test`) |

`release.mjs` shares its key checks, papote-publish runner and Tauri build with the production
release (`tools/release/`, its README) through `tools/release-common/`.

**Crates.** The production `publish` also publishes the plugin crates to crates.io. This test's own
`release.mjs publish` never does, and never reaches crates.io. Should the production `publish` be
run against a scratch setup, leave the crates out with `--skip-crates` or `PAPOTE_SKIP_CRATES=1`
(`tools/release/README.md`, The crates step).
