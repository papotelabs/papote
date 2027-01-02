# Git plugin redesign

*Decisions as of 2026-12-21 (four mockup rounds), the Review's revised 2026-12-30. Mockups are in the Mockups tab, folder `git-redesign`; the Review ones are HTML. Code read: `plugins/git/shared/compare.ts`, `shared/worktrees.ts`, `views/compare.ts`, `views/review.ts`, `views/changeTree.ts`, `backend/src/compare.rs`, `backend/src/review.rs`, `backend/src/viewed.rs`.*

## Problem and users

The Git plugin shows changes, branches and a Review panel, but the pair to compare is chosen through other screens, and a large change gives no sense of where the reviewer is or what is left. The person who reviews (their own conversation's worktree before ending it, a colleague's pull request, a branch against `dev`) wants what GitHub's pull request **Files changed** tab gives: a tree of the change, "Viewed" marks, unified or split.

## Review

The Review tool is for **manual review**: the person reads the diff and marks files viewed. No comments, no agent, no automation, nothing written to GitHub: the viewed marks stay in Papote (`.git/papote-review.json`).

### Decisions

- **Manual only.** No risk grouping, no heuristics, no comments.
- **The file list is a file tree, not a list of checkboxes** (rationale below).
- **The file tree is in the Review pane, beside the tab; the tab shows one file's diff at a time** (decided 2026-12-30). The stacked, GitHub-style list was drawn and dropped: the person found it confusing.
- **Long lines wrap in every file** (decided 2026-12-30).
- **Ask opens a conversation each time**, with the question prepared and not sent, so there are no collected notes (decided 2026-12-30).
- **Built in steps** (decided 2026-12-30): step 1 is the pane and the tab, step 2 the list for choosing what to review, both below; step 3 is under Still to do.
- **Choosing is one list, not two selectors** (built 2026-12-30): a row opens its review at once. The two-sided picker stays behind **Compare two branches…**, where conversations are a third kind of item next to branches and worktrees; picking one fills both sides, its worktree branch against the branch it started from.
- **Remembered for the whole plugin:** Unified / Split, Hide whitespace, and the file list's options (tree or flat, sort, where viewed files go). The diff's two are kept apart from the list's options.
- **Folded files** follow a rule list editable in the Git plugin's settings.

### The screen

**Built 2026-12-30**: step 1 in [review.ts](file:plugins/git/views/review.ts) and [reviewRail.ts](file:plugins/git/views/reviewRail.ts) (the pane), [reviewDiff.ts](file:plugins/git/views/reviewDiff.ts), [reviewColumn.ts](file:plugins/git/views/reviewColumn.ts) and [reviewFile.ts](file:plugins/git/views/reviewFile.ts) (the tab); step 2 in [reviewChoose.ts](file:plugins/git/views/reviewChoose.ts) and [reviewChooser.ts](file:plugins/git/views/reviewChooser.ts) (the list), [reviewPick.ts](file:plugins/git/views/reviewPick.ts) (the tab's page) and [review_started.rs](file:plugins/git/backend/src/review_started.rs).

**Choosing what to review.** Before a review is open, the pane shows a list: the filter ("Filter conversations, branches…") and Refresh, the chips All, Conversations, Pull requests, Branches (Conversations and Pull requests with their count), then the groups:

| Group | Rows |
|---|---|
| Started | Reviews with a mark, newest first, at most 20 (`review.started`, from `.git/papote-review.json` alone; one whose worktree or refs are gone is left out). "6 of 14 files viewed" and "3 edited since" for the 3 newest, never a pull request's (`review.open` each, after the rest); else "5 files viewed". A review with every file viewed goes back to its own group. |
| Conversations with changes | A conversation's worktree against the branch it started from: commits and uncommitted files, or the base it guessed. |
| Pull requests | Open pull requests of the GitHub remote, `base ← head`, by whom, Draft. |
| Uncommitted changes | The main checkout's, and each worktree with no conversation; opens only the uncommitted files. |
| Branches | Each branch against the default one; under All only while a filter is typed. |
| Anything else | **Compare two branches…**: the two-sided picker (`base ← compare`, [reviewPicker.ts](file:plugins/git/views/reviewPicker.ts)), with **Back to the list**. |

A row shown under Started is not repeated in its group. A click, Space or Enter opens the row at once. Worktrees with nothing to review are left out and counted ("2 worktrees with nothing to review are not listed."), with **Show them**, which lists them greyed with the reason. Each part (started reviews, worktrees, pull requests, the main checkout) loads and fails alone, said in its group with Retry; a part that arrives redraws its group only, so the filter keeps its focus. Rows give progress as text ("6 of 14 files viewed"), with no bar: a `ui-list-item` cannot hold a `ui-progress`.

While no review is open the tab shows **Pick what to review**: what Review is for, the newest started review with files left in a card with **Continue** (opens on its first file not viewed), and the keys. Keys: ↑ ↓ move in the list, Enter opens, `/` the filter.

**The open review.** The pane shows, top to bottom:

1. **Review something else**, which opens the list again with **Back to the review**.
2. The source's title and `base ← compare`, Refresh, and **Include uncommitted changes** for a conversation's pair.
3. The progress: "6 of 14 files viewed" with its bar, the total +/−, the files edited since viewed.
4. The filter ("Filter by path"), the chips All, Unviewed, Edited, the list's options, and the tree.

A read of the same review that fails keeps the list read before, its scroll and its folders, with "Not refreshed: this list is from the last read." and **Retry**. A folder Git cannot read says what it is in the list's place.

**The tab** holds the file alone:

1. A header: the file's letter and path, **Viewed**, Unified | Split, **Show the list of files** (opens the pane again), and ⋯ with Hide whitespace, Open in editor and Refresh.
2. A line: ‹ "File 9 of 14" ›, the file's +/−, the two sides, and "Change 2 of 2" with ↑ ↓. A diff opens on its first change.
3. The diff, filling the height, with no box.
4. A bar at the bottom, also in place of a diff (a binary file, a submodule, a diff too large, no change, a failure): "8 files left to view", **Skip** while there is a file to skip to, and **Viewed, next: …**, which marks the file and shows the next one not viewed; after the last file, the end message.

A mark is only ever of a diff that was shown: while the diff is read, **Viewed** and `v` do nothing, and a mark refused because the file changed since it was shown reads the review again, the file staying not viewed. A path the review lacks says "… is not in this review." and offers **Open the first file not viewed**. Folded files (lockfiles, generated files, renames with no edits, files over the size limit) open with **Load diff** and count in the totals.

The tab walks the files in the pane's filter and order while the pane answers, all the files when it is closed. The pane stands beside the file while the tab's work area (container `page`) is at least 40rem wide (`PANE_TURNS_BELOW`), not the `compact` class's 48rem: a 1280 px window with the conversations panel open leaves the page about 46rem. Under that, the pane and the page take turns, each filling the work area under the rail, never stacked: choosing a file shows the page, with **Back to {pane}** above it; that button, the pane's rail button or **Show the list of files** brings the list back, the focus returning to the row it came from. The one out of turn stays mounted, not drawn, so its scroll and view are kept ([paneTurn.ts](file:shell/src/state/paneTurn.ts), [paneTurns.ts](file:shell/src/ui/frame/paneTurns.ts), [Panes.tsx](file:shell/src/ui/plugins/Panes.tsx)). In a page that fills, a diff keeps 12rem and the page scrolls rather than squeeze it ([viewLook.ts](file:shell/src/ui/plugins/viewLook.ts)).

Keys, over the pane and the tab (scope `git.review`, never while typing, listed in the command palette): `v` viewed and next, `n` skip to the next file not viewed, `j` next file, `k` previous file, `/` the filter. In the tree itself, `j`/`k` and the arrows move its cursor and Enter opens ([reviewKeys.ts](file:plugins/git/views/reviewKeys.ts)).

### Still to do

**Step 3: Ask on each change, and the end screen.** Not built.

- **Ask.** From a change of the tab's diff, **Ask** opens a new conversation each time, with the question prepared in the composer and not sent: it names the file, the change's lines and the two sides of the review (`base ← compare`). The SDK's `proposeConversation` does this from a press in the view (the task unsent, "Proposed by" the plugin, the person presses Send). Decided by the person 2026-12-30: no collected notes, no note counts, no "With notes" filter, no **Add the note** button. Not decided: whether every change gets a caption row in the diff to hold Ask.
- **The pane and the tab.** Ask is drawn in the tab. The `ask` message of `review.share` ([reviewShare.ts](file:plugins/git/views/reviewShare.ts)) is not this Ask: today it is the screen asking the pane for its list (on start, on another file, back in front), the screen walking all files when no pane answers. Ask on a change needs no message to the pane.
- **The end screen**, once every file is viewed, in place of today's "All files viewed" in the bottom bar: what was viewed (the files and their +/−), and the way on: to the pull request, or to ending a conversation's worktree (the End-worktree card below).
- **Mockups**, HTML, in the main checkout's `.papote/mockups/git/review-redo/` (git-ignored: on the person's computer only; in the Mockups tab, folder `git/review-redo`): `4 Ask box open` and `5 Everything viewed` are step 3's, though they still draw collected notes, which the decision drops. `1` is step 2's, `2` and `3` are mid-review (unified, split), `6` the alternative not chosen (a review queue with no file tree).

**Left out of step 2.**

- `j` / `k` in the choosing list: the SDK's `ui-item-list` takes no keys of a view's and keeps no focused row, so it needs a change in `packages/plugin` and `shell/`.
- "N of M" and "edited since" are counted only for the 3 newest started reviews, never for a pull request's (it would fetch from GitHub); the others say "N files viewed".
- With many worktrees, the counts of the `worktrees` answer run out of time (`COUNTS_MS`, 3 s, in `backend/src/viewed.rs`; on 2026-12-30 about ten of 40 were counted): the others say "not counted in time" and stay under Conversations with changes even with nothing to review.
- No relative time nor avatar on conversations: nothing gives them.

**Other.** Two windows on the same review share the list order and Refresh, until the shell gives a view a window id.

### Design rationale: the file list

**Problem.** A column of checkboxes reads as a to-do list, has no structure or size, and one mis-click marks a file the person has not read. The list's job is to be a map of the change: where am I, what is left, what moved since I looked, which files are big, how do I get to the next one.

**Options considered.**

- *Checkbox list (before).* Dropped.
- *Flat list sorted by size.* Kept as an option (Flat list, Sort: Most changed lines), not the default: it loses the folder context.
- *File tree like Files' Explorer and the Git tab.* Chosen: rows, icons, letters and compact folders the person already knows.
- *A "Viewed" button in each row.* Dropped: the checkbox under another name.

**Rows.** Compacted folders (`backend/src`), type icons, and the status letter at the row's end, so the name gets the room; its tooltip names the status, the whole path and a renamed file's old one, which the row's menu also starts with. The +/− counts show in a wider pane only. Viewed is shown by the row, not by a control:

- Viewed: the text keeps its contrast, with a green dot named "Viewed" for screen readers.
- Current: selection highlight.
- Changed since viewed: an "edited" badge.
- Folded: a "folded" badge. Deleted: letter D. Renamed: letter R.

Marking happens from the tab's **Viewed** or **Viewed, next**, the key `v`, or the row's context menu. Filter chips: All, Unviewed, Edited. Letters and colours follow the Git tab (A green, D red, R blue, M neutral); M is not amber, since amber means "edited since viewed".

**List options** (sliders button): Tree or Flat list; Sort by Path, Most changed lines or Status; viewed files kept in place, moved to the end, or hidden; Compact folders; Expand all, Collapse all.

### What exists in the code, and what is new

| Piece | Today | New |
|---|---|---|
| Sources | `review.rs` takes `pr` (an open pull request from the GitHub remote), `branches` (`base`, `head`, optionally with a worktree's uncommitted changes) and `folder` (the main checkout or any worktree by its slug, working tree included, against the merge base). | — |
| Comparison | `compare.rs` resolves two refs, computes the merge base, lists files with letters and counts, reads one file's two sides. | Reused as is. |
| Choosing list | **Built 2026-12-30**: `review.started` lists the reviews with marks; the pane adds the `worktrees`, `branches` and pull request answers and the main checkout's changes, one list in groups with a filter and chips (above). | `j` / `k`, counts for more started reviews (Still to do). |
| A conversation's base | `viewed.rs` keeps a `base` commit hash in the worktree's record. | The `worktrees` answer must say what the conversation started from (name when known, else the hash). |
| File tree | **Built 2026-12-30**, in the Review pane ([reviewTree.ts](file:plugins/git/views/reviewTree.ts), [reviewTreeModel.ts](file:plugins/git/views/reviewTreeModel.ts)): a virtual `ui-tree`, compact folders, file icons, the letter at the row's end, filter box and chips, options menu, flat list and sort, `j k v n /`, row context menu. | Per-folder counts and self-folding. |
| Viewed marks | `review.mark` stores a file's blob id; a listing says `reviewed`, or `modified` when the content moved on. A mark is sent only for a diff that was shown. | Drawn as above. |
| Diff | **Built 2026-12-30**: `FileDiff` ([fileDiff.ts](file:plugins/git/views/fileDiff.ts)) draws the tab's `ui-diff` with `controls: false` and `fill: true`, the tab drawing "Change n of m" from its `current` event; long lines wrap. Unified or Split and Hide whitespace are one choice for the whole plugin. | — |
| Expand context | None. | Rows between and around hunks, from the file's full text. |
| Folded files | Open with **Load diff** ([reviewFolded.ts](file:plugins/git/views/reviewFolded.ts)). | A rule list in Settings, matched in the backend so the list can say `folded` and why. |
| Remembered options | None. | Layout, whitespace and list options as plugin settings. |
| Opening Review from elsewhere | **Built 2026-12-26**: the address names the comparison (a source's worktree included, in `folder`) and the file shown; the agent's `git.show_changes` card and See diff in a conversation's menu open it, and the pane adopts what the address names ([[Git plugin › Worktrees#See diff]]). | The End-worktree card's **Review the changes first**. |

### Mockups

These mockups draw the tree and a stack of files in the tab; the build has the tree in the Review pane and one file at a time in the tab.

- [Files changed](mockup:git-redesign/Review%20-%20Files%20changed) (unified)
- [Split view](mockup:git-redesign/Review%20-%20Split%20view)
- [Compare picker](mockup:git-redesign/Review%20-%20Compare%20picker)
- [File list states](mockup:git-redesign/Review%20-%20File%20list%20states)
- [All viewed](mockup:git-redesign/Review%20-%20All%20viewed)
- [Settings - Folded files](mockup:git-redesign/Settings%20-%20Folded%20files)

**The setting.** In the Git plugin's settings, an editable list of glob patterns, with defaults for lockfiles (`**/pnpm-lock.yaml`, `**/package-lock.json`, `**/Cargo.lock`) and generated files (`**/*.min.js`, `**/*.gen.ts`, `**/dist/**`), a `!` prefix to keep a file, two switches (renames with no edits; files over the size limit), a "Try a path" field and **Restore defaults**.

## Other screens

### Git tab, Changes

One pane with Changes, Review and History as a rail, the branch chip with Push, a commit box and the staged and unstaged files; a link at the end opens Review against `dev`.

[Git tab - Changes](mockup:git-redesign/Git%20tab%20-%20Changes)

### Branch view

The branch with Pull and Push, quick chips for `main` and `dev`, a scoped list (local, remote, in worktrees) and the branch's history, with **Compare with dev** and **Review**, which open the Review with the picker filled in.

[Branch view](mockup:git-redesign/Branch%20view)

### Dashboard panels

The Branch, pull request ("Needs you") and Worktrees panels. Commit, Push and Merge act directly from the panel. **Review** on a pull request opens the Review on that pull request.

[Dashboard panels](mockup:git-redesign/Dashboard%20panels)

### End-worktree card

A conversation's card when its worktree is ready to end: what it holds, **Review the changes first** (opens Review with the conversation picked), then the ways to end it.

[End-worktree card](mockup:git-redesign/End-worktree%20card)
