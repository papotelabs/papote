---
name: Monitor – errors and edge cases
script: worktree-preview
tags: [plugin, monitor, unhappy]
proposedBy: agent
---
## Goal
Check the Monitor tab with filters that match nothing, a process that has ended, the public IP off or unreachable, alert settings, and a reload.
## Steps
1. Start worktree-preview and open its URL; open a workspace and its Monitor tab, then Processes.
2. Type 'zzzz-no-such-process' in 'Filter processes'; check 'No process matches' with 'Nothing matches the filter and the kind chosen.' and no blank view; clear it. Type 'pid:99999999'; check it says nothing matches rather than erroring; clear it.
3. Open a process's details, then wait for or choose a short-lived one (for example a terminal command's process) that ends; check the drawer says 'PID N is not running now' with 'It ended, or it is not one of Papote's processes.' and keeps the memory it sampled.
4. Open Settings > Monitor and turn 'Show the public IP' off; back in the header check 'public IP' reads 'off' with the tip 'Settings › Monitor › Show the public IP'; turn it back on and check it reads 'looking up…' then an address or 'unavailable' (never an endless spinner or a crash).
5. Set 'Memory alert above' to 1 (%); go to Overview and the Dashboard 'Monitor's alerts' panel if present; check a memory alert shows with its culprit, and an alert chip in the header/status bar ('alert since …'); then set it back to 25 and check the alert clears (it may take a sample or two).
6. Try an invalid value in 'Memory alert above' (0 or 101) and 'Disk alert under' (0); check each is refused with a clear message and the old value stays; set 'Notify on alerts' back to its original value.
7. Untick one 'Process kinds counted' (for example 'Language servers'); check those rows turn greyed and 'not counted' and totals drop; tick it again.
8. Reload the page on the Memory page; check it comes back on the same page with data, and shows 'Reading Papote's processes…' briefly rather than a blank view.
9. Open Disk; check that 'The data folder was not found' or 'The storage could not be read' is NOT shown in a normal preview; if a read failure does show, check it gives the reason text and recovers on 'Read again' / reload.
10. Read the browser logs for errors; stop the Runner run.
## Expected
Empty filters and ended processes say so in plain words, the public IP off/unavailable states are clear, alert settings reject invalid values and alerts raise and clear, greyed kinds are marked 'not counted', a reload recovers with data, settings are restored, and no unexpected errors are logged.
