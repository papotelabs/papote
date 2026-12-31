---
name: Settings
script: worktree-preview
tags: [shell, settings]
proposedBy: agent
---
## Goal
Check the Settings pages open, show their content, and keep a change.
## Steps
1. Start worktree-preview and open its URL; open a workspace.
2. Open Settings; visit each section in turn (General, Providers & models, Agents, Approval levels, Plugins, Marketplace, Secrets, Experimental and the others listed); screenshot each.
3. On each page check it is not blank, nothing is cut off and no error shows.
4. In Providers & models, check the demo provider is listed with its echo model.
5. Change one harmless setting (for example the theme or the auto title switch), leave Settings, come back and check it kept; then set it back.
6. Read the browser logs for errors; stop the Runner run.
## Expected
Every settings section renders without errors, the demo provider is listed, and a changed setting persists.
