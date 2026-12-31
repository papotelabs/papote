---
name: Docker
script: worktree-preview
tags: [plugin, docker]
proposedBy: agent
---
## Goal
Check the Docker tab's three pages (Files, Containers, Connections) and its header. It starts no container and brings nothing up, so it works with or without an engine.
## Steps
1. Start worktree-preview and open its URL; open a workspace and its Docker tab (the plugin is experimental: if the tab is hidden, enable it in the plugin's settings and say so).
2. Check the header 'Docker' with 'Read again' and the tabs 'Files', 'Containers' and 'Connections' show, with no error callout.
3. On Files, check either the headings 'Compose files' and 'Dockerfiles' list the workspace's files (each path a link, each compose file with an 'Up' button and its services) or the empty state 'No Docker files' shows. Do NOT press Up.
4. Press 'Read again'; check the button reads 'Reading…' then returns, with no error.
5. Open Containers; check either the table (Container, State, Image, Compose, Ports, Status, Actions) with 'Show every container on this machine' checkbox, or the empty state 'Docker is not running' / 'Docker cannot be run' / 'No container' shows with a readable text. Do NOT press Start, Stop, Logs, 'Start engine' or 'Stop engine'.
6. Open Connections; check either the 'Project' selector, 'Show as' Graph/Table, and the 'Services' and 'Who calls whom' sections, or a clear 'unavailable' / 'No link known' message shows. Switch Graph and Table if offered. Do NOT run a scan.
7. Open Settings > Docker; check 'Docker command' (docker, podman), 'Log lines', 'Containers refresh', 'Connections scan' show; change nothing.
8. Read the browser logs for errors; stop the Runner run.
## Expected
The Docker tab's Files, Containers and Connections pages each show either their content or a clear empty/unavailable state, the header refreshes, nothing is started, stopped or brought up, and no errors are logged.
