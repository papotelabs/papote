---
name: Rust – errors and edge cases
script: worktree-preview
tags: [plugin, rust, unhappy]
proposedBy: agent
---
## Goal
Check the Rust plugin fails safely: rust-analyzer missing or not started, a workspace without Cargo.toml, a failed start, and a reload mid-start.
## Steps
1. Start worktree-preview and open its URL; open a workspace whose folder has NO Cargo.toml (an empty folder) and its Dashboard tab.
2. Add the 'Rust diagnostics' panel; check it shows a clear state ('Not running', 'Not installed' or 'Did not start' with 'Try again') and not a blank or spinning panel.
3. Press 'Start rust-analyzer' (or 'Try again') if offered; check a clear message follows ('rust-analyzer did not start' with a reason, or 'Starting rust-analyzer…' then a state), the panel stays usable and nothing crashes.
4. If rust-analyzer is not installed on this machine, check 'rust-analyzer is not installed' shows with 'Open the plugin's settings'; press it and check the Rust plugin's settings open.
5. Press Start and reload the page at once; check the Dashboard returns with the panel in a coherent state.
6. Open a .rs file in Files in this workspace and press F12 and Shift+F12 on a symbol; check there is no crash and no frozen editor (a 'busy' or 'not found' answer is fine).
7. In the Rust plugin's settings, enter 0 and 100000 in 'Stop rust-analyzer after' and 0 in 'Longest wait for rust-analyzer'; check each is refused or clamped with a clear message and the field is restorable; restore the defaults.
8. Remove the panel from the dashboard.
9. Read the browser logs for errors; stop the Runner run.
## Expected
Every missing-tool or failed-start case shows a clear titled state with a retry or settings link, never a blank or stuck panel; invalid setting values are refused; nothing is left behind.
