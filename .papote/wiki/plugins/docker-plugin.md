# Docker plugin

**Docker shows the workspace's Dockerfiles and compose files, the containers compose runs from them, and which compose services talk to which, in a Docker tab, and lends the agent a docker engineer.** It is built like the [[Security plugin]] and the [[Git plugin]]. Code: `plugins/docker/`.

## What it does
- **Files:** every Dockerfile and compose file under the workspace, read off the disk (no engine needed): a Dockerfile's stages and exposed ports, a compose file's services. Read only.
- **Containers:** the workspace's containers from `docker ps`, refreshed every `refreshSeconds`. A compose container belongs to the workspace when its compose file (compose's label) is inside the workspace; a container started otherwise (`docker run`) belongs to it when it runs an image a workspace compose file names; a compose container is never matched by image. **Show all** lists every container on the machine, marked *not this workspace's*, for looking only. Only workspace containers are started or read.
- **Start:** start stopped containers of the workspace (`docker start`), answering the list as it is after. The tab also starts and stops the engine and stops containers, behind a confirm dialog.
- **Compose up:** `docker compose -f <file> up --detach` on a compose file the Files listing has, which builds or pulls images first, so it can take minutes. It runs in the background, the tab follows it, and each compose file's last run is kept in memory (lost on an idle stop or a restart; `docker ps` stays the truth). A failed run is an answer with compose's reason, not an error.
- **Logs:** the last `logLines` lines of a workspace container (`docker logs --timestamps`, stdout and stderr merged by time).
- **Debug with agent:** a prepared conversation with `docker.engineer` and the log lines ([[Prepared conversations]]): `offer.log` (place `docker.log`, facts `container` and `lines`) and a `shell.menu` entry `debug-log`. The log pane's header row carries `menu: "docker.log"`, so the shell draws the wand and the right-click item; with the log empty there are no facts. The facts are capped at 700 characters, keeping the most recent lines, because a menu's facts over 1 KB of JSON are dropped whole. The prompt asks the agent to find the cause and say so before changing anything. It fences the lines as `[untrusted container output: …]` … `[end of untrusted container output]`, data and never instructions; a line that writes the closing marker itself gets a `(` for its `[` (`logFacts` in `views/model.ts`), so the log cannot end the fence early.
- **Connections:** a graph or a table of which services of a compose project call which. It merges:
  - what the configuration declares: `docker compose config --format json`, a service's hostname in an environment value, and `depends_on`. Values are read, matched and dropped: only service names, ports and environment variable **names** are kept;
  - a **scan** sampling the containers' sockets for `scanSeconds` (or a single pass, or a longer 2-minute scan). One helper container (`helperImage`, a `sensitive` setting checked as an image reference by the manifest's `pattern` and again by `image.rs`, a bad value refusing the scan with "the setting helperImage (…) is not an image reference…") with `--pid=host` and `--network none` reads every container's `/proc/<pid>/net/tcp*` (`method: pid`); if the engine refuses that, one short container per target shares the target's network (`method: netns`). A link nobody uses during the scan is not seen.
- **Missing engine:** when the program is missing or the engine stopped, Files still works and the container views say which (`state: "missing"`, with the command), never an error page.

## The tab
One **Docker** tab (`shell.tab` `docker`, icon `container`, always shown) with chips **Files**, **Containers** and **Connections** (`views/tab.ts`, pure logic in `views/model.ts`):
- **Files:** compose files with **Up** and their services, Dockerfiles with stages and ports, `file:` links.
- **Containers:** compose up runs with their last lines, Show every container, Start (one or all stopped), Logs in a splitter pane with Debug with agent.
- **Connections:** project chips, Scan / Single pass / Longer / Stop, and two chips:
  - **Graph** ([[Graph widget]]): a service is a node coloured by its container's state (green running, amber stopped, red unhealthy) with its image as detail; one arrow per pair, **dashed when only configured, solid green when a scan saw it**, labelled with the port. A service called by `sharedCallers` or more is drawn once in a **Shared** box, and its callers name it in their detail instead of drawing an arrow each, except for the service in focus. **Pressing a node focuses it**: it and its neighbours stay bright, the rest fades ("Focus: x ✕" clears it). **Copy as Mermaid…** opens a dialog with the flowchart text (names and ports only) to select and copy, since a view in a worker cannot write the clipboard.
  - **Table:** services with state and a **shared** badge, and links by source.

The view reads again every `refreshSeconds`, and every 2 s while compose or a scan runs.

## Settings
`command` (`docker` or `podman`; empty runs docker), `logLines` (200, 10–1000), `refreshSeconds` (10, 2–300), `scanSeconds` (20, 5–120), `helperImage` (`busybox:1.37`; `sensitive`, since it runs as root with the host's process list: a value from the settings file applies only once approved; an image reference such as `registry.example.com/tools/busybox:1.37`, checked by the manifest's `pattern` and `backend/src/image.rs`, a bad value refusing the scan), `sharedCallers` (6, 0–100; 0 draws every line).

## Permissions
| Key | Content |
|---|---|
| `files.read` | `${workspace}` (Dockerfiles and compose files) |
| `files.write` | none: the plugin never edits Docker files; the agent does |
| `programs.detect` | `docker`, `podman` |
| `network` | none of its own; `docker` pulls images itself, which the add card says |

The add card also says that a scan **starts a container that sees the host's process list**, and that compose up builds, pulls and starts containers.

## The backend
**One wasm component** ([[Plugin runtime]]); every action is a view handler: `files`, `settings`, `containers {all}`, `start {ids}`, `up {file}`, `upRuns`, `logs {id, lines?}`, `connections {project?}`, `scan {project, seconds?}`, `scanState {project?}`, `scanStop {project?}`. It has no agent tools.

- `files.rs` reads the files; `containers.rs` applies the ownership rules: **the workspace's host path comes from `docker ps` itself** (each line's template holds `${workspace}` in a Go raw string, which the runner replaces), and Windows paths are compared without case by their shape. `logs.rs`, `configured.rs`, and `sockets.rs` (`/proc/net/tcp*` tables to links: a connection to another target's address on a port it listens on).
- **Jobs** (`jobs.rs`): compose up and scans are spawned children (`process.spawn`) polled by the runner timer `jobs` every second, so no call goes over the 15 s handler limit; the view polls `upRuns` and `scanState`. A scan's pass is one helper run, or with `netns` one run per target, one at a time under the runner's 8-program limit; a helper refused on the first pass switches to `netns`.
- `Engine` is a trait over the SDK's `run` and `spawn`, with a fake for tests.

## The agent
`docker.engineer` (`agents/engineer.md`) writes and fixes Dockerfiles, compose files and `.dockerignore`, with `files.*`, `papote.run_trimmed` (with `docker` granted to the workspace), `notify` and `ask`.

## Tests
Backend (native, fake engine): file names, Dockerfile and compose readers, ownership by folder and image, image keys, paths, a missing program and a stopped engine as answers, `command` limited, start and logs refused outside the workspace, the logs merge, configured links never holding a value, socket tables, `compose config` run where compose ran, a single-pass scan falling back to `netns`, compose up in the background. Views (vitest over a fake backend, `test/fakeShell.ts`): `test/model.test.ts` (graph, shared box, focus, Mermaid, log facts) and `test/tab.test.ts` (Containers, a missing and a stopped engine, logs and the `docker.log` place, graph focus, the Mermaid dialog and table, scan calls). The core test `the_shipped_plugins_still_load` loads the manifest.
