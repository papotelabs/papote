# Docker

Papote's Docker plugin. Spec: the wiki page *Docker plugin*.

A **Docker** tab with three views:

- **Files:** every Dockerfile (stages, exposed ports) and compose file (services) in the workspace, read from disk, so it works without the engine. **Up** runs `docker compose -f <file> up --detach` in the background.
- **Containers:** the workspace's containers (a compose container whose compose file is in the workspace, or a `docker run` container running an image a workspace compose file names), refreshed every *Containers refresh* seconds; **Start**, **Stop**, **Logs** (stdout and stderr merged in order), and an option to list every container on the machine, marked as not the workspace's.
- **Connections:** which compose services call which, as a table: links compose configures (a service's name in an environment value, `depends_on`) and links a **scan** saw in the containers' sockets. Only service names, ports and variable names are kept, never a value.

The header's **Start engine** / **Stop engine** runs `docker desktop start|stop --detach` (Docker Desktop 4.37 and later) or `podman machine start|stop`; stopping asks first, since every container on the machine stops with it.

It lends the agent **docker.engineer**, for writing and fixing Dockerfiles and compose files.

## Needs

A Docker engine and its CLI, or Podman (*Docker command*). A scan runs *Connections helper image* (`busybox:1.37`) with `--pid=host --network none`; if the engine refuses, one short container per service with `--network container:<id>`.

## Build

`pnpm build` (views with esbuild, the backend with `cargo build --target wasm32-wasip2`); `pnpm test`, `pnpm lint`, `pnpm typecheck`.
