# Git plugin

**Git lends the Dev starter its repository tools: the agent's `git.*` tools (five that read, four that write), a Git tab with a Changes pane, a diff view, History, Blame and Conflict, a branch switcher in the top bar, and colours, change bars and blame marks in Files' editor.** It is a plugin, not the core ([[App shell and workspace]]); this page is for people who build it and for authors of plugins that sit beside it. It follows the structure of [[Files plugin]] and lives in `plugins/git/` (`README.md`, `GUIDE.md`, `plugin.json`).

## What it does

| Part | In short | Mockup |
|---|---|---|
| Agent tools | `git.status`, `git.diff`, `git.log`, `git.show`, `git.blame` read; `git.stage`, `git.unstage`, `git.commit`, `git.push` write. Bounded JSON answers | not drawn |
| Git tab, Changes pane | the changed files in four groups, Stage and Unstage, a commit box and Push, with a diff view; History, Blame and Conflict sections | [papote/dev#dev-changes](../../../.papote/design/papote/dev/dev-changes.html) |
| Branch switcher | the chip in the top bar: switch, create, track a remote branch, fetch | [papote/dev#dev-branch](../../../.papote/design/papote/dev/dev-branch.html) |
| Files' editor and tree | change bars against HEAD and blame marks in the editor's gutter, a colour and a status letter on the Explorer's rows | [papote/dev#dev-terminal-blame](../../../.papote/design/papote/dev/dev-terminal-blame.html) |
| Blame gutter | a mark per run of lines in Files' editor, naming the conversation that wrote it | [papote/dev#dev-terminal-blame](../../../.papote/design/papote/dev/dev-terminal-blame.html) |
| Edge states | no repository, `.git` outside the workspace, bare repository, git missing | [papote/dev#dev-start](../../../.papote/design/papote/dev/dev-start.html) |

- It is one of the Dev starter's three plugins (Files, Git, Runner) ([[Files plugin]], [[Runner plugin]]).
- The backend is a Rust wasm component (`backend.kind: "wasm"`). It runs `git` as a program, as the person, with no OS wall and a clean environment ([[Plugin sandbox]]). The Git plugin's own code cannot reach anything but through the runner's checks.
- Tools are `git.<tool>` for people and files, `git__<tool>` on the wire ([[Plugin manifest]]).
- Every limit is a setting ([[Design principles]]).
- The worktree per conversation is the core's `conversation.workingFolder` slot; Git does not fill it yet ([[Conversations and agents]], [[Core slot handlers]]). The workspace folder is the only folder Git works in.

## Contributions
From `plugins/git/plugin.json`, version 0.2.0 ([[Plugin anatomy]], [[Plugin manifest]]):

| Slot | Id | Content |
|---|---|---|
| `shell.tab` | `git` | the Git tab (`views/tab.js`) |
| `shell.pane` | `changes` | the Changes pane in the tab's rail (`bar: tab:git`), with a `badge` handler (the number of changed files) |
| `shell.status` | `branch` | the branch chip, `area: "workspace"`: drawn in the top bar right after the workspace switcher, before the header tabs (`views/branch.ts`; the view watches the repository's own files, below) |
| `files.editor.gutter` | handler `gutter` | blame marks, `when: { setting: { blame: true } }` |
| `files.tree.decorations` | handler `decorations` | a tone and a letter on the Explorer's rows, `when: { setting: { treeColours: true } }` |
| `files.editor.changes` | handler `line.changes`, `live: true` | change bars against HEAD, live as you type, `when: { setting: { changeBars: true } }` |

## The agent's tools
Five read: `status`, `diff`, `log`, `show`, `blame`. Four write: `stage`, `unstage`, `commit`, `push`. They answer JSON text, set `isError` on failure and refuse an unknown argument (`unknown argument "x": git.<tool> takes …`). Each works in the workspace folder, or in the folder `_meta["papote/workingFolder"]` names when it lies inside the workspace.

| Tool | Does |
|---|---|
| `git.status` | branch (null when detached), upstream, ahead, behind, every change with `staged` and `unstaged` letters (`?` both = untracked), conflicts, an operation in progress, `branches` (always an array, with `branchesTotal` and `branchesTruncated`), remotes, 5 recent commits |
| `git.diff` | one file or the whole change, against HEAD or `staged`; a whitespace option; cut at `maxAgentDiffKB` with `truncated` set; `binary` and `whitespaceOnly` flagged. `base` is refused |
| `git.log` | commits of a branch or of one file (followed through renames), `limit`, `-S` search |
| `git.show` | one commit: message, files, patch up to the cap |
| `git.blame` | a range of a file: commit, author and the conversation. Rows are ranges of lines, without the text. A SHA-256 repository is blamed too. A blame over 2 MiB of rows is refused with the advice to blame a range |
| `git.stage`, `git.unstage` | `paths` (files or folders, relative to the repository's top, taken literally, never as patterns) or `all: true`. `stage` is `git add`; `unstage` is `git restore --staged`, or `git rm --cached` before the first commit. `stage` is refused `markers` when a conflicted file it covers (by path, a folder above it, or all) still has a `<<<<<<<` line, since staging marks a conflict resolved |
| `git.commit` | `message`, `amend?`: `git commit -F -`, hooks and signing off. Refused: `operation`, `conflicts`, `empty-message`, `invalid-message`, `nothing-staged` (not for an amend), `no-commits` (amend), `no-identity` |
| `git.push` | `remote?`, `branch?`, `setUpstream?`: never forced, https only. See [Push, pull and credentials](#push-pull-and-credentials) |

`git.diff` arguments:

| Argument | Type | Meaning |
|---|---|---|
| `path` | string | a changed file; none: the whole change (a file list first when over `maxDiffKB`) |
| `against` | `"head"` (default), `"staged"` | what to compare to |
| `whitespace` | `all`, `ignore-change`, `ignore-all`, `ignore-cr-at-eol` | how whitespace counts |

- **The approval level decides.** `plugin.json` sizes the writes (`stage`, `unstage`, `commit` medium; `push` large; the reads are small) and the conversation's approval level decides whether a call asks on a card first: at Allow they run unasked, apart from a tool's first call in the workspace ([[Plugin manifest]] › tools). A refusal is the tool's error, `<reason>: <message>`.
- **The trailer.** A commit an agent makes carries `Papote-Conversation: <id>`: `git.commit` reads the conversation from the call's `_meta["papote/conversation"].id`, checks it (letters, digits, `-` and `_` only; an id with a newline is not written) and commits with `--trailer Papote-Conversation=<id>`. The pane's commit is the person's and has none. Blame finds the commit and the trailer gives the conversation. Lines an agent wrote and the person committed are shown as the person's. An uncommitted line's `conversation` is null.
- **Results are bounded** by settings (`maxAgentDiffKB`, `commitsListed`, `maxBlameKB`) and say what was cut. The core's result cap cuts the rest ([[Token savings]]).
- **No answer contains a credential:** `user:password@` is removed from URLs in git's messages.
- **Hardening on every run:** `-c core.fsmonitor=false`, `--literal-pathspecs`, `--end-of-options` where git takes it, revisions starting with `-` refused, `GIT_OPTIONAL_LOCKS=0`, `-c safe.directory=<workspace path>` (never `*`), and, on every run, `-c core.hooksPath=${data}/git-no-hooks` (an empty folder of the plugin's own, so hooks never run), `credential.helper=`, `core.askPass=`, `protocol.allow=never`, `protocol.ext.allow=never`, `protocol.file.allow=always`, `protocol.https.allow=always` and `submodule.recurse=false`. `--no-textconv --no-ext-diff` follows every `log`, `show` and `diff`, and `--no-textconv` every `blame`. Before the first command of a call that could run something (anything but `rev-parse`, `config`, `check-ref-format`), `git config --list --show-scope --includes -z` is read once per call, and the call is refused, naming the key and the `git config --unset-all` that removes it, when the repository's own config (scopes `local` and `worktree` only; the system's, where Git for Windows names Git LFS, is not looked at) sets `filter.*.{clean,smudge,process}`, `diff.*.{textconv,command}`, `diff.external`, `merge.*.driver`, `remote.*.{uploadpack,receivepack}`, `core.{sshCommand,gitProxy,alternateRefsCommand}`, `url.*.{insteadOf,pushInsteadOf}`, any `protocol.*`, `gpg.program` or `gpg.*.program`, `include.path` or `includeIf.*.path`, and also any `credential.*` (a helper, URL-scoped ones included), `core.askPass`, `remote.*.vcs` or `trailer.*.command` and `.cmd` (a commit's `--trailer` runs `git interpret-trailers`): each can make git run a program as the person, outside the sandbox (`plugins/git/backend/src/hardening.rs`; `git.rs`). A second list is refused only for the commands that reach a remote (`fetch`, `push`, `pull`, `ls-remote`, `clone`): any `http.*` or `http.<url>.*` key except the tuning ones (`postBuffer`, `lowSpeedLimit`, `lowSpeedTime`, `version`, `maxRequests`, `minSessions`, `noEPSV`, `userAgent`, `keepAlive`), and `remote.<name>.proxy*`, since they can send the connection, and the Git token, elsewhere than the core's proxy or weaken its TLS checks; reads keep working in such a repository. The environment is closed too: the plugin's runs may add only `GCM_INTERACTIVE` and `GIT_PLUGIN_TOKEN` (`ENV_ALLOWED`). The workspace's host path is learnt once per start with `git rev-parse --sq-quote ${workspace}`: the runner replaces `${workspace}` in arguments and keeps host paths out of the component.
- **A clean home.** Git sees no `~/.gitconfig`, so `core.autocrlf`, aliases and global ignore files do not apply; the tool guide tells the agent so. There is no `~/.ssh`, ssh-agent or credential manager either.
- **Time.** `timeoutReadS` bounds each reading git command (maximum 110 s: a tool call has 120 s in all). A view handler call has a 12 s budget for its git commands (`HANDLER_MS`; a handler has 15 s). The agent's `git.push` has 100 s, and the read after a write 10 s.

## The tab and the Changes pane
- **Changes** groups `git status` into **Conflicts**, **Staged**, **Changes** and **Untracked**. Each row has its status letter and its added and removed lines. Each file row ends in **Stage** (Changes, Untracked, and Conflicts, where it marks the file resolved) or **Unstage** (Staged); the same button on a folder or a group acts on everything beneath it, sending `all: true` only when the group is all there is to act on, else its paths. Conflicts has no Stage on a folder or the group (staging a folder would mark every conflict resolved, markers included). Above the list: the branch, Refresh, the filter, the counts, the **commit box** (a message, Ctrl+Enter commits, **Amend the last commit**, **Commit**) and **Push** (`↑n` when ahead; a `no-upstream` answer offers **Publish branch**). One write runs at a time and its answer is said under the box; `no-identity` and `credentials` are said in words of the settings. Discard comes later. Only a Git tab exists; Git lends no Changes pane into Files' tab.
- **The badge** (the number of changed files) sits on the pane's rail button.
- **A row opens its diff** in `ui-diff` ([[Code editor widget]]): **Unified | Split**, the staged or unstaged side, an untracked file as all added, **Open in editor** (a link to Files' tab). Binary files, files above `maxDiffKB` and whitespace-only changes are said instead of drawn. The whitespace option is `ui-diff`'s `whitespace` prop ([[Diff widget]]), so lines that differ only in whitespace are no hunk, and it changes the counts too.
- **History, Blame and Conflict** (`views/explore.ts`, `backend/src/explore.rs`): under the overview, **History** is a `ui-commit-list` with a graph of the current branch (`history { skip?, limit?, path?, rev? }`, pages of at most `commitsListed`, **Load older commits**). **Blame** (`/w/<ws>/git/<path>?view=blame`, from **Blame** in a diff's toolbar) is a `ui-blame` over the file as it is in the working folder (`blame { path }`; states `no-commits`, `missing`, `binary`, `too-large`, `untracked`). A file in **Conflicts** opens as a `ui-conflict` (`conflict { path }`): when every conflict has a choice, the text is written to the working folder with `resolve { path, text }` (never through a link, never creating a file), and not staged until the person presses **Mark as resolved**. A section keeps only the answer of the last file asked for. Not built: the history of one file in the tab, a commit's own page.
- **Refresh.** The pane reads on opening, on an address change, on **Refresh**, and when another Git view reads something new (`view.event` `changes` with the status's fingerprint). The branch chip also watches the repository's own files through Papote (`watchPaths`: `.git/HEAD`, `.git/index`, `.git/packed-refs`, `.git/refs/heads/`), so a switch or a commit made in a terminal shows within a second or two; a look every ten minutes stays under it, and every minute where the watch is refused. The badge is asked again at once on the view event `badge.changed`. A file staged and then changed again is in both groups. Untracked files are listed one by one. Rows are links, up to 5000 drawn.
- **Edge states** shown: not a repository, a `.git` outside the workspace, git missing, a bare repository.
- Icons: the shell lacks `git-branch` and `git-compare`, so `share-2` and `file-code` stand in.

## Compare two refs
*(Built 2026-12-10.)* A read-only view of the Git tab that shows what a pull request would: the files changed from the merge base of `base` and `head` to `head` (`base...head`, never from `base`'s tip). Another plugin opens it by address, since it cannot call Git's handlers. Code: `plugins/git/backend/src/compare.rs`, `views/compare.ts` (drawn by `gitTab.ts`), `shared/compare.ts`; tests `backend/src/tests/compare_tests.rs`, `test/compare.test.ts`; reference in `plugins/git/README.md`.

| Route | Shows |
|---|---|
| `/w/<slug>/git?view=compare&base=<ref>&head=<ref>` | the changed files, each with its letter, `+added −removed`, `binary` and where a rename came from, each row a link to the next route; the first 1,000 rows drawn |
| `/w/<slug>/git/<path>?view=compare&base=<ref>&head=<ref>` | that file's diff in `ui-diff` (Unified or Split, the whitespace option; binary, submodule, whitespace-only and over `maxDiffKB` said instead, with **Load the diff**); **All files** goes back |

- **From a view:** `navigate({ route: workspaceLink(["git"], { view: "compare", base, head }) })`, which is `papote:git?view=compare&base=…&head=…` and needs no slug; both values are percent-encoded (`feature%2Fx`).
- **Refs:** what `git check-ref-format --allow-onelevel` takes (a branch, a tag, `origin/x`, `refs/pull/12/head`, a hash or a prefix of one, `HEAD`), at most 256 bytes, never starting with `-`, no revision syntax (`~ ^ : @{ ..`). Resolved with `git rev-parse --verify --quiet --end-of-options <ref>^{commit}`; later commands name commits by full hash only, so nothing from the address reaches git as an option.
- **A name no ref has** falls back to the remote-tracking branch of that name when exactly one remote has it (`x` → `origin/x`, said in the view). Otherwise `missing-ref`, naming it, with "fetch it first" (Fetch in the branch switcher, or `git fetch` in a terminal): Git never fetches for a comparison. Other answers: `bad-ref`, `no-merge-base`, and the repository's states.
- **Caps:** at most `maxStatusFiles` files (`truncated` says when more; `more` when git's output passed the runner's cap); a side read up to 2 MiB; both handlers within the view call's 12 s (`HANDLER_MS`).
- **Following a checkout:** the view reads again on Refresh and after a fetch (the `branch` notice), and Git already notices a checkout through `watchPaths` (above), so no "branch changed" call between plugins is needed.
- **Not built:** a commit list of the range, comments, choosing the refs in the tab, opening the file at `head` in Files' editor.
## The branch switcher
The chip shows the workspace folder's branch with ahead (↑) and behind (↓) counts. A detached HEAD is a short hash; a rebase, merge, cherry-pick or revert in progress is in amber and blocks switching. Its dropdown, with a filter:

- **Switch** to a local branch.
- **Create a branch from here** and switch to it.
- **Track a remote branch:** check out `origin/x` as a local tracking branch.
- **Fetch.**
- A remote URL with spaces keeps its whole text (the remotes are read split at the tab). A branch checked out in a conversation's worktree is greyed with a lock: git refuses to check a branch out twice. A conversation is named by its worktree's slug.
- A switch that would overwrite uncommitted changes is refused with the files and a link to Changes. Git never stashes.

These are Git's first writes. The backend (`branches.rs`, `switch.rs`, `fetch.rs`) serves view-only handlers for them, with no agent tools: `branches`, `branch.switch`, `branch.create`, `branch.track` and `fetch`.

- **`branches`** answers the current branch, ahead and behind, `dirty`, the `operation` in progress, the local branches (upstream, counts, the worktree that has one checked out), the remote branches no local branch stands for, and the remotes with `lastFetch` (from the time of `FETCH_HEAD`, null if it does not name the remote). A rebase names its branch (`operation.branch`, read from `rebase-merge/head-name` or `rebase-apply/head-name`, as HEAD is detached meanwhile) and `onto`. At most `branchesListed` local and as many remote branches, most recent first.
- **Writes** answer `{ ok: true, …, list }` or `{ ok: false, reason, message }`. Reasons: `operation`, `overwrite` (with the files), `elsewhere`, `not-found`, `exists`, `invalid-name`, `conflicts`, `locked`, `no-remote`, `credentials`, `ssh`, `host-not-granted`, `unreachable`, `timeout`, `failed`, and the repository's states (`not-repository`, `outside`, `bare`, `git-missing`). A write that worked sends the `view.event` `branch`.
- **Fetch never prompts:** it clears the credential helpers and the askpass program, sets `GCM_INTERACTIVE=never` and runs ssh in batch mode. A remote that wants a password and has no Git token answers `credentials` (or `ssh`, `host-not-granted`) at once. Fetch works from `https://github.com` (the only host the core's proxy lets through; with the Git token when one is set) and from local or public remotes, without the token. Every other transport is refused at the protocol level (`protocol.allow=never`): an ssh remote answers `ssh` ("not supported yet"), and `git://`, `ext::` and the rest answer `failed` with "Git fetches only over https and from local folders: fetch this remote in a terminal" (`fetch.rs`). See [Push, pull and credentials](#push-pull-and-credentials).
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
  - any other commit: grey circle; a click opens a card the editor draws (`action: { card }`: `<hash> · <summary>`, then author, date and lines);
  - uncommitted lines: amber pencil.
- **At most 5,000 markers** (the editor's limit). **No markers** for an untracked or missing file, a folder that is not a repository, no commits, or git missing. Above `maxBlameKB`, one amber warning on line 1, "… too large to blame".
- **Unsaved edits:** the markers move with the edits (the editor does it); new lines have none until saved.
- **Time:** the gutter's git commands share 8 s (Files' slot call has 10 s).

What the mockup draws and the editor does not:
- The popover's entries Open the commit, Open the conversation and Why is this here?: Open the commit has no route in the Git tab, and a `popover` action (a contributor's view) is still not run. The editor does follow a `link`, open a `card` and send a `handler` as its `action` event ([[Code editor widget#Extension points]]).
- No blame column with hash, author and time, and no colour per commit (three tones only; in the dark theme the accent icon is barely lighter than the grey circles).
- A marker at every row start, which is busy on files with many small commits; up to three markers of one line are drawn side by side.
- No "Blame on | off" chip or palette command: the setting is the switch.
- Tooltips are English with ISO dates: a slot contributor gets no locale.
- The link opens the file with the conversation beside it, not `[[conversation:<id>#<entry>]]`: the trailer has no message number.

## Colours and change bars in Files
Two more contributions to Files' slots ([[Files plugin]]); both are asked through the core's `slot.call` and share the 8 s of `gutter`.
- **`files.tree.decorations`** → `decorations` (`decorations.rs`): `{ items: [{ path, letter, tone, title }] }` from one `git status` (every untracked file listed, at most `maxStatusFiles`, conflicts first): conflict `!` danger; untracked `U` success; added `A` success; deleted `D` danger; renamed `R` primary; modified `M` warning. Ignored files get none (Files dims them). Not a repository: no item. Files draws a folder with the most severe tone inside it. The setting `treeColours` turns it off.
- **`files.editor.changes`** → `line.changes` (`linechanges.rs`), `live: true`, args `{ path, rev, version | base, text? }`: the saved file, or the editor's whole text while typing, compared by lines (Myers, line endings normalised) with the file at HEAD. It answers `{ items, rev }` with `added`, `modified` and `removed` items (`removed`: `from == to` is the line it followed, 0 before line 1, with `count`); a file not in HEAD and not ignored is `added` whole. No item: no commits yet, not a repository, an ignored or binary file, or one over `maxBlameKB`. Past 1,000 changed lines the whole file is one `modified` item; at most 5,000 items. HEAD's text is kept for 8 files, per path and commit, and only what HEAD's blob decides is cached, so a file saved or taken out of `.gitignore` gets its bars while HEAD stays. The setting `changeBars` turns it off.

## Settings
The form Papote draws from the manifest's `settings` ([[Plugin manifest]]), stored in `.papote/settings/git.json`, overrides only.

| Setting (key) | Default | Meaning |
|---|---|---|
| Git token (`token`) | none | A secret (type `secret`), kept in Papote's secret store, never in the settings file. Used for fetch and push over https, only for `https://github.com` ([Push, pull and credentials](#push-pull-and-credentials)) |
| Commit author name, email (`userName`, `userEmail`) | empty | What a commit is made as, ahead of the repository's own `user.name` and `user.email` (Git runs without `~/.gitconfig`); a commit is refused `no-identity` when neither gives one |
| Blame in the editor (`blame`) | on | Gutter marks in Files' editor |
| Colours in the Files tree (`treeColours`) | on | Colours and status letters on the Explorer's rows |
| Changed lines in the editor (`changeBars`) | on | Change bars against HEAD in the editor's gutter, live |
| Commits listed (`commitsListed`) | 50, 1 to 500 | History rows read by `git.log` |
| Diff whitespace (`whitespace`) | `all` | `all`, `ignore-change`, `ignore-all`, `ignore-cr-at-eol`; staging always takes the real change |
| Largest diff shown (`maxDiffKB`) | 512 KB, 1 to 2048 | Above it: the file list, each file loaded on its own |
| Largest diff the agent gets (`maxAgentDiffKB`) | 64 KB, 1 to 1024 | `git.diff` and `git.show` cut the patch and say so |
| Files listed in Changes (`maxStatusFiles`) | 5000, 1 to 10000 | Above it a count and the advice to ignore the folder |
| Largest file blamed (`maxBlameKB`) | 1024 KB, 1 to 2048 | Above it the gutter says "too large to blame" |
| Context lines (`diffContext`) | 3, 0 to 100 | Unchanged lines around each change |
| Branches listed (`branchesListed`) | 200, 1 to 2000 | Most local and most remote branches in the switcher |
| Time a read may take (`timeoutReadS`) | 15 s, 1 to 110 | Each reading git command is stopped after it |

The backend clamps each size setting to its maximum (`limits.rs`), so an answer stays under the 4 MiB line. Two limits are fixed: `status` lists 5 recent commits, and its branch list is capped by `commitsListed`.

## Permissions
Granted when Git is added ([[Plugin manifest]]):

| Key | Content |
|---|---|
| `files.read`, `files.write` | `${workspace}`. The runner pre-opens it as `/workspace`; `.git` is `/workspace/.git` ([[Plugin sandbox]]) |
| `files.cache` | `${data}` |
| `program:git` | `>=2.38` (`git merge-tree --write-tree` needs 2.38) |
| `program:git-lfs`, `optional` | declared, unused |
| `network:https://github.com` | the one host the core's proxy lets through |
| `secret:token` | the Git token: given to git by reference, so the plugin never sees it, and only to github.com |

- A repository whose `.git` is outside `${workspace}` (the workspace is a subfolder of a repo, or `.git` is a file that points elsewhere) is outside the grant. Git detects it by comparing paths and answers `outside`; the comparison is untested for junctions, `subst` drives and 8.3 names.
- Git runs under the clean environment of [[Plugin sandbox]]: `HOME` is a temporary folder per run and `PATH` holds only the folders of granted programs. A repository's hooks never run: `core.hooksPath` points every run at the plugin's own empty folder.

## Push, pull and credentials
Git's writes that reach a remote are `push` (the Changes pane's button and the agent's `git.push`) and `fetch` (the branch switcher's). **Pull is not built**: fetch, then integrate in a terminal. The code that runs them is `edit.rs`, `fetch.rs` and `network.rs`; the options that keep git from running a program are in `hardening.rs`.
- **Never forced.** The refspec has no `+` whatever `remote.<n>.push` says, `push.followTags` is off, hooks are off (`--no-verify`) and a rejected push answers `rejected`. The branch (default the current one) goes to its upstream; with `setUpstream`, or a named `remote`, to the same name on the remote (default the upstream's remote, else `origin`, else the only remote), `-u` with `setUpstream`. A branch with no upstream answers `no-upstream`; the pane offers **Publish branch**.
- **A push goes only over https.** A push to a local folder would run that folder's `pre-receive`, `update` and `post-receive` hooks as the person, outside the sandbox: git clears the `-c` options for the receiving side, so no option from this side can stop them. So the push reads every push URL (`git remote get-url --all --push`) and answers `not-https` before git runs when any is not https (a local path, `file://`, ssh…). The push run also carries `-c protocol.file.allow=never` (after every run's `protocol.file.allow=always`) and `--recurse-submodules=no`, so a URL changed between the check and the push cannot reach a folder either. A fetch from a local folder still works (`git-upload-pack` runs no hook) and never carries the token.
- **The token.** The plugin declares the secret `token` (the setting **Git token**, in the plugin's settings or Settings › Secrets). A run names it in its environment, `GIT_PLUGIN_TOKEN=secret:git/token`, which the runner replaces, so the plugin never sees the value. Git reads it through a credential helper given on the command line, scoped to `https://github.com` (`credential.helper=` and `core.askPass=` stay empty for everything else, and a repository's config may not name a helper). Only a run whose every URL (every push URL, for a push) is `https://github.com/…` gets it. When the runner refuses the reference (no token set, the secret store locked) the run is made again without it, so public remotes and local fetches work; a private one answers `credentials`, whose message says to set the Git token.
- **A repository's connection keys.** A repository whose own config sets an `http.*` key other than the tuning ones, or `remote.<n>.proxy*`, is refused for `fetch` and `push` before git runs: the token would ride on that connection. Reads still work.
- **Refusals.** `no-upstream`, `detached`, `no-commits`, `no-remote`, `not-found`, `invalid-name`, `not-https`, `rejected`, fetch's network reasons (`credentials`, `ssh`, `host-not-granted`, `unreachable`, `failed`) and `timeout`. A push stopped for time answers `timeout`, saying it may have reached the remote: Fetch to check. A push in the pane shares the handler's 12 s; the agent's `git.push` has 100 s.
- **After a success** the plugin sends the view events `changes` (always, even when the fingerprint is unchanged) and, after a `commit` or `push`, `branch`; the tools send the same.

## Tests
`plugins/git/backend/src/tests/` holds the cargo tests; `plugins/git/test/` holds the vitest tests, with a fake backend and shell; `pnpm smoke` (`scripts/runner-smoke.mjs`) runs the component through the real runner.
