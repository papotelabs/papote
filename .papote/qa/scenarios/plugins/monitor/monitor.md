---
name: Monitor
script: worktree-preview
tags: [plugin, monitor]
proposedBy: agent
---
## Goal
Check the Monitor tab's four pages (Overview, Processes, Memory, Disk), its range and header, the status bar item, and its settings. It is read-only: nothing is stopped or deleted.
## Steps
1. Start worktree-preview and open its URL; open a workspace and its Monitor tab.
2. Check the header: 'papote-server', 'running' (after 'waiting for the first sample'), a PID, 'up …', the process count, 'this computer: N cores · memory', CPU and memory, 'LAN' address and 'public IP'; press 'Copy the LAN address' and check 'Copied'.
3. Check the sub-navigation 'Overview', 'Processes', 'Memory', 'Disk' and the 'Time range' choices '10 min', '1 h', '24 h'; change the range and check the charts redraw.
4. Overview: check the tiles and charts show values (not blank) and the events/alerts area reads normal or lists an alert.
5. Processes: check the table (Name, PID, Kind, CPU, Memory, Uptime), type the server's name in 'Filter processes' and check the 'N of M processes match' line, then clear it; click a kind chip (for example 'Plugins') and check the rows filter; switch 'Show as' Tree and Flat; sort by Memory.
6. Open a process's details ('Show details'); check the drawer shows Kind, Parent, Started, CPU, Memory chart and Command line; press 'Copy PID' and check 'Copied'; close it with 'Close the details'. Never stop a process: Monitor offers no stop.
7. Leave 'All processes' off; check no 'Other processes' section shows. Turn it on, check 'Other processes (N)' lists the computer's other processes with 'the rest of the computer, not Papote's'; turn it off again.
8. Memory: check the memory by kind and the consumers list show with no error. Disk: check 'Papote's storage', the data folder size, the category table (SQLite store, Plugin data and caches…), 'Largest items' and the drive card, and the line 'Monitor only measures and shows: it deletes nothing.'
9. Check the status bar item at the right shows Papote's memory and CPU; open Settings > Monitor, set 'Status bar item' to 'Hidden', check it disappears, then set it back to 'Memory and CPU'. Also check 'Sample every', 'History kept', 'Memory alert above' show; change nothing else.
10. Open the Dashboard if present, add the 'Papote's health' panel and check CPU, memory and disk show; remove it.
11. Read the browser logs for errors; stop the Runner run.
## Expected
Every Monitor page shows live, non-blank data, the range, filters, chips, tree/flat and details drawer work, copy buttons report 'Copied', the optional 'All processes' list appears only while on, the status item follows its setting, nothing is stopped or deleted, settings are restored, and no errors are logged.
