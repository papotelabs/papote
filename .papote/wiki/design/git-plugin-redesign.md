# Git plugin redesign

*Decisions as of 2026-12-21 (four mockup rounds). Mockups are in the Mockups tab, folder `git-redesign`; the Review ones are HTML. Code read: `plugins/git/shared/compare.ts`, `shared/worktrees.ts`, `views/compare.ts`, `views/review.ts`, `views/changeTree.ts`, `backend/src/compare.rs`, `backend/src/review.rs`, `backend/src/viewed.rs`.*

## Problem and users

The Git plugin shows changes, branches and a Review panel, but the pair to compare is chosen through other screens, and a large change gives no sense of where the reviewer is or what is left. The person who reviews (their own conversation's worktree before ending it, a colleague's pull request, a branch against `dev`) wants what GitHub's pull request **Files changed** tab gives: a tree of the change, "Viewed" marks, unified or split.

## Review

The Review tool is for **manual review**: the person reads the diff and marks files viewed. No comments, no agent, no automation, nothing written to GitHub: the viewed marks stay in Papote (`.git/papote-review.json`).

### Decisions

- **Manual only.** No risk grouping, no heuristics, no comments.
- **The file list is a file tree, not a list of checkboxes** (rationale below).
- **One file's diff at a time** in the right pane, with Previous / Next and `n` for the next unviewed file. The stacked, GitHub-style list was drawn and dropped: the person found it confusing.
- **Conversations are a third kind of item in the base and compare selectors**, next to branches and worktrees. Picking one fills both sides: its worktree branch against the branch it started from. No mode switch.
- **Remembered for the whole plugin:** Unified / Split, Hide whitespace, and the file list's options (tree or flat, sort, where viewed files go).
- **Folded files** follow a rule list editable in the Git plugin's settings.

### The screen

1. **Header, the compare picker**: `base ← compare`. Each side lists conversations, worktrees (with their conversation's title), branches, and **Uncommitted changes** (the main checkout's or a worktree's), filtered by kind. Conversations come first and say "fills both sides"; one with no worktree is greyed ("no changes of its own"); a branch checked out by a conversation's worktree is listed under the conversation only. After a conversation is picked, a "Conversation: …" chip and an **Include uncommitted changes** switch appear; changing either side afterwards makes the pair plain branches again.
2. **Summary bar**: "12 files changed +406 −63", a "3 / 12 viewed" progress bar, **Unified | Split**, **Hide whitespace**.
3. **Left, the file tree** (below).
4. **Right, the current file's diff**: a header with the path, the +/− counts, **Viewed**, **Open in editor**, Previous / Next; hunk headers and **Expand context** rows. A file edited after it was viewed comes back unviewed with **Changed since viewed**.
5. **Folded files** (lockfiles, generated files, renames with no edits, files over the size limit) open with **Load diff** and a note that the rules come from Settings. They count in the totals and can be marked viewed.
6. **All viewed**: the end state, with the way on to the pull request or to ending the worktree.

Keys: `j`/`k` or arrows move in the tree, Enter opens, `v` marks viewed, `n` jumps to the next unviewed file, `/` focuses the filter.

### Design rationale: the file list

**Problem.** A column of checkboxes reads as a to-do list, has no structure or size, and one mis-click marks a file the person has not read. The list's job is to be a map of the change: where am I, what is left, what moved since I looked, which files are big, how do I get to the next one.

**Options considered.**

- *Checkbox list (before).* Dropped.
- *Flat list sorted by size.* Kept as an option (Flat list, Sort: Most changed lines), not the default: it loses the folder context.
- *File tree like Files' Explorer and the Git tab.* Chosen: rows, icons, letters and compact folders the person already knows.
- *A "Viewed" button in each row.* Dropped: the checkbox under another name.

**Rows.** Compacted folders (`backend/src`), type icons, a status letter, +/− counts in two right-aligned columns. Viewed is shown by the row, not by a control:

- Unviewed: bold name, like unread mail.
- Viewed: dimmed name and a quiet ✓.
- Current: selection highlight.
- Changed since viewed: an amber "edited" badge, name bold again.
- Folded: a "folded" badge. Deleted: letter D, name in the danger tone. Renamed: letter R, the old name under the new one.
- A folder shows its viewed count (2/3) and folds itself once every file in it is viewed.

Marking happens from the diff's header (**Viewed**), the key `v`, or the row's context menu. Filter chips: All, Unviewed, Edited. Letters and colours follow the Git tab (A green, D red, R blue, M neutral); M is not amber, since amber means "edited since viewed".

**List options** (sliders button): Tree or Flat list; Sort by Path, Most changed lines or Status; viewed files kept in place, moved to the end, or hidden; Compact folders; Expand all, Collapse all.

### What exists in the code, and what is new

| Piece | Today | New |
|---|---|---|
| Sources | `review.rs` takes `pr` (an open pull request from the GitHub remote), `branches` (`base`, `head`) and `folder` (the main checkout or a worktree, working tree included, against the merge base). | One picker that builds these sources. Uncommitted changes of **any** worktree as a side (`folder` exists, but only for the folder the Git tab looks at). |
| Comparison | `compare.rs` resolves two refs, computes the merge base, lists files with letters and counts, reads one file's two sides. | Reused as is. |
| Picker items | `branches` and `worktrees` handlers; a worktree row has `slug`, `conversation`, `title`, `branch`, `ahead`, `changed`, `gone`. | One filterable list with kinds, conversations inside it. |
| A conversation's base | `viewed.rs` keeps a `base` commit hash in the worktree's record. | The `worktrees` answer must say what the conversation started from (name when known, else the hash). |
| File tree | `review.ts` and `changeTree.ts`: a virtual `ui-tree` of `ui-list-item` rows, compact folders, file icon, letter badge, reviewed and modified badges, typeahead. | Dim/bold instead of an icon button, per-folder counts and self-folding, right-aligned +/− columns, type icons, renamed rows, filter box and chips, options menu, flat list and sort, `j k v n /`, row context menu. |
| Viewed marks | `review.mark` stores a file's blob id; a listing says `reviewed`, or `modified` when the content moved on. | Drawn as above. |
| Diff | `FileDiff` has unified and split; `Whitespace` is read by `compare.file` and `review.file`. | One choice for the whole plugin; Previous / Next in the header. |
| Expand context | None. | Rows between and around hunks, from the file's full text. |
| Folded files | None. | A rule list in Settings, matched in the backend so the list can say `folded` and why. |
| Remembered options | None. | Layout, whitespace and list options as plugin settings. |
| Opening Review from elsewhere | **Built 2026-12-26**: the address names the comparison (a source's worktree included, in `folder`) and the file shown; the agent's `git.show_changes` card and See diff in a conversation's menu open it, and the pane adopts what the address names ([[Git plugin › Worktrees#See diff]]). | The End-worktree card's **Review the changes first**. |

### Mockups

The diff pane in these mockups still stacks files; the build shows one file at a time.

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
