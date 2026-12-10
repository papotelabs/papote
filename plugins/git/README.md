# Git

The workspace's Git repository, slices G1, G1b and G2 of the wiki's [[Git plugin]] page: the
agent's read-only tools `git.status`, `git.diff`, `git.log`, `git.show` and `git.blame`, its
writing tools `git.stage`, `git.unstage`, `git.commit` and `git.push` (the approval level decides
whether each asks on a card first; see [Staging, commit and push](#staging-commit-and-push-g2))
(`git__status`… on the wire), and the **Git tab** with its **Changes** pane (a tree with Stage, Unstage, a commit box and Push) and diff
view, the **blame gutter** in Files' editor, and the **branch switcher** in the top bar. All answered by running **git** through the runner's `papote:plugin/process`
(`crates/papote-plugin-runner/wit/plugin.wit`). The backend is a WebAssembly component in Rust
(`backend/`), as Files' and the Wiki's are; the views are TypeScript (`views/`).

## Build, test, run

- `pnpm build` (or `pnpm build:plugins` at the root): esbuild bundles `views/tab.ts`,
  `views/pane.ts` and `views/branch.ts` into `dist/views/`, and `scripts/build-backend.mjs` builds
  `backend/` for `wasm32-wasip2` into `dist/backend/git.wasm`; `plugin.json` names all four.
- `pnpm typecheck`: the views, `shared/` and `test/`.
- `pnpm test`: vitest on the views (`test/`: their logic, and the tab and the pane against a
  stand-in shell and backend), then `cargo test` on the backend, natively. The parsers are tested on samples of git's
  formats, the tools through the protocol against real temporary repositories, with the `git` on
  PATH run as the runner runs it (`/workspace` mapped to a temp folder, `${workspace}` replaced,
  a clean home). `pnpm lint`: clippy, warnings refused.
- `pnpm smoke`: the built component in Papote's real runner (`papote-target/debug/papote-plugin-runner`, beside the repository),
  git granted with its path recorded, against a small repository: every tool once, the tab's
  handlers and `gutter`, and the branch switcher's handlers against a folder remote.

## The Git tab

- **`shell.tab` `git`** (`views/tab.ts`, `gitTab.ts`) and the **`shell.pane` `changes`** in its
  rail (`bar: tab:git`, `views/pane.ts`), with the rail button's `badge` (the handler `badge`: the
  number of changed files). Only a Git tab: no pane is lent into Files' tab (decision 6).
- **Changes** groups `git status --porcelain=v2 --untracked-files=all` into Conflicts, Staged,
  Changes and Untracked, each file with its letter and, for tracked files, its added and removed
  lines (two `--numstat`s). At most `maxStatusFiles` files are listed; above it the pane says how
  many there are and shows a filter (words of the path, read again by the backend). Above the
  list: the branch, Refresh, the filter, the counts, the **commit box** and **Push**. The list is
  a virtual `ui-tree` (`views/changeList.ts`, rows in `changeTree.ts`): a row per non-empty group (with
  its count), per folder and per file, folders open until closed (kept across reads). A file's
  row shows its name, the renamed-from path, the counts and the status letter, and ends in an
  icon button: **Stage** (Changes, Untracked, and Conflicts, where it marks the file resolved) or
  **Unstage** (Staged). The same button on a folder acts on every file beneath it, and on a group
  on all of it: `all: true` when the group is all there is to act on (no filter, nothing cut off,
  no conflict, and for Changes or Untracked the other of the two empty: `git add --all` would take
  both), else its paths. The Conflicts group has none.
  - **Commit box:** a multi-line message (Ctrl+Enter commits), **Amend the last commit** and
    **Commit**, on when there is a message and a staged file (or Amend, or a filter or a cut-off
    list that may hide them). **Push** (`↑n` when ahead) shows when a branch is checked out; a
    `no-upstream` answer offers **Publish branch** (`push { setUpstream: true }`).
  - One write at a time: the buttons are off while it runs. Its answer is said under the box
    ("Committed 4e1c2a9", "Pushed to origin/main", "Already up to date") or, refused, in danger
    tone with the backend's sentence, except `no-identity` (set Commit author name and email) and
    `credentials` (set the Git token), said in words of the settings. The pane then reads the
    repository again; the backend's `changes` notice makes the tab and the branch switcher do too.
  - **Selecting several files** (`views/changeList.ts`, logic in `selection.ts`): the tree is
    `multiselect`, so the shell does the gestures and the view decides what stays selected. Only a
    file's row is ever selected; a group or a folder stands for the files beneath it.
    - A click selects one file and opens its diff. **Ctrl+click** (⌘ on macOS) takes a file into
      or out of the selection; **Shift+click** selects the files from the anchor (the row last
      clicked without Shift) to the row, **Ctrl+Shift+click** adds them. The diff shown is the
      last file clicked, with a modifier too, unless the click took it out of the selection.
    - On a **group or a folder**: a plain click opens or closes it and leaves the selection as it
      is. Ctrl+click selects every file beneath it, opening it and the folders in it so that they
      show, or takes them all out when all were selected. Shift+click selects the range and every
      file beneath it. A closed folder inside a range is passed over.
    - Keyboard: **Shift+↑ ↓** extend from the anchor (onto a folder, only the files between: an
      arrow opens nothing), Ctrl+Space toggles the focused row, **Ctrl+A** selects every file
      shown, **Escape** falls back to the focused row (nothing, on a group or a folder).
    - What is selected is what shows: a file hidden by closing its folder, or gone after a read,
      leaves the selection. The anchor is kept by its row's key, not the shell's index, so a
      folder opened above it or a new read does not move it. When the work area moves to another
      file, that file becomes the selection unless the selection holds it already.
  - **The right-click menu** (`views/menu.ts`; also the Menu key and Shift+F10): a `ui-menu` of
    the view's own at the point of the tree's `contextmenu`. It acts on the row, or on the whole
    selection when the row is in it; a right-click outside the selection selects that row first.
    By the keyboard it acts on the selection, or on the focused row when nothing is selected.
    - Entries: **Open diff** (what Enter opens; **Resolve conflicts** on a conflicted file),
      **Open in editor**, **Blame**, then **Stage** and **Unstage**. One that does not apply is
      greyed, not hidden: the first three need exactly one file (the editor and the blame, one
      that is not deleted; the blame, one that is tracked); Stage needs a file under Changes or
      Untracked, Unstage one under Staged, and both wait while a write runs. On several files,
      or on a group or a folder (the files beneath it), they say their count: "Stage 3 files".
    - A conflicted file is staged (marked resolved) only as the one file the menu is of, never
      among several nor through its folder or group, as the rows' buttons have it. A group's
      menu sends what its button sends (`all: true` when it can).
    - Off the rows, the list's own menu: **Select all**, **Stage all changes** (Changes and
      Untracked: `all: true` when the list is complete and has no conflict, else their paths),
      **Unstage all**, **Refresh**.
    - Not in the menu: **Discard changes** (the backend has no handler for it yet) and **Copy
      path** (a `ui-menu-item` cannot write the clipboard: the shell copies only on a press of a
      `ui-copy-button`, and Git has no `clipboard.write` grant). "Reveal in Files" is Open in
      editor: Files' tab opens on the file.
  - Discard comes later.
- **The address:** `/w/<ws>/git/<path>?side=staged|unstaged|untracked|conflict`. A click or Enter
  on a file row `navigate`s to its `papote:git/…` link (a pane cannot know its workspace's
  address otherwise); on a folder or a group it opens or closes it. The overview is
  `/w/<ws>/git`.
- **The diff:** `file { path, from?, side, whitespace? }` says what the change compares (staged:
  HEAD against the index; unstaged: the index against the working folder; untracked: nothing
  against it; conflict: HEAD against it), its counts, binary, submodule, the sides' sizes against
  `maxDiffKB` (above: the counts and **Load the diff**) and whether the change is none once
  whitespace is ignored. `ui-diff` reads each side itself through `side.open { path, ref }` and
  `side.read` (`ref`: `head`, `index`, `worktree`, `empty`), as the editor reads a file: the text
  whole up to 512 KiB, in parts above it, a side over 2 MiB answered as too large. Controls:
  which change (a file staged and changed again has both), **Unified | Split** (unified on a
  compact view until chosen), the whitespace option (the `whitespace` setting until chosen),
  **Open in editor** (`papote:files/<path>`, Files' tab), Refresh, previous and next change.
- **Whitespace:** the option is passed to `ui-diff` as its `whitespace` prop (`all`,
  `ignore-change`, `ignore-all`, `ignore-cr-at-eol`, as git's `-b`, `-w` and `--ignore-cr-at-eol`):
  the shell compares the lines under it, so lines that differ only in whitespace are no hunk, and
  the sides are read as they are (`side.open` and `side.read` take no `stripCr`). The option also
  changes the counts, and a change that is only whitespace is said in place of the diff.
- **Refresh:** when the tab opens or its address changes, on Refresh, and when another of Git's
  views read something new (`view.event` `changes` with the status's fingerprint). The branch
  chip also watches the repository's own files through Papote (`watchPaths`: `.git/HEAD`,
  `.git/index`, `.git/packed-refs`, `.git/refs/heads/`), so a switch or a commit made in a
  terminal shows within a second or two; a look every ten minutes stays under it, and every
  minute where the watch is refused. The rail's badge is asked again at once when the backend
  sends the view event `badge.changed` (with every `changes` event), and when the plugin restarts.
- **Time:** a handler has 15 s; its git commands share 12 s (`handlers.rs`, `HANDLER_MS`), each
  getting what is left, at most `timeoutReadS`. `changes` runs about five (the workspace's path
  once per start, `rev-parse` twice, `status`, two `--numstat`s); a `--numstat` that fails or
  runs out of time leaves the rows without counts.
- **Edge states:** `changes` answers `{ state, message }` for a folder that is not a repository,
  a repository whose top or `.git` is outside the workspace's folder, a bare one, git missing or
  not granted, a read that ran out of time or failed; the pane and the tab say what it is and what
  to do. No commits yet and detached HEAD are shown on the branch line.

## Colours and change bars in Files

Two more contributions to Files' slots (`plugin.json`, `contribute`); both are asked through the
core's `slot.call` and share `GUTTER_MS` (8 s) like `gutter`.

- **`files.tree.decorations`** → the handler `decorations` (`backend/src/decorations.rs`), args
  `{}`, answers `{ items: [{ path, letter, tone, title }] }` from one `git status` (every untracked
  file listed, at most `maxStatusFiles`, conflicts first): conflict `!` danger; untracked `U`
  success; staged new file (or a copy) `A` success; deleted `D` danger; renamed `R` primary,
  "Renamed from <old>"; modified `M` warning, "Modified (staged / not staged / staged and not
  staged)". Ignored files get none (Files dims them). Not a repository: no item; no commits yet:
  untracked and added files. On and off: the setting `treeColours` (**Colours in the Files
  tree**, on by default), the entry's `when`.
- **`files.editor.changes`** → the handler `line.changes` (`backend/src/linechanges.rs`; `changes`
  is the Changes pane's), `live: true`, args `{ path, rev, version | base, text? }`: the saved file
  from the working folder, or the editor's whole `text` while typing. It compares by lines
  (Myers, line endings normalised) with the file at HEAD and answers `{ items, rev }` (`rev`
  echoed): `added` (pure insertion), `modified` (a replacement, over the new lines whatever the old
  length), `removed` (pure deletion: `from == to` is the line it followed, 0 for before line 1, and
  `count`); a file not in HEAD and not ignored is `added` whole. No item: no commits yet, not a
  repository, an ignored, binary or `maxBlameKB`-larger file. Past 1,000 changed lines the whole
  file is one `modified` item; at most 5,000 items. HEAD's text is kept for 8 files, per path and
  commit id (`Repo.head`, read by `open_repo` already), so typing runs no `cat-file`. On and off:
  `changeBars` (**Changed lines in the editor**, on by default).

## Blame in Files' editor

- **A contribution to Files' `files.editor.gutter`** (`plugin.json`, `contribute`), the handler
  `gutter` (`backend/src/gutter.rs`), which Files calls through the core's `slot.call` with
  `{ workspace, slot, args: { path, language, version, rev } }`. Not `live`: it is asked about the
  **saved** file, when it opens, after each save and on `extend.refresh`.
- **One marker on the first line of each blame row** (consecutive lines from one commit, `blame.rs`),
  its tooltip `<hash> · <summary> · <author> · <date> · lines a to b`:
  - a commit whose `Papote-Conversation:` trailer names a conversation: `message-square`,
    tone `primary`, and a click opens it beside the file (`/w/<ws>/files/<path>?c=<id>`; `/c/<id>`
    when the workspace's slug is not one an address carries);
  - any other commit: `circle`, `neutral`, and a click opens a card drawn by the editor
    (`action: { card }`: `<hash> · <summary>`, then author, date and lines), no link, since the Git
    tab has no commit route yet;
  - lines not committed yet: `pencil`, `warning`.
  At most 5,000 markers (the editor's own cap per contribution).
- **Too large:** above `maxBlameKB`, one `triangle-alert` marker on line 1, "… too large to blame".
  A file git does not know, a folder that is not a repository, a branch with no commits or git
  missing answer no marker; a failed or timed-out blame is the handler's error, which Files logs.
- **Unsaved edits:** nothing hides. The editor maps the saved file's markers through the edits,
  so each stays on its line; lines typed since have none until the save blames the file again.
- **On and off:** the setting `blame` (**Blame in the editor**, on by default) is the entry's
  `when: { setting: { blame: true } }`, judged by the core at each call: off, Git is not called,
  and its markers go at the file's next open or save.
- **Time:** a `slot.call` has 10 s in all (2/3 of a handler's 15 s), so `gutter`'s git
  commands share `GUTTER_MS` (8 s) rather than `HANDLER_MS`: `blame --porcelain` and one
  `log` for the trailers.
- **What the lib gives now:** the editor draws several markers on one line side by side (three at
  most), each with its own action: a `link`, a `card` (a popover of data: title, text, entries that
  link or name a `handler`) or a `handler`, which it sends to the view as the editor's `action`
  event (the core cannot call a contribution). Git uses the card for a commit that was not an
  agent's. The blame as a column of text is `ui-blame` (hash, author and age on the first line of
  each run, over the file's text), `ui-commit-list` (with `graph`) draws a history and
  `ui-conflict` a file with conflict markers; the Git tab uses all three (see "History, blame and
  conflicts in the tab").
- **Not built, and why:** the mockup's popover entries **Open the commit**, **Open the
  conversation** and **Why is this here?**: **Open the commit** has no route in the Git tab, and
  the `popover` action (a contributor's view in a `ui-slot`) is still not run. A "Blame on | off"
  chip in the editor's bar and a palette command are not slots a plugin fills; the setting is the
  switch.

## History, blame and conflicts in the tab

Three sections of the Git tab's work area (`views/explore.ts`, drawn by `gitTab.ts`), each with a
handler (`backend/src/explore.rs`, tests `src/tests/explore_tests.rs`, `test/explore.test.ts`):

- **History**, under the overview (`/w/<ws>/git`): a `ui-commit-list` with `graph`, the current
  branch's log in topological order (`git log --topo-order`, so a parent follows its children),
  each commit with its parents, author, date, a merge marked `primary` and its refs (HEAD, local and
  remote branches, tags). A select or an activate (Enter, double-click) says the commit under the
  list (short hash, subject, author, date). **Load older commits** reads the next page. Read again
  with the overview. There is no commit route in the tab yet, so a commit opens nothing.
  - `history { skip?, limit?, path?, rev? }` → `{ commits: [{ hash, short, parents, author, email,
    date, subject, conversation, refs: [{ name, kind }] }], more, skip }`. A page is at most
    `commitsListed` (50 by default, 500 at most); `skip` is how many commits come before it (at most
    1,000,000). With a `path` the log follows the file through renames and is not in topological order.
    A branch with no commits answers an empty page. A bad `rev` (starting with `-`) or `path` is the
    handler's error.
- **Blame**, `/w/<ws>/git/<path>?view=blame`: a `ui-blame` over the file's text as it is in the
  working folder (so lines not committed yet are a run with no hash, `warning` tone). A press on a
  run says its commit under the toolbar. Reached by **Blame** in a diff's toolbar (not for an
  untracked file) or by the address, and a clean tracked file has it too; **Diff** goes back.
  - `blame { path }` → `{ state: "ok", path, text, rows }` (rows as `git.blame`'s), or `{ state,
    message }`: `no-commits`, `missing`, `binary`, `too-large` (above `maxBlameKB`), `untracked`.
- **Conflict**, a file of the Conflicts group opens as a `ui-conflict` (ours, theirs or both for each
  conflict) instead of its diff; **Diff** in its toolbar shows the diff (`?side=conflict&view=diff`),
  where **Resolve conflicts** comes back. Once every conflict has a choice the text they make is
  **written** to the working folder with `resolve`; it is **not staged**: **Mark as resolved**, on
  the person's press, calls the same `stage` the pane's Stage button does (the file is then out of
  Conflicts and the tab reads the repository again). Undoing a choice turns the button off again; the
  file on disk stays as last written. The choices live in the component, so a read of the repository
  while the person chooses is the only thing that resets them (Refresh, a `changes` notice).
  - `conflict { path }` → `{ state: "ok", path, text }` with its markers, or `{ state, message }`:
    `not-conflicted` (git has no unmerged entry for it), `missing` (deleted on one side), `binary`
    (a NUL in the first 8,000 bytes, or not UTF-8), `too-large` (above 2 MiB).
  - `resolve { path, text }` → `{ ok: true, path, size, markers }` (`markers`: conflicts the text
    still has), or `{ ok: false, reason, message }`: `not-conflicted` (nothing is written, so a
    stale view cannot overwrite a file that is not in conflict), `too-large`. It replaces an existing
    regular file only (never through a symbolic link, never creating one): the host's new `write`.
- **Not built:** the history of one file in the tab (the handler takes `path`), the blame of an
  older revision, a commit's own page, and `oursLabel`/`theirsLabel` (the markers name the sides).

## Compare two refs, as a pull request shows them

A read-only view of the Git tab (`views/compare.ts`, drawn by `gitTab.ts`; `backend/src/compare.rs`;
tests `src/tests/compare_tests.rs`, `test/compare.test.ts`) that another plugin opens with
`navigate({ route })`, since a plugin cannot call Git's handlers. Its routes follow the tab's own
(`?view=` on the overview or on a file's path), so a file named `compare` never collides:

| Route | Shows |
|---|---|
| `/w/<ws>/git?view=compare&base=<ref>&head=<ref>` | the files changed between `base...head`: from the merge base of the two to `head`, as a pull request's diff (never from `base`'s tip), each with its letter, `+added −removed`, `binary` and where a rename came from; each row a link to the next route |
| `/w/<ws>/git/<path>?view=compare&base=<ref>&head=<ref>` | that file's diff in `ui-diff`, from the merge base to `head`: Unified or Split, the whitespace option, binary, submodule, whitespace-only and over `maxDiffKB` (with **Load the diff**) said instead of drawn; **All files** goes back |

From a view, `navigate({ route: workspaceLink(["git"], { view: "compare", base, head }) })`
(`papote:git?view=compare&base=…&head=…`) needs no workspace slug. Both values are percent-encoded
in the query (`feature%2Fx`).

- **The refs.** A ref is what `git check-ref-format --allow-onelevel` takes (a branch, a tag,
  `origin/x`, `refs/pull/12/head`, a commit hash or a prefix of one, `HEAD`), at most 256 bytes, and
  never starting with `-`; no revision syntax (`~ ^ : @{ ..`). It is resolved with `git rev-parse
  --verify --quiet --end-of-options <ref>^{commit}`; a name no ref has is taken as the one
  remote-tracking branch of that name, if exactly one remote has it (`x` → `origin/x`, said in the
  view). Every later command (`merge-base`, `diff`, `cat-file`) names commits by their full hash only,
  so no argument the address gives reaches git as an option.
- **Never fetched.** A ref the repository does not have answers `missing-ref`, naming it, with
  "fetch it first" (Fetch in the branch switcher, or `git fetch` in a terminal). The view reads again
  on Refresh and after a fetch (the `branch` notice).
- `compare { base, head }` → `{ state: "ok", base, head, mergeBase, files, total, listed, max,
  truncated, more, added, removed }`; `base` and `head` are `{ ref, commit, short, via? }`, `files`
  `[{ path, from?, letter, added, removed, binary? }]`, at most `maxStatusFiles` of them (`truncated`
  says when more), and `more` says git's output went over the runner's cap. The view draws the first
  1,000 rows. Or `{ state, message, which? }`: `bad-ref` and `missing-ref` (with `which`: `base` or
  `head`), `no-merge-base` (two unrelated histories), and the repository's states
  (`not-repository`, `outside`, `bare`, `git-missing`, `timeout`, `failed`).
- `compare.file { base, head, path, from?, whitespace? }` (`base` the merge base and `head` as full
  hashes from `compare`'s answer, so a moved branch cannot change what one answer pairs) →
  `{ path, from?, base, head, a, b, added, removed, binary, submodule, tooLarge, maxDiffKB, whitespace,
  noChange }`; a side is `{ ref: "commit", commit, path, size }`, or `{ ref: "empty", … }` where the
  file is not.
- `ui-diff` reads a side through `side.open` and `side.read` with `{ path, ref: "commit", commit }`
  (a full hash; anything else is refused), from `git cat-file blob <commit>:<path>`, up to 2 MiB.
- **Time.** Both handlers share the handler's 12 s like every view call (`HANDLER_MS`): `compare` is
  at most two `rev-parse` (four when a remote branch stands in), one `for-each-ref`, `merge-base` and
  two `diff`s.
- **Not built:** a commit list of the range, comments, choosing the refs in the tab, and opening the
  file at `head` in Files' editor (the working folder may be on another branch).

## The branch switcher's backend (G1b)

Git's first writes (decision 11 of the wiki's [[Git plugin]] page); the chip that calls them is
under "The branch switcher" below. **View-only, not agent tools:** the
spec gives the agent `git.branch` only in its own worktree (refused in the workspace folder,
which is all there is until G3), and a fetch as a `git.run` call with its card (G4); the agent
reads branches with `git.status`.

- **`branches {}`** (`branches.rs`): `{ state: "ok", branch, detached, unborn, head, upstream,
  ahead, behind, dirty, operation, local, localTotal, remote, remoteTotal, remotes }`, or
  `{ state, message }` with the states of `changes`. `operation` is null or `{ kind, step, total, branch, onto }`
  (step and total for a rebase only; `branch` is the branch a rebase is rebasing, read from
  `rebase-merge/head-name` or `rebase-apply/head-name` since HEAD is detached meanwhile, and `onto`
  the local branch whose tip is `rebase-merge/onto`, each null when unknown or not a rebase; a
  write's `operation` refusal carries `branch` but no `onto`). `local` rows: `{ name, current, head, date, upstream,
  upstreamGone, ahead, behind, worktree }`, `worktree` null or `{ path, inWorkspace, papote, slug }`
  for a branch checked out in another worktree. `remote` rows, the remote branches no local branch
  stands for: `{ ref, remote, name, date }`. `remotes`: `{ name, url, lastFetch }`, `lastFetch` the
  time of `FETCH_HEAD` for the remotes it names, else null. Both lists newest commit first, at most
  `branchesListed` each.
- **Writes** (`switch.rs`, `fetch.rs`) answer `{ ok: true, …, list }` (`list`: the `branches`
  answer after the write) or `{ ok: false, reason, message, … }`; a write that worked sends the
  `view.event` `branch` `{ method, branch, head }`. A bad argument is the handler's error.
  - `branch.switch { branch }` → `{ ok, branch, already?, warning? }`;
  - `branch.create { name }` → `{ ok, branch, warning? }`: a branch at HEAD, switched to,
    uncommitted changes along;
  - `branch.track { ref, name? }` (`ref` is `origin/x`) → `{ ok, branch, upstream }`;
  - `fetch { remote? }` (origin, else the only remote) → `{ ok, remote, new, updated, gone,
    behind: [{ branch, behind, was }] }`.
  - Reasons: `operation` (with `operation`), `overwrite` (with `files: [{ path, untracked }]`,
    `filesTotal`; nothing is stashed), `elsewhere` (with `worktree`), `not-found`, `exists` (track:
    with `tracks`), `invalid-name`, `conflicts`, `locked`, `no-remote`, `credentials`, `ssh`,
    `host-not-granted`, `unreachable` (fetch: with `remote`), `timeout`, `failed`, and the
    repository's states (`not-repository`, `outside`, `bare`, `git-missing`).
- **Fetch never asks:** it clears the credential helpers (the system gitconfig of Git for Windows
  names its Credential Manager) and the askpass program, sets `GCM_INTERACTIVE=never`, runs ssh in
  batch mode, and `GIT_TERMINAL_PROMPT=0` holds for every run. So a remote that wants a password
  and has no Git token answers `credentials` at once (see below for the token). HTTPS goes
  through the core's proxy, which lets only `permissions.network` through (`https://github.com`).
- **No lock of its own:** the runner hands the component one call at a time, and git's
  `index.lock` keeps another git out (`locked`). A fetch shares the handler's 12 s.

## Staging, commit and push (G2)

The Changes pane calls the first four handlers below (`views/data.ts`, answers checked by
`shared/types.ts`). The same four are the agent's tools `git.stage`,
`git.unstage`, `git.commit` and `git.push` (`tools.rs`). `plugin.json` › `tools` sizes them
(`stage`, `unstage` and `commit` `medium`, `push` `large`), and the conversation's approval level
decides whether a call asks on a card first (wiki: [[Plugin manifest]] › tools): at Allow they run
unasked, apart from a tool's first call in the workspace. Both read their arguments with the same
parsers (`edit::targets_of`, `commit_of`, `push_of`, on the SDK's `Args`). A tool's refusal is its
error, `<reason>: <message>`.

- **Handlers** (`edit.rs`) answer `{ ok: true, … }` or `{ ok: false, reason, message, … }`; a bad
  argument (neither `paths` nor `all`, both, a path outside the repository) is the handler's error.
  - `stage { paths: string[] } | { all: true }` → `{ ok, all, count? }`: `git add`, the paths
    taken literally (never patterns) and passed on standard input, so any number of them fits.
    Refused `markers` (with `files`) when a conflicted file it covers (by path, a folder above it,
    or all) still has a `<<<<<<<` line: staging marks a conflict resolved. The pane offers Stage
    on a conflicted file only, never on a folder or the group in Conflicts.
  - `unstage { paths } | { all: true }` → `{ ok, all, count? }`: `git restore --staged`; before the
    first commit `git rm --cached` (and `git read-tree --empty` for all). Files are never changed.
    Neither is refused during a merge or rebase: it is how a conflict is resolved.
  - `commit { message, amend? }` → `{ ok, commit, branch, summary, amended, list }`: `git commit -F -`.
    Refused: `operation` (a merge, rebase, cherry-pick, revert or bisect is in progress),
    `conflicts` (with `files`), `empty-message`, `invalid-message`, `nothing-staged` (not for an
    amend), `no-commits` (amend), `no-identity` (with `missing`: `userName`, `userEmail`).
    Hooks stay off (`core.hooksPath`) and `commit.gpgsign` is turned off. The agent's tool adds
    `--trailer Papote-Conversation=<id>` from the call's `_meta["papote/conversation"].id` (an id
    of letters, digits, `-` and `_` only); the pane's commit is the person's and has none.
  - `push { remote?, branch?, setUpstream? }` → `{ ok, remote, branch, ref, upToDate, newBranch,
    upstream, upstreamSet, list }`: the branch (default the current) to its upstream, or with
    `setUpstream` (or a named `remote`) to the same name on the remote (default the upstream's
    remote, else `origin`, else the only remote), `-u` with `setUpstream`. **Never forced**: the
    refspec has no `+` whatever `remote.<n>.push` says, and `push.followTags` is off; a rejected
    push answers `rejected`. **Only to https:** every push URL (`git remote get-url --all
    --push`) must be https, else `not-https` before git runs: a push to a local folder runs that
    folder's `pre-receive`, `update` and `post-receive` hooks as the person, outside the sandbox
    (git clears the `-c` options for the receiving side). The push itself also carries
    `protocol.file.allow=never` and `--recurse-submodules=no`. Refused: `no-upstream` (with
    `branch`, `remote`), `detached`, `no-commits`, `no-remote`, `not-found`, `invalid-name`,
    `not-https`, `rejected`, and fetch's network reasons (`credentials`, `ssh`,
    `host-not-granted`, `unreachable`, `failed`); `timeout` says the push may have reached the
    remote (Fetch to check). It shares the handler's 12 s; the agent's tool gives the push 100 s,
    and the read after it 10 s.
  - After any success the plugin sends the `view.event` `changes` `{ fingerprint }` (the same
    notice `changes` sends, but always, even when the fingerprint is unchanged), and after a
    `commit` or `push` also `branch` `{ method, branch, head }`. The agent's tools send the same.
- **Identity:** Git runs with a clean home, so no `~/.gitconfig`. A commit uses the settings
  **Commit author name** (`userName`) and **Commit author email** (`userEmail`) when set, else the
  repository's own `user.name` and `user.email`; when neither gives one it is refused `no-identity`.
- **The Git token:** the plugin declares the secret `token` (`permissions.secrets`) and a
  `"type": "secret"` setting of the same id (**Git token**; set in the plugin's settings or Settings ›
  Secrets). Fetch and push over https name it in the run's environment,
  `GIT_PLUGIN_TOKEN=secret:git/token`, which the runner replaces: the plugin never sees the value.
  Git reads it through a credential helper the plugin gives on the command line
  (`credential.https://github.com.helper`, so only github.com is offered it; `credential.helper=`
  and `core.askPass=` stay empty for everything else, a repository's config never names a helper).
  Only a run whose every URL (all push URLs for a push) is `https://github.com/…` gets it, and that
  run carries `protocol.file.allow=never`, so a URL changed in between cannot lead it to a local
  folder, whose programs would see the variable. A repository whose own config sets a connection
  key (any `http.*` but the tuning ones, `remote.<n>.proxy*`: a proxy, TLS checks, CA files,
  client certificates, extra headers, `curloptResolve`, redirects) is refused for fetch and push
  before git runs (`hardening.rs`); reads still work. When the runner refuses the reference (no
  token set, the secret store locked) the run is made again without it, so public remotes and
  local fetches work; a private one answers `credentials`, whose message says to set the Git token.
- **Tests:** `src/tests/edit_tests.rs` (stage, unstage, commit and its trailer) and
  `push_tests.rs`, where a test host stands a bare folder beside the workspace in for
  `https://github.com/ada/x.git` (the plugin checks the https URL; the host redirects git's own
  push run), plus a bare folder with a `pre-receive` hook that must never run.

## The branch switcher (G1b)

The chip in the top bar right after the workspace switcher: the **`shell.status` item `branch`
with `area: "workspace"`** (`views/branch.ts`, drawn by `branchView.ts`, its logic in
`branchModel.ts`, the answers checked by `shared/branches.ts`). Mockup: papote/dev#dev-branch.

- **The chip** (`ui-chip` with a caret and the `git-branch` icon): the branch as its `label`, in
  the code font, cut by the shell at the chip's `maxWidth` (16rem; 9.5rem when the top bar is
  `compact`, a phone), with `↑ahead ↓behind` when not level (hidden at `compact`); a detached HEAD
  as its short hash and "detached", dashed; an operation in progress filled amber, with ⚠, the
  branch being rebased and "rebasing 2/5", "merging"… (at `compact` the ⚠ and the branch only, the
  step in the tooltip, since the bar leaves the chip little room). Its `ui-tooltip` says the whole name, the
  upstream, ahead and behind, and uncommitted changes.
- **The dropdown** (`ui-popover` 23rem wide, the window's width at `compact`, portalled above the
  bar): a `search` filter with an Esc hint (words of the name, any case; Escape empties it, then
  closes); one `ui-listbox` (`mono`, `check: "start"`) in two `groups`, its values `local:<name>`
  and `remote:<ref>` (a local branch may be named like a remote one). **Local branches** (the
  count, or "3 of 5" under a filter, at the heading's end), whose value is the current branch,
  each row with its upstream ("no upstream", "…, gone") and its counts as `trailing`, a branch another worktree has checked out locked
  and disabled ("in the worktree of the conversation “<slug in words>”"); **Remote branches**
  ("without a local one"), each with the globe, "new local x, tracking it" and the age of its last
  commit; **Create branch from here…** (`main at 4e1c2a9`), which turns into a `primary` panel
  with the name field, Cancel and **Create and switch**; **Fetch**, with the remote and when it was last fetched.
- **Answers:** a switch, create or track that worked closes the dropdown (unless git warned); a
  fetch says what it got ("✓ Fetched origin just now: main ↓1, 1 new branch", a green line as the
  mockup's). A refusal opens a `danger` panel, ⚠ before its title: for `overwrite` the files (8 shown, the rest counted), "Commit or discard them first",
  **Open them in Git › Changes** and **Dismiss**; for the others a plain sentence (`credentials`:
  signing in to a remote comes in a later version), with git's own where it adds something.
- **An operation in progress:** a `warning` panel, ⚠ before its title, with the operation, its step and how to continue or abort
  it in a terminal; switching, tracking and create are off; Fetch stays on.
- **Reads:** at start, when the dropdown opens, on the notices `branch` and `changes` (the tab's
  Refresh), when the view is shown again, and once a minute while shown. The Git tab and its
  Changes pane read again on `branch` too.
- **Open them in Git › Changes** is a `ui-link` in a small `ui-text`; following it closes the
  dropdown (the shell closes a status view's popovers when the address moves).
- **Not as the mockup** (what remains): the ⚠ before a box's title is a `ui-badge` with the
  icon only (there is no bare icon component), in the box's tone; the files of a refused switch are
  `ui-code` blocks, not a bulleted list; the new branch's name field is not in the code font
  (`ui-text-field` has no `mono`); a remote branch's age reads "2 days ago", not "2 days"; a
  disabled row is faded whole rather than its name muted, and a long name wraps rather than ending
  in an ellipsis (the shell's choices; wiki: Remote rendering); at phone width the chip still gets
  only the room the bar leaves, so a long branch is cut to a few letters ("fix/…"); a conversation
  is named by its worktree's slug, not its title.

## How a call runs

1. **The workspace's host path.** The runner keeps host paths out of the component, but replaces
   `${workspace}` in a program's arguments. Git learns it once per start by running
   `git rev-parse --sq-quote ${workspace}` in `/data` (outside any repository) and reading the
   argument back (`git.rs`, `workspace_host_path`).
2. **The working folder.** `_meta["papote/workingFolder"]` of the tool call (proposed; the core
   does not set it yet) when it lies inside the workspace folder, mapped to its name in the
   component (`/workspace/.git/papote-worktrees/<slug>`); otherwise the workspace folder.
3. **The repository.** `git rev-parse --is-bare-repository --is-inside-work-tree --show-prefix
   --path-format=absolute --git-dir --git-common-dir` in that folder: not a repository, a bare
   one, a workspace that is a subfolder of the repository, and a `.git` (or the common git
   directory) outside the workspace folder are refused with what to do. `HEAD^{commit}` says
   whether the branch is unborn.
4. **Every git run** carries `-c safe.directory=<workspace>` (and the working folder's when it
   differs; `/`-separated, never `*`), `-c core.fsmonitor=false` (a repository's config could
   name a program to run on a read), `-c core.quotePath=false`, `-c color.ui=never`,
   `--no-pager`, `--literal-pathspecs`, and the environment `GIT_TERMINAL_PROMPT=0`,
   `GIT_OPTIONAL_LOCKS=0` (a read never takes the index lock), `LC_ALL=C`. Diffs add
   `--no-ext-diff --no-textconv`. Revisions are refused when they start with `-`, and given
   after `--end-of-options` where git takes it; paths after `--`.
5. Each run is bounded by `timeoutReadS`; a run that git could not start (`program-missing`,
   `cwd-refused`…) becomes a sentence the agent can act on. URLs in git's messages lose their
   `user:password@`.

## Settings

`blame` (judged by the core, not read by the backend), `commitsListed`, `branchesListed`, `whitespace`, `maxDiffKB`, `maxAgentDiffKB`, `maxStatusFiles`, `maxBlameKB`,
`diffContext`, `timeoutReadS`, from `_meta["papote/settings"]`, `papote/settings.changed` or
`papote:plugin/settings` (`limits.rs`); a test keeps the defaults equal to the manifest's, and
the size settings' maximums (`maxDiffKB` 2048, `maxAgentDiffKB` 1024, `maxStatusFiles` 10000,
`maxBlameKB` 2048) too, so an answer stays under the 4 MiB line. A blame answer above 2 MiB of
rows (a file that changes commit every few lines) is refused, `too-large`, with the advice to
blame a range.

## Files

`backend/src/`: `plugin.rs` (the protocol, on papote-plugin-sdk), `tools.rs` (schemas, argument checks, dispatch),
`explore.rs` (the History, Blame and Conflict handlers), `compare.rs` (the comparison of two refs),
`handlers.rs` (the tab's handlers, their time), `gutter.rs` (the blame markers of Files' editor), `branches.rs`, `switch.rs` and `fetch.rs` (the branch switcher), `changes.rs` (the Changes pane), `sides.rs` (the diff
view and its sides),
`git.rs` (running git, finding the repository), `status.rs`, `diff.rs`, `history.rs` (log and
show), `blame.rs`, `paths.rs` (host paths, the agent's paths and revisions, redaction, the
binary probe), `edit.rs` (stage, unstage, commit, push), `network.rs` (the remotes a fetch or a
push may reach, the Git token), `hardening.rs` (the options and config keys that keep git from
running a program or changing the connection),
`limits.rs`, `host.rs` (what the component needs from the runner); `tests/`. `views/`: `tab.ts` and
`gitTab.ts` (the tab), `pane.ts` (Changes), `changeList.ts`, `changeTree.ts`, `selection.ts` and `menu.ts` (its tree: the rows,
the selection of several files, the right-click menu), `explore.ts` (History, Blame, Conflict), `compare.ts` (the comparison of two refs), `branch.ts`, `branchView.ts` and `branchModel.ts` (the
branch switcher), `parts.ts`, `model.ts`, `data.ts`, `strings.ts`; `shared/types.ts` and
`shared/branches.ts` and `shared/compare.ts` (the handlers' answers and their checks), `shared/guards.ts` (the checks
and the refusal both share); `test/`.
