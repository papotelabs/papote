# Git plugin

**Git lends the Dev starter its repository tools: the agent's read-only `git.*` tools, a Git tab with a Changes pane and a diff view, a branch switcher in the top bar, and blame marks in Files' editor.** It is a plugin, not the core ([[App shell and workspace]]); this page is for people who build it and for authors of plugins that sit beside it. It follows the structure of [[Files plugin]] and lives in `plugins/git/` (`README.md`, `GUIDE.md`, `plugin.json`).

## What it does

| Part | In short | Mockup |
|---|---|---|
| Agent tools | `git.status`, `git.diff`, `git.log`, `git.show`, `git.blame`: bounded JSON answers, read-only | not drawn |
| Git tab, Changes pane | the changed files in four groups, with a diff view | [papote/dev#dev-changes](../../../.papote/design/papote/dev/dev-changes.html) |
| Branch switcher | the chip in the top bar: switch, create, track a remote branch, fetch | [papote/dev#dev-branch](../../../.papote/design/papote/dev/dev-branch.html) |
| Blame gutter | a mark per run of lines in Files' editor, naming the conversation that wrote it | [papote/dev#dev-terminal-blame](../../../.papote/design/papote/dev/dev-terminal-blame.html) |
| Edge states | no repository, `.git` outside the workspace, bare repository, git missing | [papote/dev#dev-start](../../../.papote/design/papote/dev/dev-start.html) |

- It is one of the Dev starter's three plugins (Files, Git, Runner) ([[Files plugin]], [[Runner plugin]]).
- The backend is a Rust wasm component (`backend.kind: "wasm"`). It runs `git` as a program, as the person, with no OS wall and a clean environment ([[Plugin sandbox]]). The Git plugin's own code cannot reach anything but through the runner's checks.
- Tools are `git.<tool>` for people and files, `git__<tool>` on the wire ([[Plugin manifest]]).
- Every limit is a setting ([[Design principles]]).
- The worktree per conversation is the core's `conversation.workingFolder` slot; Git does not fill it yet ([[Conversations and agents]], [[Core slot handlers]]). The workspace folder is the only folder Git works in.

## Contributions
From `plugins/git/plugin.json` ([[Plugin anatomy]], [[Plugin manifest]]):

| Slot | Id | Content |
|---|---|---|
| `shell.tab` | `git` | the Git tab (`views/tab.js`) |
| `shell.pane` | `changes` | the Changes pane in the tab's rail (`bar: tab:git`), with a `badge` handler (the number of changed files) |
| `shell.status` | `branch` | the branch chip, `area: "workspace"`: drawn in the top bar right after the workspace switcher, before the header tabs (`views/branch.ts`) |
| `files.editor.gutter` | handler `gutter` | blame marks, `when: { setting: { blame: true } }` |

## The agent's tools
`status`, `diff`, `log`, `show`, `blame`. They answer JSON text, set `isError` on failure and refuse unknown arguments. Each works in the workspace folder, or in the folder `_meta["papote/workingFolder"]` names when it lies inside the workspace.

| Tool | Does |
|---|---|
| `git.status` | branch (null when detached), upstream, ahead, behind, every change with `staged` and `unstaged` letters (`?` both = untracked), conflicts, an operation in progress, branches, remotes, 5 recent commits |
| `git.diff` | one file or the whole change, against HEAD or `staged`; a whitespace option; cut at `maxAgentDiffKB` with `truncated` set; `binary` and `whitespaceOnly` flagged. `base` is refused |
| `git.log` | commits of a branch or of one file (followed through renames), `limit`, `-S` search |
| `git.show` | one commit: message, files, patch up to the cap |
| `git.blame` | a range of a file: commit, author and the conversation. Rows are ranges of lines, without the text |

`git.diff` arguments:

| Argument | Type | Meaning |
|---|---|---|
| `path` | string | a changed file; none: the whole change (a file list first when over `maxDiffKB`) |
| `against` | `"head"` (default), `"staged"` | what to compare to |
| `whitespace` | `all`, `ignore-change`, `ignore-all`, `ignore-cr-at-eol` | how whitespace counts |

- **The trailer.** A commit an agent makes carries `Papote-Conversation: <id>`; blame finds the commit and the trailer gives the conversation. Lines an agent wrote and the person committed are shown as the person's. An uncommitted line's `conversation` is null.
- **Results are bounded** by settings (`maxAgentDiffKB`, `commitsListed`, `maxBlameKB`) and say what was cut. The core's result cap cuts the rest ([[Token savings]]).
- **No answer contains a credential:** `user:password@` is removed from URLs in git's messages.
- **Hardening on every run:** `-c core.fsmonitor=false`, `--literal-pathspecs`, `--end-of-options` where git takes it, revisions starting with `-` refused, `GIT_OPTIONAL_LOCKS=0`, `-c safe.directory=<workspace path>` (never `*`), and, on every run, `-c core.hooksPath=${data}/git-no-hooks` (an empty folder of the plugin's own, so hooks never run), `credential.helper=`, `core.askPass=`, `protocol.allow=never`, `protocol.ext.allow=never`, `protocol.file.allow=always`, `protocol.https.allow=always` and `submodule.recurse=false`. `--no-textconv --no-ext-diff` follows every `log`, `show` and `diff`, and `--no-textconv` every `blame`. Before the first command of a call that could run something (anything but `rev-parse`, `config`, `check-ref-format`), `git config --list --show-scope --includes -z` is read once per call, and the call is refused, naming the key and the `git config --unset-all` that removes it, when the repository's own config (scopes `local` and `worktree` only; the system's, where Git for Windows names Git LFS, is not looked at) sets `filter.*.{clean,smudge,process}`, `diff.*.{textconv,command}`, `diff.external`, `merge.*.driver`, `remote.*.{uploadpack,receivepack}`, `core.{sshCommand,gitProxy,alternateRefsCommand}`, `url.*.{insteadOf,pushInsteadOf}`, any `protocol.*`, `gpg.program` or `gpg.*.program`, `include.path` or `includeIf.*.path`: each can make git run a program as the person, outside the sandbox (`plugins/git/backend/src/hardening.rs`, the same file in the Security plugin; `git.rs`). The workspace's host path is learnt once per start with `git rev-parse --sq-quote ${workspace}`: the runner replaces `${workspace}` in arguments and keeps host paths out of the component.
- **A clean home.** Git sees no `~/.gitconfig`, so `core.autocrlf`, aliases and global ignore files do not apply; the tool guide tells the agent so. There is no `~/.ssh`, ssh-agent or credential manager either.
- **Time.** `timeoutReadS` bounds each reading git command (maximum 110 s: a tool call has 120 s in all). A view handler call has a 12 s budget for its git commands.

## The tab and the Changes pane
- **Changes** groups `git status` into **Conflicts**, **Staged**, **Changes** and **Untracked**. Each row has its status letter and its added and removed lines. The pane is read-only: no stage, unstage, discard or commit box. Only a Git tab exists; Git lends no Changes pane into Files' tab.
- **The badge** (the number of changed files) sits on the pane's rail button and is read again only when the plugin restarts.
- **A row opens its diff** in `ui-diff` ([[Code editor widget]]): **Unified | Split**, the staged or unstaged side, an untracked file as all added, **Open in editor** (a link to Files' tab). Binary files, files above `maxDiffKB` and whitespace-only changes are said instead of drawn. A whitespace option changes the counts, but `ui-diff` still draws the whitespace.
- **Refresh.** Plugins have no file watcher: the pane reads on opening, on an address change, on **Refresh**, and when another Git view reads something new. A file staged and then changed again is in both groups. Untracked files are listed one by one. Rows are links, up to 5000 drawn.
- **Edge states** shown: not a repository, a `.git` outside the workspace, git missing, a bare repository.
- Icons: the shell lacks `git-branch` and `git-compare`, so `share-2` and `file-code` stand in.

## The branch switcher
The chip shows the workspace folder's branch with ahead (↑) and behind (↓) counts. A detached HEAD is a short hash; a rebase, merge, cherry-pick or revert in progress is in amber and blocks switching. Its dropdown, with a filter:

- **Switch** to a local branch.
- **Create a branch from here** and switch to it.
- **Track a remote branch:** check out `origin/x` as a local tracking branch.
- **Fetch.**
- A branch checked out in a conversation's worktree is greyed with a lock: git refuses to check a branch out twice. A conversation is named by its worktree's slug.
- A switch that would overwrite uncommitted changes is refused with the files and a link to Changes. Git never stashes.

These are Git's first write operations. The backend (`branches.rs`, `switch.rs`, `fetch.rs`) serves view-only handlers, with no agent tools: `branches`, `branch.switch`, `branch.create`, `branch.track` and `fetch`.

- **`branches`** answers the current branch, ahead and behind, `dirty`, the `operation` in progress, the local branches (upstream, counts, the worktree that has one checked out), the remote branches no local branch stands for, and the remotes with `lastFetch` (from the time of `FETCH_HEAD`, null if it does not name the remote). A rebase names its branch (`operation.branch`, read from `rebase-merge/head-name` or `rebase-apply/head-name`, as HEAD is detached meanwhile) and `onto`. At most `branchesListed` local and as many remote branches, most recent first.
- **Writes** answer `{ ok: true, …, list }` or `{ ok: false, reason, message }`. Reasons: `operation`, `overwrite` (with the files), `elsewhere`, `not-found`, `exists`, `invalid-name`, `conflicts`, `locked`, `no-remote`, `credentials`, `ssh`, `host-not-granted`, `unreachable`, `timeout`, `failed`, and the repository's states (`not-repository`, `outside`, `bare`, `git-missing`). A write that worked sends the `view.event` `branch`.
- **Fetch never prompts:** it clears the credential helpers and the askpass program, sets `GCM_INTERACTIVE=never` and runs ssh in batch mode. A remote that wants a password answers `credentials` (or `ssh`, `host-not-granted`) at once. There is no token: fetch works from `https://github.com` (the only host the core's proxy lets through) and from local or public remotes. Every other transport is refused at the protocol level (`protocol.allow=never`): an ssh remote answers `ssh` ("not supported yet"), and `git://`, `ext::` and the rest answer `failed` with "Git fetches only over https and from local folders: fetch this remote in a terminal" (`fetch.rs`).
- **No write lock of its own.** The runner hands the component one call at a time, and git's `index.lock` keeps another git out (`locked`). A fetch shares the handler's 12 s.

Differences from the mockup:
- The ⚠ before a box's title is a `ui-badge` with the icon only, in the box's tone.
- The files of a refused switch are `ui-code` blocks, not a bulleted list.
- The new branch's name field is not in the code font (`ui-text-field` has no `mono`).
- A remote branch's age reads "2 days ago".
- A disabled row is faded whole, and a long name wraps (the shell's choices).
- At phone width the chip gets only the room the bar leaves, so a long branch is cut ("fix/…").

## Blame in Files' editor
`backend/src/gutter.rs` serves the `gutter` handler of `files.editor.gutter`. It blames the saved file, again after each save. The setting `blame` (**Blame in the editor**, on by default) takes effect at the next open or save.

- **One marker on the first line of each blame row.** Tooltip: `<hash> · <summary> · <author> · <date> · lines a to b`. Three kinds:
  - a commit with a `Papote-Conversation:` trailer: speech-bubble icon, accent; a click opens that conversation beside the file (`/w/<ws>/files/<path>?c=<id>`, [[URL format]]);
  - any other commit: grey circle, no click;
  - uncommitted lines: amber pencil.
- **At most 5,000 markers** (the editor's limit). **No markers** for an untracked or missing file, a folder that is not a repository, no commits, or git missing. Above `maxBlameKB`, one amber warning on line 1, "… too large to blame".
- **Unsaved edits:** the markers move with the edits (the editor does it); new lines have none until saved.
- **Time:** the gutter's git commands share 8 s (Files' slot call has 10 s).

What the mockup draws and the editor does not:
- No popover (commit, author, date, Open the commit, Open the conversation, Why is this here?): the editor follows only a marker's `{ link }`; `handler` and `popover` are drawn but never run.
- No blame column with hash, author and time, and no colour per commit (three tones only; in the dark theme the accent icon is barely lighter than the grey circles).
- A marker at every row start, which is busy on files with many small commits.
- No "Blame on | off" chip or palette command: the setting is the switch.
- Tooltips are English with ISO dates: a slot contributor gets no locale.
- The link opens the file with the conversation beside it, not `[[conversation:<id>#<entry>]]`: the trailer has no message number.

## Settings
The form Papote draws from the manifest's `settings` ([[Plugin manifest]]), stored in `.papote/settings/git.json`, overrides only.

| Setting (key) | Default | Meaning |
|---|---|---|
| Blame in the editor (`blame`) | on | Gutter marks in Files' editor |
| Commits listed (`commitsListed`) | 50, 1 to 500 | History rows read by `git.log` |
| Diff whitespace (`whitespace`) | `all` | `all`, `ignore-change`, `ignore-all`, `ignore-cr-at-eol`; staging always takes the real change |
| Largest diff shown (`maxDiffKB`) | 512 KB | Above it: the file list, each file loaded on its own |
| Largest diff the agent gets (`maxAgentDiffKB`) | 64 KB | `git.diff` and `git.show` cut the patch and say so |
| Files listed in Changes (`maxStatusFiles`) | 5000 | Above it a count and the advice to ignore the folder |
| Largest file blamed (`maxBlameKB`) | 1024 KB | Above it the gutter says "too large to blame" |
| Context lines (`diffContext`) | 3, 0 to 100 | Unchanged lines around each change |
| Branches listed (`branchesListed`) | 200, 1 to 2000 | Most local and most remote branches in the switcher |
| Time a read may take (`timeoutReadS`) | 15 s, 1 to 110 | Each reading git command is stopped after it |

Two limits are fixed: `status` lists 5 recent commits, and its branch list is capped by `commitsListed`.

## Permissions
Granted when Git is added ([[Plugin manifest]]):

| Key | Content |
|---|---|
| `files.read`, `files.write` | `${workspace}`. The runner pre-opens it as `/workspace`; `.git` is `/workspace/.git` ([[Plugin sandbox]]) |
| `files.cache` | `${data}` |
| `programs.always` | `git>=2.38` (`git merge-tree --write-tree` needs 2.38) |
| `programs.detect` | `git-lfs` (declared, unused) |
| `network` | `https://github.com` |
| `secrets` | none |

- A repository whose `.git` is outside `${workspace}` (the workspace is a subfolder of a repo, or `.git` is a file that points elsewhere) is outside the grant. Git detects it by comparing paths and answers `outside`; the comparison is untested for junctions, `subst` drives and 8.3 names.
- Git runs under the clean environment of [[Plugin sandbox]]: `HOME` is a temporary folder per run and `PATH` holds only the folders of granted programs. A repository's hooks never run: `core.hooksPath` points every run at the plugin's own empty folder.

## Tests
`plugins/git/backend/src/tests/` holds the cargo tests; `plugins/git/test/` holds the vitest tests, with a fake backend and shell; `pnpm smoke` (`scripts/runner-smoke.mjs`) runs the component through the real runner.
