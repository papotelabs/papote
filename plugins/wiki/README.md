# Wiki plugin

Keeps a workspace's documentation as Markdown pages, filed in folders, linked by name and written from sources you can list. It adds a Wiki tab, a Pages pane, `wiki:` links, four agent tools and a writer agent, `wiki.writer`.

The index (`.papote/wiki.json`) and the pages (`.papote/wiki/`) live in the workspace folder, where the Wiki tab reads them. The agent tools work in the calling conversation's working folder: in a conversation with a Git worktree of its own (`.papote/work/<name>`), they read and write that worktree's wiki, so the pages go into the branch with the rest of its change.
