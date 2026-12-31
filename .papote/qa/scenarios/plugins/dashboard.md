---
name: Dashboard
script: worktree-preview
tags: [plugin, dashboard]
proposedBy: agent
---
## Goal
Check the Dashboard tab: dashboards, panels, notes and todos.
## Steps
1. Start worktree-preview and open its URL; open a workspace and its Dashboard tab.
2. Create a new dashboard named 'QA board'; check it shows in the dashboards list.
3. Rename it to 'QA board 2'.
4. Add a Note panel, write a short Markdown note in it; check it renders.
5. Add a Todos panel, add two items, tick one; check its state.
6. Add one conversation panel (Needs you or Working); check it renders without error.
7. Move and resize a panel; check others shift and nothing overlaps.
8. Reload; check the dashboard, panels, note and todos all kept.
9. Delete the 'QA board 2' dashboard; check it goes.
10. Read the browser logs for errors; stop the Runner run.
## Expected
Dashboards and panels can be created, edited, moved and removed, and everything persists across a reload with no errors.
