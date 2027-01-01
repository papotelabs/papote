# Branches and pull requests

How a change reaches Papote's two long-lived branches, `dev` and `main`, and what GitHub enforces on each. It is for contributors, maintainers and the agents that push for them. The version rules are in [[Version numbering]]; the release steps are in [tools/release/RELEASING.md](file:tools/release/RELEASING.md).

## The two branches

```mermaid
flowchart LR
  PR["pull request (squash)"] --> dev
  dev -- "beta build" --> B["0.2.0-beta.N"]
  dev -- "pull request (merge commit)" --> main
  main -- "release build" --> R["0.2.0"]
  fix["urgent fix, own pull request"] --> main
  main -- "merged back" --> dev
```

- **`dev`** is GitHub's default branch (since 2026-12-20). Every pull request goes there, Dependabot's included (`target-branch: dev` in [dependabot.yml](file:.github/dependabot.yml)). Betas (`0.2.0-beta.N`) are prepared and built from it.
- **`main`** takes `dev` through a pull request from `dev` into `main` when a beta is ready to become the stable release. That release (`0.2.0`) is prepared on `dev` and built from `main`.
- **An urgent fix** may go to `main` as a pull request of its own (`pnpm prepush --base origin/main`). It ships as a patch (`0.2.1`), then `main` is merged back into `dev`.

## Merge methods

The repository allows squash and merge commits, not rebase; each ruleset narrows that. Checked on GitHub on 2026-12-20.

| Into | Method | Why |
|---|---|---|
| `dev` | squash only | one commit per pull request, its subject ending in `(#<number>)` |
| `main` (from `dev`) | merge commit only | `main` keeps each beta's commits, and `dev` can be merged into `main` again and again with no conflict from rewritten history |

## Rulesets on GitHub

Checked on 2026-12-20 in Settings › Rules. Both rulesets are active. The bypass list is the Repository admin role, always.

| | `dev` | `main` |
|---|---|---|
| Deletion, force push | refused | refused |
| Who may update | anyone through a pull request | restricted: only the bypass list can push or merge |
| Pull request | 1 approval; stale approvals dismissed on a new push; the most recent push approved by someone other than its author | required, 0 approvals |
| Required checks | Rust, Shell, Plugins, each on windows-latest and ubuntu-latest | the same six |
| Merge method | squash only | merge commits only |

In practice:

- Someone without write access never merges.
- A member's or collaborator's pull request into `dev` needs an approval from someone with write access.
- The owner (litel-fr, admin) and other admins may merge their own pull requests without approval, as a bypass: on GitHub, tick "Merge without waiting for requirements to be met (bypass rules)".

## Outside contributors

- Settings › Actions (2026-12-20): the workflows of a pull request from a fork run only once a maintainer approves the run, for every external contributor, not only first-time ones.
- [main-guard.yml](file:.github/workflows/main-guard.yml): a pull request into `main` opened by someone who is not the owner, a member, a collaborator or anyone else with write access is moved to `dev`, with a comment saying why. This repository's own `dev` into `main` is always left alone; a fork's `dev` is not. The author's permission is read from the API as well, because the event does not say `MEMBER` for a private organisation membership. It runs on `pull_request_target` and never checks out or runs the pull request's code.
- The CLA is checked by [cla.yml](file:.github/workflows/cla.yml).

## CI on each branch

CI, CodeQL, Security and Sonar run on every pull request and on pushes to `dev` and `main` (`branches: [dev, main]` in [ci.yml](file:.github/workflows/ci.yml) and the other workflows). Only `dev`'s CI runs write the Rust build cache (`save-if` in ci.yml); every branch reads the default branch's.

## Before pushing, and how agents merge

- `pnpm prepush` ([plan.mjs](file:scripts/prepush/plan.mjs)) compares with `origin/dev` by default; `--base origin/main` is for a fix to `main`. See "Branches" and "Before you push" in [CONTRIBUTING.md](file:CONTRIBUTING.md).
- prepush finds its own programs ([childEnv.mjs](file:scripts/prepush/childEnv.mjs)): its steps' `PATH` gains, when they exist and are missing, node's folder, `%APPDATA%\npm`, `PNPM_HOME` or `%LOCALAPPDATA%\pnpm`, System32, `~\.cargo\bin` and Git's `cmd` folder; on Windows it fills `PATHEXT` and `ComSpec` and starts shims through `ComSpec` ([exec.mjs](file:scripts/prepush/exec.mjs)). A step whose program is still not found is a fail that names the folders searched ([steps.mjs](file:scripts/prepush/steps.mjs)). Checked 2026-12-21.
- Agents run `pnpm prepush` through `papote.run_trimmed`, with no environment set by hand, after running `node --version`, `git --version` and `cargo --version` once in the conversation: a run_trimmed child finds by name only programs the conversation already ran (see `papote.run_trimmed` on [[WIP]]).
- Agents follow "Branches and pull requests" in [instructions.md](file:.papote/instructions.md): pull requests into `dev`, and `origin/dev` merged into a branch only on a conflict or when the branch needs code that landed since.
- From a terminal, or by an agent with the `gh` CLI signed in as an admin: `gh pr merge <n> --squash --admin --match-head-commit <sha>` into `dev`, and `--merge` instead of `--squash` for `dev` into `main`. `--admin` uses the bypass; `--match-head-commit` makes GitHub refuse when someone pushed after the checks. Through `papote.run_trimmed`, an agent first runs `git --version` once in the conversation, since `gh` needs `git` on its `PATH`.

## Papote's own worktrees

A conversation's worktree branches from the branch the main checkout is on, and "End and merge" merges into that branch ([worktree.rs](file:plugins/git/backend/src/worktree.rs)): keep the main checkout on `dev`. A pull request opened by `git.create_pull_request` goes to GitHub's default branch unless it names a `base` ([pull_request.rs](file:plugins/git/backend/src/pull_request.rs)). See [[Git plugin › Worktrees]].
