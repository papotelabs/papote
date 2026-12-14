# Git

Gives the person and the agent the workspace's Git repository. It adds a Git tab with changes, staging, commit, push and diffs, a blame gutter in the editor, a branch switcher in the top bar, and agent tools to read the repository and to stage, commit and push. A conversation can also work in a Git worktree of its own, on a branch `papote/<name>`, and end by merging it into the workspace's current branch, pushing it to a remote, or discarding it; the agent can offer that end with `git.finish`, which leaves the person a card with the three choices, each opening the end dialog.
