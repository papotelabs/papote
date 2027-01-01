# Changelog

All notable changes to the Git plugin are listed here. The format follows [Keep a Changelog 1.1.0](https://keepachangelog.com/en/1.1.0/), and the plugin follows [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

The store page (`releaseNotes` in `plugin.json`) holds the notes of the current version only, at most 5,000 characters (wiki: Plugin manifest › Store page); this file holds all versions, newest first.

## [Unreleased]

### Added

- Git reports to Papote's Activity feed, as `git.<kind>` events agents read with `papote.read_activity` and triggers will match on: `commit`, `push`, `pull`, `fetch`, `branch.created`, `branch.deleted`, `worktree.created`, `worktree.removed`, `pull-request.opened`, `pull-request.auto-merge`, and, when the Pull requests panel refreshes, `pull-request.opened`, `pull-request.merged`, `pull-request.closed` and `checks.completed` (each once, kept in `/data/pulls-seen.json`, nothing replayed after a restart). The data is small and plain (ids, numbers, URLs, branch names, short hashes); the GUIDE lists the kinds and their fields. `review.submitted` is not reported: nothing in the plugin reads reviews.
- The Review pane starts on a list for choosing what to review, in place of the compare picker: a filter and Refresh, the chips All, Conversations, Pull requests and Branches (with their counts), then the groups Started (the reviews begun, newest first, "6 of 14 files viewed", the files edited since and when the last mark was made, filled in once the list is drawn for the three newest and read again each time the list is shown), Conversations with changes (each reviewed against the branch it started from, its uncommitted files included, its commits and uncommitted files counted, the base said when it is a guess), Pull requests (Draft, by whom, or why none can be listed, with Retry), Uncommitted changes (the main checkout, other worktrees: each opens its uncommitted files alone, against what it has checked out) and Anything else, whose **Compare two branches…** opens the two-sided picker with **Back to the list**. A click or Enter on a row opens its review at once; a review under Started is not listed again, nor its pull request or conversation, whatever base or uncommitted files it was started with; worktrees with nothing to review are counted, and **Show them** lists them greyed with why. Each part loads and fails on its own, said in its group with Retry; one that fails after it came keeps its rows, said not refreshed. The backend lists the reviews begun from its marks (`review.started`, at most 20, leaving out those whose worktree or branch is gone, and none in a repository with no commit); a marks file it cannot read is said, and a mark is then refused rather than written over it. While the Review pane is the one in use and no review is open, the tab shows **Pick what to review**: what the pane is for, **Continue** on the newest review begun (its counts told by the pane, passed over once all viewed), and the list's keys.
- `worktree.end` for discard takes the option `onlyIfNothingLost: true`, which the shell sends for **End and clean up**: when the worktree holds work a discard would lose at the moment of the act (a commit on no other branch, an uncommitted or ignored file), it refuses with `would-lose` and a sentence saying End and discard deletes it, and removes nothing. Without it, discard is as before.

### Changed

- The Review screen in the tab is the file alone: its header (its letter and path, **Viewed**, Unified | Split, a **Show the list of files** button, and ⋯ with Hide whitespace, Open in editor and Refresh); a line with ‹ File 9 of 14 ›, the file's +/−, the two sides and "Change 2 of 2" with ↑ ↓ (a diff opens on its first change; the line says nothing of the changes until the diff has counted them); the diff filling the height, with no box; and a bar at the bottom, which stays there while a diff is read and in place of one (a binary file, a submodule, a diff too large, no change, a failure), with "8 files left to view" ("5 left in this filter" when the pane's filter leaves out files not viewed), **Skip** (`n`) while there is a file to skip to, and **Viewed, next: …** (`v`), which marks the file and shows the next one not viewed ("Viewed, the last file" on the last, then the end message). A mark is only ever of what was on screen: while the file's diff is read, **Viewed**, its switch and `v` do nothing (a binary file, a submodule, a diff too large or a folded file can be marked once that is shown), and a mark refused because the file changed since it was shown reads the review again, the file staying not viewed. With no file shown (the end message, a path the review lacks) the header has no Unified | Split, and a path the review lacks offers **Open the first file not viewed**. The list of files moves to the Review pane: once a review is open it shows **Review something else** (the compare picker, with **Back to the review**), the source's title and `base ← compare`, Refresh, Include uncommitted changes for a conversation's pair, "6 of 14 files viewed" with its bar, the total +/− and the files edited since viewed, then the filter, the chips, the list's options and the tree. A read of the same review that fails keeps the list read before, its scroll and its folders, saying "Not refreshed: this list is from the last read." with **Retry**. A row gives its name the room: the status letter stands at its end, its tooltip naming the status, the whole path and a renamed file's old one, which the row's menu also starts with and a row reached by the keyboard announces; the +/− are shown in a wider pane only; a viewed file keeps its text's contrast and has a green dot named "Viewed" for screen readers. Both follow the same marks, and the screen walks the files in the pane's filter and order while a pane answers (closed, the screen walks all the files). v, n, j (next file), k (previous file) and / (the filter) work over the whole review, never while typing; the command palette lists them. A file opened in the pane moves its own window's address, which that window's screen follows, also while the review is being read; the pane's list and its Refresh go through the backend (`review.share`, relayed as `review.shared`) tagged with the review they are about, so a window on another review is not moved by them, and each mark kept is told to every view (`review.marked`). The diff's layout and Hide whitespace are kept apart from the list's options (`review.diff`).
- **End and discard** (and **End and clean up**) removes the conversation's worktree and its branch at once, with no dialog: no "I understand" to tick and no "Ends only if nothing changed" line. Uncommitted files go with it. The message after says what was removed, how many uncommitted files went, and, when its commits are on no other branch, the `git branch …` command that restores it. The manifest marks the action `immediate`; `worktree.end` for discard no longer reads `understand` or `state` (an older shell's are ignored) and no longer refuses `not-confirmed` or `changed`. Its other checks stay: the worktree must be the conversation's, on its branch, with a clean config, and nothing outside it is removed.
- At compact width (a phone, or a narrow window beside the conversations) the Review pane, with the list of files, stands above the file, and the screen's **Show the list of files** button opens it again once it was closed. Before, the list and the file shared the tab in a stacked splitter, each a small box.
- The Git tab and its panes come back as you left them after a tab switch, a reload or a restart: **Amend the last commit** ticked (while HEAD is still the commit it was ticked for) and the commit box's height; the Changes filter and its groups and folders collapsed; the History's commit selected, the older commits loaded as far as it, and a blame's commit selected; Unified | Split and the whitespace option of a file's diff and of a comparison's, and **Load the diff** pressed on a large diff; the Review pane's list or compare picker open, a side already picked, the list's chip, filter and **Show them**, the review list's filter, chip and folders, and the commit message unfolded; the branch dropdown's sections open; a conflict's choices made so far; and the scroll of the diffs, the lists and the blame. What belongs to one folder (the commit box, the filter, the groups collapsed, the History) is kept per folder, so a worktree never shows the main checkout's. Which change of a file is shown (Staged | Not staged) is now in the address, so the Changes pane marks the row shown. Conflict choices brought back never write the file: only a press of the last choice does.

### Fixed

- A refused switch, fetch, pull or push offers **Investigate** in its notification, with Git's own message.
- The Changes pane, the Git tab and the Review pane follow what happens to the repository outside Papote, as the branch chip does: each watches the repository's own files (HEAD, the index, the branches, the config, a fetch, a merge, rebase, cherry-pick, revert or bisect begun; a worktree's own too) and reads again within a second or two, only when the changes' fingerprint moved, so a typed message, Amend and the page's scroll stay. `git init`, `git checkout --detach` and back, and `git remote add` now show without a reload. The Review pane also reads its branches again on another view's notice while it lists none, so the page's Refresh reaches it; `changes`' fingerprint now covers the operation in progress, whether there is a remote and every ref with its commit, so a Refresh in one view tells the others and the History follows a new commit or a branch moved, made or deleted (an End and merge). A notice that comes while a view's read is out is followed once that read ends, no longer dropped. A file change never reads a pull request's review again (its read fetches from GitHub), and one look at the fingerprint is out at a time.
- The Review pane in a folder Git cannot read here (a linked worktree of a repository outside the workspace, not a repository…) says what it is in the pickers' place, as the tab does, instead of "Reading the branches…" for ever; branches that could not be read say "Branches not loaded" with Retry. A read the pane makes on its own (at start, back in front) that fails is said in its place, and in a toast only when the person asked for it (Refresh, Retry, a pick): opening the pane no longer toasts "Could not list the pull requests".
- A pull request's pill: **Show changes** compares the pull request's head as the remote has it (`<remote>/<head>`), never a local branch that only shares its name on GitHub (a branch pushed under another name, beside an unrelated branch of that name); when the remote's branch is gone it compares the branch the pull request was opened from, and says so when this checkout has neither. A new pill keeps that remote and branch in its `data`; one attached before goes to the one remote-tracking branch of that name (`origin`'s among several), else to the name as before.
- The pills' states: past 50 open pull requests in a repository, or 5 repositories, the next read starts after the last one asked, so the later ones are refreshed too (they never were). The editor's calls (gutter, decorations, change bars) are no longer followed by a refresh that could make Files' call run out of its time, and a refresh never runs past the end of the call it follows. The Pull requests panel's read, a pull request opened and End no longer put the next refresh of every repository off by a minute: they refresh one repository or one pill.
- A conflict where one side deleted the file and the other changed it no longer shows "No conflicts." with a greyed **Mark as resolved**: the page says which side deleted it, with **Keep the file** (staged as the working folder holds it) and **Delete the file** (`resolve` with `delete`: `git rm`, which marks it resolved), and the two commands to run in a terminal instead; `conflict` answers `{ state: "deleted", deletedBy, how, exists }` for it. The page says each way a side can lack the file as it is (`how`: deleted in HEAD, on the side merged in, on both sides, or only added or renamed on one side, as a rename conflict leaves it), with **Keep the file** only while the working folder has one; an answer without `how` is said from `deletedBy`.
- The address of a file that no commit and no change has says "… is not in this repository", not "… has no change now".
- The commit box says why **Commit** is greyed, beside it: no message yet, or nothing staged. **Amend the last commit** with an empty message keeps that commit's message (`commit` with `amend` and no message: `git commit --amend --no-edit`, for `git.commit` too) and says so, naming its subject; before, the message had to be typed again.
- A refused commit (no author known, nothing staged, a conflict) is said under the commit box until the next write, not in a toast that went away; no author known links to the Commit author setting. The settings path in Git's words is Settings › Plugins › Git (it said Marketplace).
- The setting Largest file blamed has its help line.
- The Review pane's list: the Branches chip has its count; under All, a line says how many branches are listed under Branches, with **Show branches**; a branch review started shows under Branches too, with **Compare two branches…**, and Branches says why it lists no branch; the filter finds a row by its group's name ("uncommitted" finds the Main checkout), and a group the filter finds nothing in loses its note.
- The Review screen leaves "All N files viewed" when a file is marked not viewed again (from the pane's menu too), offering **Open the first file not viewed**.
- A fetch or pull to a remote whose address is no Git repository says so in one sentence, naming the address and `git remote set-url` (`reason: "bad-remote"`), not "git fetch failed. git refused: fatal: …"; other git failures no longer say "failed" twice. A fetch that failed keeps "fetched N min. ago" at the last fetch that worked (kept in `/data/fetch-failed.json`), not at the failure.
- A push refused because the remote is not https says it in a short toast; Git's whole sentence is its Investigate cause.
- The branch dropdown in a folder with no repository shows one line with **Refresh**, without the branch filter and the divider it had nothing to filter or divide. Enter in the filter takes the one branch it leaves.
- The top bar's **Publish** is an icon button (its name in the tooltip), so the branch name keeps its room at the top bar's width.
- The folder selector names a conversation's worktree by the conversation's title as it is now, after a rename too. New permission: `capability:conversations.read` (titles only, never what is said); without it the title at creation stays.
- The Review pane's Branches rows say how many commits each branch has that the base has not ("2 commits"), from one call for all of them (`review.ahead { base }`: one `git for-each-ref` with `%(ahead-behind:…)`, Git 2.41 or later), read after the started reviews' counts. When git could not count them (Git older than 2.41, out of time), one line above the rows says why, with git's reason, and the rows say nothing: "not counted in time" on every row never went away with an older Git.
- A worktree that ended while it was looked at is said in the Git tab too ("The worktree … is gone: Git shows the main checkout."), not only in the branch dropdown.
- Backend fixes: the conversations' titles are asked at most every 3 s and only with time left in the call, and asked again 30 s after a refusal for the grant (the grant given later is seen without a restart); a fetch stopped at its time limit keeps the last fetch's time too, and nothing is kept when the times before it could not be read; amending with no message and nothing staged is refused (`nothing-staged`) rather than rewriting the commit as it was, and an agent's amend that keeps the message gets its `Papote-Conversation` trailer, never twice; `review.ahead` counts against the base `compare` takes (the branch before a tag, else `origin/<name>`) and says an older git needs 2.41; `conflict` says a path deleted on both sides, or on one side alone after a rename, as such (`how`: `deleted-by-us`, `deleted-by-them`, `deleted-by-both`, `added-by-us`, `added-by-them`).
- Ending a worktree: one uncommitted file is said in the singular ("1 uncommitted file is lost"); a merge commit whose message was left as drafted gets the merge's draft, not the squash's list of uncommitted files; the end's safety field is named for what it does ("Ends only if nothing changed"). A rebase stopped on its conflicts says "Stopped at commit 1 of 3", not that the commit was applied.
- The end dialog's refusals are sentences, with a capital, a final period and what to do next ("Merging papote/fix into main would conflict in a.txt. Nothing was changed: …, then end again."). The branch menu's **Review** on the default branch reviews it against its upstream while it has commits to push; when there is nothing to review, its label says why (HEAD detached, or the base branch with nothing to push).
- A whitespace option chosen in the Git tab is drawn by the diff at once; its +/− say "Counting the changes…" until git has counted them under the new option. Before, the diff and the counts of the option before stayed for seconds under the new label.
- A file that surely cannot be drawn (a side over 2 MB, which the backend does not read, or both sides over three times the 2 MB a diff is drawn for) no longer offers **Load the diff**, which could only end on "too large to compare here": the Git tab, a comparison and the Review screen say its size and that limit, with **Open in editor** when the file is on disk, also when the setting Largest diff shown lets it through or the diff was loaded before it grew. A pair between the two is left to the diff, which says itself when it is over: the sizes are bytes, the limit counts characters.
- At compact size (a narrow window, or the tab beside the conversations and a pane) the diff is Unified until the person picks Split in ⋯, which holds **Layout: Unified** and **Layout: Split** in the Git tab, a comparison and the Review screen; the layout picked wider is kept for a wider view. The Git tab's file header keeps only which change (Staged | Not staged) under the title, the whitespace options moving to ⋯, a comparison's too; the Review screen's keeps only **Viewed**. The Git tab's diffs and a comparison's share one whitespace option. Before, Split and Whitespace stood on rows of their own and left the diff a strip.
- The commit box: **Amend the last commit** is unticked when another folder or another branch is looked at, and the subject it says it keeps is read again when HEAD moves (a commit made elsewhere), never shown for the commit before; Amend is off, saying why, with nothing staged and no message, which the backend refuses. **Commit** stays the node it was, so the focus stays on it after Enter. A commit git itself failed (`failed`, a lock, out of time) is a danger toast whose Investigate gets Git's message, as before; only a refusal that says what to do first (no author, nothing staged, a conflict…) stays under the box.
- The Review pane's list says "Branches not loaded" with Retry when the branches could not be read, instead of "Reading the branches…" for ever, and **Show branches** puts the focus in the filter rather than losing it with the line it removes.
- The Git tab still says a worktree ended while it was looked at when a notice comes while it checks (the notice's read took the change of folder, and the line with it). A file unmarked while the Review screen shows no file, there or in another view, no longer moves the tab.
- The commit message typed in Changes is kept per folder (`viewState` `changes.drafts`) while the Git tab is left, as by **Set the commit author**, and dropped once committed. During a merge, rebase, cherry-pick or revert, **Commit** is off, saying below it how to continue or abort (a bisect: `git bisect reset`), instead of an error toast after the press.
- The Review pane's list: a branch with no commit the base lacks is not counted nor listed under Branches, which says why it lists none; with no remote, Pull requests says so in a sentence with what to do; a started review's row, and the tab's **Continue** card (which counts the review it offers itself when the pane has not), say "Counting the files viewed…" until the count is in, and "N files marked viewed" when it cannot be, never first a count that included files edited since.
- The help of Folded files in a review writes its globs as code: `**/Cargo.lock` and `dist/**` were read as bold marks and lost.

## [0.6.5] - 2026-12-30

### Changed

- Rebuilt for Papote 0.2.1.

## [0.6.4] - 2026-12-29

### Added

- The pull request an agent opens is attached to its conversation (the core's `conversation.meta.set`): the conversation list shows `#123` as a pill coloured by its state, with **Show changes** in its menu. `git.create_pull_request` attaches it once GitHub has the pull request, or one open already for that head and base: key `pr:<owner>/<repo>#<number>`, state `open` or `draft`, its address and title, and its head and base. End → pull request attaches the same pill to the conversation being ended (the host tells the plugin which conversation it is ending: the plugin never names it), and warns in the end's toast when the core refuses it. An item still `open` or `draft` moves to `merged` or `closed` (and follows a draft marked ready) at the Dashboard's Pull requests panel's read, and when the conversation list may have been opened: the plugin's first call after it starts, then any call a minute or more after the last refresh (the core tells a backend nothing when the list opens, and there is no timer). One GraphQL request a repository (at most 5 repositories, 50 pull requests each); a failed read, a timeout or a pull request GitHub does not return keeps the state. The new `shell.command` `show-pr-changes` (handler `pull.show_changes`) opens the Review screen on the pull request's head branch against its base, as `git.show_changes` with `show: branch` does; it needs the branches in this checkout. If the core refuses the item, the tool's answer says so under `conversationItem` and the pull request stays open.
- `git.show_changes`, a read-only tool for the agent to **show** the person a change: it leaves a card in the conversation saying what is compared (a folder's uncommitted changes, what it has checked out against a base, or one commit against its parent), in which folder (`folder`: `.` for the main checkout, `.papote/work/<name>` or `<name>` for a conversation's worktree; by default the folder the conversation works in), and how many files and lines changed, with a **See diff** button that opens the Review screen on it, on `path` when one is named. Nothing opens until the person clicks. When nothing changed it says so and shows no card; an unknown or removed worktree, an unknown base or revision, an argument that does not go with `show` and a file that is not in the change are refused with what to give instead.
- **See diff** in a conversation's right-click menu (`shell.menu` at `conversation/item`): opens the Review screen on that conversation's worktree branch with its uncommitted work, against what it started from, or on the main checkout's uncommitted changes for a conversation working in the workspace folder. A conversation whose worktree is not made yet, or was removed, says so in a toast; it never falls back to the main checkout.
- A commit of the History opens whole in the Review screen, its files and their diffs, on one click or on Enter (the arrow keys only move the selection; a double-click opens it once). The header reads as the commit: "Commit 26d5e03", its subject, author and date, the rest of its message above the files, and **History** to go back, where the commit stays selected. A merge is shown against its first parent and says so; the repository's first commit is shown against nothing (git's empty tree, which `review.open` and `compare` now take as a base). `review.open` answers the commit's facts as `commit` when the review is one commit. A commit opened this way does not replace the pair the Review pane keeps as the person's last pick. The line under the History that only named the selected commit is gone.

### Changed

- `git.show_changes` with `show: commit` shows the repository's first commit against nothing, instead of refusing it for having no parent.
- **Push** in the Changes pane is off in a repository with no remote, with "This repository has no remote to push to." beside it; `changes` answers `hasRemote`.
- Plainer words: a branch with no upstream is "not published" in the branch selector and "Not published" in the Branch panel, and Push's note says "main is not on origin yet. Publish the branch to push it there."; the overview no longer says "Discard comes later."; the Review says "viewed" everywhere the person reads it, as "1 of 3 viewed" in the pane and on the screen, and "edited since viewed" for a file changed since.
- Git's own views show an untracked file as `U` and a conflict as `!`, as Files marks them; the answers and the agent's tools keep git's letters (`?`, `UU`).
- The branch chip of a folder Git cannot read says what it is: "No repository", "Linked worktree", else "Repository not read".
- The branch chip keeps one width, 12 rem (from 6 to 9.5 at phone width), whatever it says: "Branch…" while it reads, then the branch, no longer pushes the tabs beside it. A longer name is cut; its tooltip starts with the whole name, for a folder Git cannot read too.
- At compact width (a phone, or a narrow window beside the conversations) the Review screen shows the list of files and the file one at a time, each with the room under the summary: the list first, a file opened from it in its place, **All files** to go back. A stacked splitter left each a small box, the list cut mid-row under its filter. The Changes pane's commit message is two rows there, leaving the list of files more room.

- The Review pane takes the pair its address names: a link to a review (the card's **See diff**, the conversation's menu) fills the two pickers, is kept as the last choice and is read once. Before, the pane kept showing the pair picked last.
- The Review screen's address follows the file shown, so that a link to a file of the review selects it also when the review is already open on another file, and when the same link is opened again after moving to another file. The screen writes one address at a time, 5 a second at most (the shell drops a view's navigations above 10 a second), and stops writing once the tab shows another page: a review or a mark that answers late no longer brings the person back to the Review screen.
- A link to a file of a review opens that file wherever it sorts: `review.open` takes the file's `path` and keeps its row in the list past `maxStatusFiles`. A file the change no longer holds (committed or reverted since the card was shown) is said, "… is not in this review.", beside the list; before, another file opened in its place and the address was rewritten.
- A branch wins over a tag of the same name wherever a comparison or a review names a ref (`main` the branch, not a tag called `main`); the tag is still reached by `refs/tags/<name>`, and a tag with no such branch resolves as before.
- The Review pane and screen say when git's own list of files was cut ("More files than git's answer could hold"), for the working folder's changes too; `git.show_changes` then answers that a `path` the cut list lacks could not be checked, instead of refusing it as not changed, and its card's data says `cut`.
- The manifest names the Papote it needs (`"papote": ">=0.2.0-beta.1"`): an older Papote, which knows neither the `conversation/item` menu place nor a route's `pane`, refuses to install or load this version instead of failing on them.
- A full commit hash is shown by its first 7 characters in the Review's pair line, its pickers and the diff's head label.
- The blame marks in the Files editor's gutter say what they are: a commit's tooltip and its card's title start with "Last change: ", before the commit's hash and summary.
- Rebuilt for Papote 0.2.0.

### Fixed

- A shallow clone (`git clone --depth`) no longer passes its oldest commit off as the repository's first, with every file added. The History marks it (`shallow`, with the parents its object names) and says under the list that the history stops there, that `git fetch --unshallow` in a terminal fetches what the remote holds, and that a remote cut too needs a complete one instead; opening it shows its header and message and says its changes cannot be shown because its parent was not fetched (`review.open` answers `shallow`, an older address with the empty tree too). `git.show_changes` refuses it with that way out, and `git.show` answers no files and no patch, with a note. A true first commit inside a shallow clone still opens against nothing.
- A linked worktree of a bare repository, or of one made with `--separate-git-dir`, and the main checkout of the latter, are said with a state of their own (`git-dir-elsewhere`): the repository keeps its data in a folder that is no working folder, and the way is a regular clone; before, the advice was to set the workspace's folder to that data folder, which Git refuses.
- History: a commit clicked again after coming back from its Review screen opens at once, not once the repository is read again.
- A file opened from a link or the Changes pane shows its header over a spinner until the status is read again, instead of "… has no change now" for a moment.
- At compact width, a Review address that names a file opens on that file, **All files** going back to the list; the screen's own address, Refresh and a notice leave the list where it is.
- The Review pane's **Open the review** no longer puts `from=history` back after a link named the same commit without it.
- A long commit message folds again when its commit is shown again after one with a short message or none.
- The Dashboard's Branch panel starts its lines with a capital ("Up to date with origin/main", "Not published", "Detached at 4e1c2a9"), and its panels end the backend's sentences in their empty states with a period ("This repository has no remote to list pull requests of.").
- A workspace whose folder is a linked worktree of a repository outside it is said as such, with a state of its own (`linked-worktree`): "This folder is a linked worktree", what to do (set the workspace's folder to the repository's own folder), and that folder's path. Before, it read as a repository outside what Git was granted, which a grant could not fix.
- A review whose worktree was removed says "This worktree was removed: there is nothing left to compare." on the pane and the screen, instead of a failure toast and "Review not loaded".
- In the Review pane's compare picker, a choice the lists lack (a branch not fetched, a worktree that is gone) is named in words, not by the picker's internal value.
- The Git tab draws the page it moves to at once, its header over a spinner line, while it is read: a review picked in the Review pane (such as Uncommitted changes), a commit of the History, another file, a comparison. Before, the page left stayed for the seconds a review takes to read, as if nothing had happened. Refresh on the same page keeps what it shows until the answer comes.
- A commit's diff in the Review screen names its left side "Parent 26d5e03" ("Nothing" for the first commit's files), not "Merge base".
- The Review pane says "Pick what to review." once, in the Compare picker; the Base picker says "Pick a base".
- Retry after a failed Mark as resolved never stages the file of another worktree: once you moved to another page or folder, it does nothing.
- Retry on a diff that could not be read no longer leaves the page loading for ever after a change of worktree.
- Changing Base on a pull request keeps reviewing that pull request (its header reads "dev ← Pull request #12 (fix)"), also when its branch comes from a fork or shares its name with a local branch.

### Changed

- The top bar draws the branch selector and the folder selector as one joined block: one rounded border, a thin divider between the two halves, each half keeping its own dropdown, tooltip and accent. The quick Pull and Push buttons now stand after the block. Without a folder selector the branch chip stays a standalone chip.

### Added

- `git.create_pull_request` enables GitHub auto-merge (squash) once the pull request is open: the new `autoMerge` argument is on by default and off for a draft. The answer's `autoMerge` is `{ "enabled": true }` or `{ "enabled": false, "reason": … }`; a refusal by GitHub never fails the tool.
- The guide tells agents never to remove another conversation's worktree or `papote/<name>` branch from a command, `gh pr merge --delete-branch` included (it runs `git worktree remove`), which left a half-deleted folder and a "The folder no longer exists" card.

### Changed

- The branch chip in the top bar is now two controls side by side. The **branch selector** shows the branch of the folder looked at and its dropdown (favorites, recent, local and remote branches, filter, create). The **folder selector**, after it, says which folder Git and Files show, **Main checkout** or a conversation's worktree, and its dropdown lists the main checkout and the worktrees; it is drawn only when a conversation has a worktree. The worktrees are no longer rows of the branch dropdown, which opens without reading them.
- While a conversation's worktree is looked at, the branch selector is visibly locked: a lock on the chip, the reason in its tooltip and at the top of the dropdown with **Back to the main checkout**, and the branch rows drawn disabled with a lock and no star. Before, the rows looked as usual and a click did nothing.
- The branch dropdown has **Pull** and **Push** beside **Fetch**: Pull (fast-forward only) while the branch is behind its upstream, Push while it is ahead, **Publish branch** when it has no upstream. One that cannot run is greyed and a line under the buttons says why (nothing to pull or push, a write under way, an operation in progress, a detached HEAD, no remote). They work in a conversation's worktree too, on its own branch.
- A branch another worktree has checked out is listed in its own section, **In worktrees**; seen from a worktree, the main checkout's branch reads "checked out in the main checkout".

### Fixed

- The Review pane no longer shows "Could not list the pull requests: plugin timed out" in a repository with many worktrees, with Changes and History timing out beside it. The pane asks for the pull requests first and reads the worktrees only for its Folder picker; the counts of the whole worktree list (commits ahead, changed files) share 3 s, after which the later rows are listed without them; and a request to GitHub gets what is left of the call's time, or is not sent, so the pane says why itself.

### Removed

- The agent's tool `git.finish` and the card it left in the conversation. A conversation's own worktree is ended from the conversation's End menu, which offers the same four endings.

### Security

- Staging, switching a branch and amending a commit no longer run programs configured by a repository nested in the workspace's (a submodule, listed in `.gitmodules` or not). A nested repository's new commit is staged with `git update-index`; the refusal of an amend that would leave an empty commit, and the warning of commits left behind a detached HEAD, are now worded by the plugin.

## [0.6.0] - 2026-12-18

### Added

- Three Dashboard panels, lent to the Dashboard plugin's `dashboard.panel`:
  - **Branch** (`git.branch`, 1 column): the workspace folder's branch or detached HEAD, ahead and behind its upstream (or "no upstream"), its staged, unstaged, untracked and conflicted files, and the last 5 commits with their short hash and how long ago. It opens the Git tab.
  - **Pull requests** (`git.pulls`, 2 columns): the open pull requests of origin on github.com, each with its title, number, author, checks (passing, failing, pending, none) and unresolved review threads, opening its page on github.com. Says so when there is no GitHub remote, no Git token (with a link to the setting), no open pull request, or when GitHub is unreachable or refuses the token.
  - **Worktrees** (`git.worktrees`, 2 columns): each conversation's worktree, its branch, its uncommitted changes and the conversation that owns it; each opens the Git tab on it.
- The handler `pulls.summary`, which the Pull requests panel reads: one request to GitHub's GraphQL API (api.github.com, already granted) with the Git token by reference.

## [0.5.1] - 2026-12-18

### Added

- A **Review** pane, after Changes: review a pull request, two branches, or a folder against a branch, file by file, with a **Reviewed** checkbox per file, "n of m reviewed", and a **Modified** badge when a reviewed file changed since. It refreshes when it shows again or the window regains focus.
- **Compact folders** in the Changes tree (on by default, in the cog of its header): a chain of single folders shows as one `a/b/c` row.
- **Ask about these lines** finds the conversation that wrote a selection: the uncommitted lines the Files plugin recorded first, else the commit's `Papote-Conversation` trailer.

### Changed

- Rebuilt for Papote 0.1.17.

## [0.5.0] - 2026-12-18

### Added

- A fourth way to end a conversation's worktree: **End, push and open a pull request**. It commits what is uncommitted, pushes the branch as **End and push to a branch** does, then opens a pull request on GitHub (title prefilled with the branch's first commit's subject, base branch by default the repository's default one, draft, description prefilled with the commit subjects), through the code of `git.create_pull_request`. It ends only once GitHub has the pull request, or one from that branch into that base is open already, and its message gives the pull request's number and address. When GitHub refuses it after the push, the conversation stays and the message names the pushed branch, the remote and the cause; pressing it again pushes only when the remote lacks the branch or has it at another commit. Only for a remote on github.com over https: otherwise its dialog says why it cannot run.
- `git.finish`'s card offers it too, between **End and push to a branch** and **End and discard**, when a remote is on github.com over https; its `action` takes `pull-request`.

### Fixed

- The branch chip no longer says "Branch unknown" while a conversation's worktree is shown in the tabs: its branch read waited behind full worktree listings and timed out. The chip and the Git tab now read their branch first and only the shown worktree's row; the full list is read when the dropdown opens.

### Changed

- When the branch cannot be read, the chip says **Branch not read** with the reason in its tooltip, and the dropdown shows the error and a **Refresh** button.

## [0.4.3] - 2026-12-18

### Added

- The branch chip's dropdown has **Favorites** (star a branch to pin it), the 5 most **Recent** branches, and folded sections for local and remote branches.
- A right-click menu on the branch chip: **Fetch**, **Pull** (fast-forward only, merge or rebase, with the count of commits behind), **Push** (or **Publish branch** when it has no upstream), **New branch…** and **Refresh**. A pull that stops on conflicts says so.

### Changed

- End and discard reads **End and clean up**, not in red, when discarding would lose nothing: every commit of the branch is on another branch, remote branch or tag (for example once pushed), and no file is uncommitted or ignored. The manifest declares it as the action's `safeTitle` and `safeIcon`, and `worktree.endPlan` answers `loses` for a discard; the `git.finish` card follows the same rule.
- Rebuilt for Papote 0.1.16.

### Fixed

- Ending a worktree no longer stops with "nothing is staged" when `git status` lists a file whose content `git add` finds unchanged (only its line endings or timestamp differ): there is nothing to commit first, so the end goes on.

## [0.4.2] - 2026-12-17

### Changed

- When ending a conversation's worktree fails, the message names the file a program holds open (a terminal, a dev server) rather than always blaming "a program".
- Rebuilt for Papote 0.1.15.

### Fixed

- Ending a worktree on Windows after `pnpm install` no longer fails with "Directory not empty" and leaves its folder behind. Pressing the action again now deletes a folder Git no longer lists rather than skipping it.
- Ending a worktree never deletes files outside it: the links inside it (pnpm's junctions) are removed as links before Git deletes the folder, since Git for Windows walks a junction as a folder and deletes what it points to.

## [0.4.1] - 2026-12-16

### Changed

- Rebuilt for Papote 0.1.14.

## [0.4.0] - 2026-12-14

### Added

- The agent's tool `git.create_pull_request`: opens a pull request on GitHub for a branch, with a `title`, a Markdown `body`, a `base` (by default the repository's default branch, asked of GitHub), a `head` (by default the current branch; refused on a detached HEAD) and `draft`. A branch with no upstream is pushed first, and one with an upstream when the remote, asked at the time of the call (never its tracking branch, which may be stale), lacks it or has it at another commit, as `git.push` does it: never forced, https only, to origin with the upstream set when it had none. The push goes only to the remote, branch and push URLs the tool checked: if the push URLs changed meanwhile, nothing is pushed. It is a large change: the conversation's approval level asks you first, on a card. It answers the pull request's number and page, its base, head and draft state, the local commit it should hold, and whether commits were pushed; when GitHub's pull request is at another commit, or does not say, it is still opened, with a warning that names both. The body ends with the conversation's `Papote-Conversation:` reference, as an agent's commits do.
- It goes through GitHub's REST API with the **Git token**, given by reference (`Authorization: Bearer secret:git/token`), so the plugin still never sees it; the token needs the **pull requests: write** permission. Only for a remote on github.com reached over https, whose fetch and push URLs name one repository (not from a fork). A refusal says why in plain words: the token not set or not allowed, the repository not found, a pull request open already for the branch (with its page, when GitHub lists one from that head into that base), no commit between the base and the head, GitHub not reachable, and, when GitHub's answer did not come or broke off after the request was sent, that the pull request may have been opened.
- The permission `network:https://api.github.com`, GitHub's API: a workspace that already has Git grants it before its first pull request.

## [0.3.0] - 2026-12-14

### Added

- A Git worktree per conversation: with **Own working folder** on, a conversation works in `.papote/work/<name>` on a branch `papote/<name>`, and ends with **End and merge into the current branch** (squash, rebase or merge commit: the setting **How End and merge joins the branch**), **End and push to a branch** or **End and discard**, each from a dialog that says what will happen first. Uncommitted files are committed first, with a message you edit. The merge dialog names the branch and commit it merges into, and the merge is refused if that branch moved since; a discard counts ignored files as lost too. A worktree's name is never given to another conversation, even after it is removed.
- The agent's tool `git.finish`: in a conversation that has its own worktree, leaves you a card with those three choices and returns at once (`asked`); each choice opens the end dialog, and the conversation ends once you confirm it. It never waits, so Git stays free for the Git tab and other conversations while the card is open. Nothing the agent writes reaches git.

## [0.2.8] - 2026-12-13

### Changed

- Rebuilt for Papote 0.1.13.
- Its backend builds with Rust 1.90.

## [0.2.7] - 2026-12-13

### Changed

- Rebuilt for Papote 0.1.12.

## [0.2.6] - 2026-12-11

### Changed

- Rebuilt for Papote 0.1.11.

## [0.2.5] - 2026-12-10

### Added

- Compare two refs as a pull request shows them, no new permission: a read-only view of the Git tab, opened by address (`papote:git?view=compare&base=…&head=…`), lists the files changed from the merge base to `head`, with their additions and removals, and shows each file's diff. A ref the repository lacks is never fetched: the view says to fetch it first.

### Changed

- Rebuilt for Papote 0.1.10.

## [0.2.4] - 2026-12-09

### Changed

- Rebuilt for Papote 0.1.9.

## [0.2.3] - 2026-12-09

### Changed

- Rebuilt for Papote 0.1.8.

## [0.2.2] - 2026-12-08

### Changed

- Rebuilt for Papote 0.1.7, which fixes plugin tabs that could not load their data since 0.1.6 ("unknown argument _meta").

## [0.2.1] - 2026-12-08

### Changed

- Rebuilt for Papote 0.1.6.

## [0.2.0] - 2026-12-08

### Changed

- Rebuilt for Papote 0.1.5.

## [0.1.2] - 2026-12-06

### Changed

- Rebuilt for Papote 0.1.4.

Versions before 0.1.2 predate this file.
