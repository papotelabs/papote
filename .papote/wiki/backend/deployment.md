# Deployment

Where Papote runs and how it is put together. Papote runs as a standalone desktop app for Windows; remote work boxes are on the [[Roadmap#8. Remote and phone]].

## Stack
- **Tauri** desktop app (`crates/papote-app`) with the **Rust server** (`papote-server`) as a sidecar binary; the same server runs unchanged in a Docker image.
- **TypeScript frontend**: the app shell in **SolidJS**, plugin views in Web Workers ([[Remote rendering]]).
- One WebSocket between them ([[Backend design#Transport]]). Backend and frontend meet only through the API ([[Backend design#Interfaces]]) and never assume the same machine, so the shell can later reach a remote server from the desktop app, a browser or a phone.

```mermaid
flowchart LR
    subgraph Desktop["Desktop app (standalone)"]
        FE1["App shell<br/>(frontend)"] --> BE1[Core backend] --> PB1[Plugin backends]
    end
    classDef shell fill:#6496f026,stroke:#6496f0
    classDef core fill:#5abe7826,stroke:#5abe78
    classDef plugin fill:#c86ec826,stroke:#c86ec8
    class FE1 shell
    class BE1 core
    class PB1 plugin
```

## The server image
- `Dockerfile` builds the server image; base images are pinned by digest (`RUST_IMAGE`, `RUNTIME_IMAGE`), and `/data` is mode 700. `papote-publish add-image` publishes it ([[Updates and distribution]]).
- **Updating**: the operator pulls a new image and restarts the container on the same volume. The server stops gracefully and snapshots the database before a migration; the snapshot is restored only after a real step error. On "database busy" or "locked" the start fails with `MigrationBusy` and the data stays at the last committed version.
- **Listening**: the server binds `127.0.0.1` only, so a container cannot be reached from outside until sign-in exists.
- **Hardening**: the container is the outer wall for agent commands and native plugins, so the operator runs it with `--cap-drop ALL`, `--security-opt no-new-privileges`, `--read-only` with `--tmpfs /tmp`, a `--pids-limit` and `--memory`. The full command line is in [[Updates and distribution#How the operator updates]].

## One server per data folder
The server takes an OS lock on `<data>/papote.lock` before binding or opening the store and holds it for the life of the process; a second server waits 5 s, then refuses to start with a Database failure ("another Papote server is using the data folder"). So two containers cannot share a data folder. The desktop app is single-instance per flavour and user session, so a second launch of the same flavour never meets this error; the installed Papote and a development build use separate data folders, so they do not meet it either ([[Backend design#Starting the sidecar]], [[Backend design#Two flavours side by side]]).

## Developing Papote
- **Shell in a browser:** `pnpm dev` in `shell/` runs `shell/scripts/papote-dev.mjs`: it makes a token, starts `cargo run -p papote-server` with the demo provider (no key) and the Vite origin allowed (debug builds only), then Vite on `127.0.0.1:1420`. Options: `--provider anthropic` (needs `ANTHROPIC_API_KEY`), `--provider auto` (the sidecar chooses), `--data-dir <dir>`. The server makes no workspace at boot: a fresh data folder starts with none, and the shell shows its First Run home until one is created ([[App shell and workspace]]). The boot screen under `pnpm dev`: [[Boot screen#Under `pnpm dev`]].
- **Plugins:** `pnpm build:plugins` at the root builds `@papote/plugin` and every plugin in `plugins/` ([[Plugin SDK]]).
- **Stopping processes:** stop only a process you started, by its PID or by the port it listens on (Vite's 1420), with `taskkill /PID <pid> /T /F`. Never by name or command line (`node`, `taskkill /IM node.exe`): that would end other Node processes on the machine, including the one the project is developed in, and with it every conversation.
