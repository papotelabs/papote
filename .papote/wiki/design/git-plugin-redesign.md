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
- **Built in steps** (decided 2026-12-30): step 1 is the pane and the tab below; steps 2 and 3 are under Still to do.
- **Conversations are a third kind of item in the base and compare selectors**, next to branches and worktrees. Picking one fills both sides: its worktree branch against the branch it started from. No mode switch.
- **Remembered for the whole plugin:** Unified / Split, Hide whitespace, and the file list's options (tree or flat, sort, where viewed files go). The diff's two are kept apart from the list's options.
- **Folded files** follow a rule list editable in the Git plugin's settings.

### The screen

**Built 2026-12-30 (step 1)**, in [review.ts](file:plugins/git/views/review.ts) and [reviewRail.ts](file:plugins/git/views/reviewRail.ts) (the pane), [reviewDiff.ts](file:plugins/git/views/reviewDiff.ts), [reviewColumn.ts](file:plugins/git/views/reviewColumn.ts) and [reviewFile.ts](file:plugins/git/views/reviewFile.ts) (the tab).

**The Review pane.** Before a review is open, the compare picker: `base ← compare`. Each side lists conversations, worktrees (with their conversation's title), branches, and **Uncommitted changes** (the main checkout's or a worktree's), filtered by kind. Conversations come first and say "fills both sides"; one with no worktree is greyed ("no changes of its own"). Once a review is open the pane shows, top to bottom:

1. **Review something else**, which opens the picker again with **Back to the review**.
2. The source's title and `base ← compare`, Refresh, and **Include uncommitted changes** for a conversation's pair.
3. The progress: "6 of 14 files viewed" with its bar, the total +/−, the files edited since viewed.
4. The filter ("Filter by path"), the chips All, Unviewed, Edited, the list's options, and the tree.

A read of the same review that fails keeps the list read before, its scroll and its folders, with "Not refreshed: this list is from the last read." and **Retry**. A folder Git cannot read says what it is in the pickers' place.

**The tab** holds the file alone:

1. A header: the file's letter and path, **Viewed**, Unified | Split, **Show the list of files** (opens the pane again), and ⋯ with Hide whitespace, Open in editor and Refresh.
2. A line: ‹ "File 9 of 14" ›, the file's +/−, the two sides, and "Change 2 of 2" with ↑ ↓. A diff opens on its first change.
3. The diff, filling the height, with no box.
4. A bar at the bottom, also in place of a diff (a binary file, a submodule, a diff too large, no change, a failure): "8 files left to view", **Skip** while there is a file to skip to, and **Viewed, next: …**, which marks the file and shows the next one not viewed; after the last file, the end message.

A mark is only ever of a diff that was shown: while the diff is read, **Viewed** and `v` do nothing, and a mark refused because the file changed since it was shown reads the review again, the file staying not viewed. A path the review lacks says "… is not in this review." and offers **Open the first file not viewed**. Folded files (lockfiles, generated files, renames with no edits, files over the size limit) open with **Load diff** and count in the totals.

The tab walks the files in the pane's filter and order while the pane answers, all the files when it is closed. At compact width the pane stands above the file.

Keys, over the pane and the tab (scope `git.review`, never while typing, listed in the command palette): `v` viewed and next, `n` skip to the next file not viewed, `j` next file, `k` previous file, `/` the filter. In the tree itself, `j`/`k` and the arrows move its cursor and Enter opens ([reviewKeys.ts](file:plugins/git/views/reviewKeys.ts)).

### Still to do

- Step 2: the new list for choosing what to review, in place of the compare picker.
- Step 3: Ask on each change, and the end screen with the way on to the pull request or to ending the worktree.
- Two windows on the same review share the list order and Refresh, until the shell gives a view a window id.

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
| Sources | `review.rs` takes `pr` (an open pull request from the GitHub remote), `branches` (`base`, `head`) and `folder` (the main checkout or a worktree, working tree included, against the merge base). | One picker that builds these sources. Uncommitted changes of **any** worktree as a side (`folder` exists, but only for the folder the Git tab looks at). |
| Comparison | `compare.rs` resolves two refs, computes the merge base, lists files with letters and counts, reads one file's two sides. | Reused as is. |
| Picker items | `branches` and `worktrees` handlers; a worktree row has `slug`, `conversation`, `title`, `branch`, `ahead`, `changed`, `gone`. | One filterable list with kinds, conversations inside it. |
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
