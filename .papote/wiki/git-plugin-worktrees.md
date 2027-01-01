# Git plugin › Worktrees

A conversation can work in a Git worktree of its own, `.papote/work/<name>` on the branch `papote/<name>`. The Git plugin (`plugins/git`) ends such a conversation in one of four ways: three with a form that says what it will do before the person confirms, discard at one click. It also shows the person what a conversation changed (See diff, below). This page is for developers working on those endings and that view; the first three are summarised from the plugin's guide, the fourth in full.

This page was written from the code of the branch that added the fourth way (Git plugin 0.5.0, commit "Git: End, push and open a pull request"). The other ways were not re-read line by line: check `plugins/git/backend/src/finish_plan.rs` before relying on their details.

## The four ways

They are the `end` list of the plugin's `conversation.workingFolder` entry in `plugins/git/plugin.json`, in this order. The list is fixed by the manifest, and the core allows at most 5 entries.

| id | Title | Does |
|---|---|---|
| `merge` | End and merge into the current branch | Commits what is uncommitted, brings the branch into the workspace's current branch (squash, rebase or merge commit), removes the worktree and the branch. Nothing reaches a remote. |
| `push` | End and push to a branch | Commits what is uncommitted, pushes the branch with `-u`, never forced, removes the worktree. The local branch stays. |
| `pull-request` | End, push and open a pull request | As `push`, then opens a GitHub pull request, and ends only when GitHub has it. See below. |
| `discard` | End and discard (shown as End and clean up when nothing is lost) | Removes the worktree and its branch at once, with no dialog, unsaved work included (`"immediate": true`). Its toast says what was removed, how many uncommitted files went with it and, when its commits are on no other branch, `git branch <branch> <tip>` to get them back ([finish_end.rs](file:plugins/git/backend/src/finish_end.rs)). The only red choice. |

Mockups: [1 Branch chip on the main checkout](mockup:git-worktrees/1%20Branch%20chip%20on%20the%20main%20checkout), [6 End menu with a worktree](mockup:git-worktrees/6%20End%20menu%20with%20a%20worktree), [7 End and merge dialog](mockup:git-worktrees/7%20End%20and%20merge%20dialog), [8 End and push dialog](mockup:git-worktrees/8%20End%20and%20push%20dialog), [9 End and discard dialog](mockup:git-worktrees/9%20End%20and%20discard%20dialog) (no longer built: discard has no dialog from a menu).

The person ends a worktree from the conversation's End menu only: the end actions in its ⋯ menu, or **End** beside Send, which for such a conversation opens a menu of the same actions ([ComposerEnd.tsx](file:shell/src/ui/dock/ComposerEnd.tsx)). Merge, push and pull request open their dialog; discard ends at one click, its item without an ellipsis ([endNow.ts](file:shell/src/state/endNow.ts)); chosen under its safe title, End and clean up, the shell asks the plan again first and runs nothing when work would now be lost, showing the red title again with a toast saying why. An address with `?end=discard` still opens the dialog, so a link alone never ends a conversation; discard's plan there has no field (the **I understand** tick and the worktree fingerprint `state` were removed). The agent's `git.finish` tool and the card it left in the conversation were removed on 2026-12-22.

## End, push and open a pull request

**Built 2026-12-18** (branch `papote/add-a-fourth-way-to-end-a-conversation-t`; Git plugin 0.5.0). Code: `finish_pr.rs` (inputs, blockers, end handler) and `finish_pr_plan.rs` (summary and fields) in `plugins/git/backend/src/`, with `pull_request.rs` and `github.rs` doing the GitHub side. Mockups: [12 End, push and open a pull request dialog](mockup:git-worktrees/12%20End,%20push%20and%20open%20a%20pull%20request%20dialog) and [13 Pull request failed after push](mockup:git-worktrees/13%20Pull%20request%20failed%20after%20push). The mockups are sketches: where they differ from the rules below (mockup 12 shows a remote choice beside a commit message), the rules, taken from the code, win.

### When it is offered

- Only for a remote whose every URL (fetch and push) is an https URL on github.com, all of one repository. At most 20 remotes are read.
- The End menu always lists it, because the manifest's `end` list is static. With no such remote the dialog opens with the blocker `not-github` and the button stays off. Its message points to **End and push to a branch** for other hosts.

### The dialog's fields

The core's dialog takes 6 fields at most. The plan builds them in this order and truncates to 6, so the description would go first if there were more; the cases below never reach 7.

| Field id | Kind | Shown when | Value |
|---|---|---|---|
| `commitMessage` | multiline | there are uncommitted files | drafted message for them |
| `remote` | choice | the branch has no upstream yet, more than one GitHub remote, and no uncommitted files | `origin` if it is a GitHub remote, else the first one |
| `branch` | text | the branch has no upstream yet | the branch name pushed to |
| `title` | text | always | the subject of the first (oldest) commit the base lacks; else the subject of the commit message for the uncommitted files; else the conversation's title |
| `base` | choice | a base is known | the remote's default branch (its `HEAD`; else the workspace's current branch, `main` or `master` when the remote has it). Up to 20 branches, most recently committed first, the default marked `(default)` |
| `draft` | check | always | off |
| `description` | multiline | always | the commit subjects as a list, oldest first, then `… and N more` when the list is cut, then the subject of the uncommitted files' commit |

How the plugin fits the 6-field cap: the remote choice and the branch name are what is dropped. With uncommitted files and several GitHub remotes, the `remote` field is left out and a warning names the remote used ("commit the files in the worktree first" to choose another). Once the branch tracks a GitHub branch (an earlier push), `remote` and `branch` are both left out, since they are fixed. The largest plan is 6 fields (uncommitted files, no upstream: commit message, branch, title, base, draft, description).

The summary also lists the commits no remote branch has yet, the uncommitted files, and the ignored files deleted with the folder.

### Blockers

Besides `not-github` and the push's own blockers (shared with **End and push**): `no-base`, `invalid-base`, `same-branch` (base equals the branch), `empty-title`, `invalid-title` (more than one line or over the title limit), `invalid-body` (NUL character or over 60,000 bytes) and `no-changes` (no commit the base lacks and no uncommitted file).

### What the end handler does

1. Commits what is uncommitted, with the person's message (shared with **End and push**).
2. Pushes the branch with `-u`, never forced, unless the branch already tracks a GitHub branch.
3. Opens the pull request through `pull_request.rs`: head the local branch, base and title as given, body from the description, draft as chosen, with the conversation's `Papote-Conversation` reference.
4. Removes the worktree, updates the conversation's record and answers. The local branch stays.

It ends the conversation only when both the push and the pull request worked.

| Case | Result |
|---|---|
| Pull request opened | Ends. Message "Pull request #N opened: <url>…" and `link` `{ title: "Pull request #N", url }`. |
| A pull request from this head into this base is open already (`exists`) | Ends. Message "A pull request into <base> was open already: #N" with the same kind of link; GitHub's warnings are dropped. When GitHub names no URL, the message has no link. |
| GitHub refuses after the push (credentials, rate limit, no changes, timeout…) | The conversation and worktree stay. The message names the pushed branch and remote, then GitHub's cause, and says the push is not repeated. The refusal's `reason` is the one `pull_request.rs` gave. Mockup 13. |
| Retry after such a refusal | The branch tracks the remote branch, so remote and name are fixed and not offered. `create_pull_request` pushes again only when the remote lacks the branch or has it at another commit. Uncommitted files were committed already, so the commit message field is gone. |

### The link in an end answer

An end answer (`<handler>.end` → `{ ok: true, removed, message?, warnings?, link? }`) may carry `link: { title, url }`. It is generic, not Git's alone, and documented in `crates/papote-core/src/plugin_authoring.md`.

- `title`: one line, cut to 120 characters, shown as text.
- `url`: `https:` with a host, no user or password, at most 2,000 characters, normalised.
- A link out of shape is dropped and the end still succeeds (`crates/papote-core/src/plugin/end_link.rs`; read in `working_folder_end.rs`).
- It reaches the shell in `conversation.end`'s result (`ConversationEndResult.link`), never together with a card.

In the shell, the end toast gets a button labelled with the link's title that opens the address in the person's browser (`shell/src/state/conversationEnd.ts`).

## See diff

**Built 2026-12-26.** Two ways open the Git tab's Review screen on a change, and one builder, `route` in [show.rs](file:plugins/git/backend/src/show.rs), writes the address for both: `/w/<ws>/git/<file segments>?pane=git%3Areview&…` (no segments for the file list), the query holding `view=review`, `kind` (`branches` or `folder` here), and `base`, `head`, `uncommitted` and `folder` (the worktree's slug) as the comparison needs ([[Plugin system › Core slots]] for the route's `pane`).

- **See diff in a conversation's menu**: the manifest's `shell.menu` entry `see-diff` at `conversation/item`, handler `conversation.diff`. It only resolves the two sides, never lists the diff, and answers the route, which the shell follows; a refusal is a toast.
- **The agent's `git.show_changes`** ([show_tool.rs](file:plugins/git/backend/src/show_tool.rs)): leaves a `changes` card ([changesCard.ts](file:plugins/git/views/changesCard.ts)) saying what is compared, in which folder, and the files and lines changed then, with a **See diff** button. An agent never moves the person's screen: nothing opens until the person clicks. `folder` (`.` or a worktree, default the call's own folder), `show` (`uncommitted`, `branch`, `commit`), `base`, `head`, `rev` and `path` (a changed file to open on) say what to show. Nothing changed answers with no card. A `commit` whose parent a shallow clone did not fetch is refused, the refusal naming `git fetch --unshallow`; `git.show` gives such a commit with no files and no patch, and a `note`. Read-only.

What the menu's See diff shows, by the conversation's `workPlace`:

| `workPlace` | Shows |
|---|---|
| `own`, `shared` | The worktree named by `folder` (its own, or the one it shares): its branch with its uncommitted work, against what it started from: the record's base branch if it still exists, else its base commit, else the repository's default branch (`origin/HEAD`, else main, master, develop or dev). With none, a toast asks to pick the two sides in the Review pane |
| `workspace` | The main checkout's uncommitted changes, against HEAD |
| `own-pending` | Nothing: a toast says the worktree is made with the conversation's first message |
| A worktree that is gone | Nothing: a toast says it was removed, so there is nothing left to compare |

A card's address is fixed when the card is shown. Pressed after its worktree was removed, the Review screen says "This worktree was removed: there is nothing left to compare." ([review.rs](file:plugins/git/backend/src/review.rs) `gone`); a `commit` card names no folder, only two full hashes, and still opens.

The Review pane takes the comparison an address names when it differs from its pickers' ([review.ts](file:plugins/git/views/review.ts)): the pickers show it, it is kept as the last choice (unless the address has `from=history`: a commit the History opened leaves the person's own pick kept), and it is read. A review of one commit answers its facts as `commit` in `review.open`, with the state `shallow` when a shallow clone did not fetch its parent: the screen shows its header and says its changes cannot be shown. At compact width, where the screen shows the list or one file, an address that names a file opens on that file, **All files** going back to the list. The Review screen writes the file it shows into the address, replacing the history entry ([reviewAddress.ts](file:plugins/git/views/reviewAddress.ts)), so See diff pressed again after the person moved to another file is a new address and opens.

## Not built

- Updating a pull request that exists: the action opens one or uses the open one, and never changes its title or description.
- Pull requests from a fork, or to a repository other than the pushed one (`pull_request.rs` refuses `two-repositories`).
- Hosts other than github.com.
- Checked rendering of this page in the Wiki tab: not done when it was written.
