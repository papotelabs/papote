# Version numbering

Checked against the code on 2026-12-20. Papote's version is `[workspace.package] version` in `Cargo.toml` (0.1.17 on that date); every crate takes it, and `papote-plugin-sdk` carries it into the plugins' lockfiles.

## The form

`MAJOR.MINOR.PATCH`, or `MAJOR.MINOR.PATCH-beta.N` for a beta (N from 1). Nothing else is accepted: no `-rc`, no build metadata. The release tools refuse any other form (`isVersion` in `tools/release-common/common.mjs`).

| Example | What it is | Prepared on | Built from | Channel |
|---|---|---|---|---|
| `0.2.0-beta.1` | first beta of 0.2.0 | `dev` | `dev` | beta |
| `0.2.0-beta.2` | second beta, after fixes | `dev` | `dev` | beta |
| `0.2.0` | the release | `dev` | `main`, once `dev` is merged | stable |
| `0.2.1` | an urgent fix to 0.2.0 | `main` | `main` | stable |

The Git tag is `v` and the version: `v0.2.0-beta.1`, `v0.2.0`. The channel follows the version: a `-beta.N` version is a beta, a plain one is stable. Nothing asks for it, and a `--channel` that contradicts the version is refused.

## Branches

Every pull request goes to `dev`, the default branch, and betas are built from it. `main` takes `dev` when a beta is ready to become the stable release; an urgent fix may go to `main` and is merged back into `dev`. Merge methods, GitHub rulesets, outside contributors and CI per branch are on [[Branches and pull requests]].

## Releasing

The steps are in `tools/release/RELEASING.md`; how the pull request from `dev` into `main` is merged is on [[Branches and pull requests]]. What decides each step:

- **A beta.** On `dev`: `prepare.mjs 0.2.0-beta.1`, `prepare.mjs commit`, `git push origin dev`, then `release.sh`. `prepare.mjs` writes no changelog: `[Unreleased]` stays as it is in CHANGELOG.md and in each plugin's, to be moved by the stable release. The release notes are the `notes-0.2.0-beta.1.md` file alone.
- **A stable release.** On `dev`: `prepare.mjs 0.2.0` moves `[Unreleased]` under `## [0.2.0]`, and lists the plugins changed since the last **stable** build (the newest `## [x.y.z]` of CHANGELOG.md), not since the last beta. Then `prepare.mjs commit`, push `dev`, a pull request from `dev` into `main`, and `release.sh` from `main`.
- **`release.sh`** reads the version from Cargo.toml, derives the channel, and refuses to go on unless HEAD is on `origin/dev` (a beta) or `origin/main` (stable). Stable still needs its own y.
- **`prepare.mjs`** warns, without stopping, when the checkout is not on `dev` (or on `main` for a stable patch), and ends with what to push.

## What each part means and when it changes

- **MAJOR** stays 0 until Papote is public with a plugin API it promises to keep. It goes to 1 once, by decision, never as part of a routine release.
- **MINOR** is a release cycle: it is raised when `dev` starts a new cycle, that is at the first beta built after the last stable release (0.1.x → `0.2.0-beta.1`). Everything merged into `dev` in that cycle ships in it: features, changes, fixes. While MAJOR is 0, a minor release may also break things (a settings format, the plugin API); the changelog says so.
- **PATCH** is a fix to a stable release, made on `main` without waiting for `dev`'s cycle. It contains fixes only. A cycle's first release is always `.0`.
- **beta.N** numbers the betas of one coming version, from 1, raised by one at each beta build. It starts again at 1 with the next version.

A cycle's target version is fixed at its first beta and kept until it ships: when `main` gets a patch meanwhile (0.1.18), `dev` stays on `0.2.0-beta.N`, and the fix is merged into `dev` too.

## How the channels order them

Semver order: `0.1.18 < 0.2.0-beta.1 < 0.2.0-beta.2 < … < 0.2.0-beta.10 < 0.2.0 < 0.2.1`. The beta number compares as a number, not as text, in the release tools (`compareVersions` in `tools/release/status.mjs`) as in the feed (`feed_hostile.rs`).

- The **stable** feed offers only stable releases: a beta never reaches it, whatever its number.
- The **beta** feed offers the newest of the betas *and* the stable releases. So an install on beta goes from `0.2.0-beta.3` to `0.2.0` when it ships, then to `0.3.0-beta.1`; and when the newest beta is yanked, it gets the newest stable.
- A beta is a GitHub pre-release, never GitHub's latest release, so the download page keeps the stable one. A stable release is made the latest when it is the newest stable one, whatever betas stand above it (a 0.1.19 patch after `0.2.0-beta.1` is the latest).

## Plugins

Each bundled plugin has its own version (`plugin.json`, `package.json`, `backend/Cargo.toml`), separate from Papote's. A published package is immutable, and a plugin built against a new Papote version has other bytes, so `prepare.mjs` raises every bundled plugin's patch at each build, beta or stable. The number it picks is above every one of the same `x.y` line used on `origin/dev`, on `origin/main`, in the published catalogue or in the local release repository, so a beta from `dev` and an urgent patch from `main` never give one number to two builds. It fetches both branches and reads the catalogue for that, and stops when it cannot; a preparation that was not pushed cannot be seen. On a beta its CHANGELOG.md is left alone: the stable release's section lists what changed.
