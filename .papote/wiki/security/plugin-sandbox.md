# Plugin sandbox

How a plugin's code is isolated, on Windows, Linux and macOS alike. For people who build the core, the runner and plugins. What a plugin is made of: [[Plugin manifest]]; the process, protocol and lifecycle: [[Plugin runtime]]; the threats: [[Threat model]]; all the layers that isolate a plugin (this runner, views, programs, network, secrets, the grant, the hosted box) on one page: [[Plugin isolation]].

A plugin's backend is a **WebAssembly component**, written in Rust. Papote starts a small **runner** program per plugin per workspace; the runner holds the component and gives it **only** the files, hosts, programs and secrets the person granted. The component has no other way out. The runner reports every use to the core. Programs a plugin runs (git, cargo) are not inside the sandbox on any OS: they run as the person, through the same checks, and the add card says so.

## Why one mechanism
One mechanism on three OSes, not one native wall per OS:

- **The same on every OS.** One code base, one behaviour, nothing per OS to verify.
- **No administrator step.**
- **Fast and light.** A component starts in milliseconds; there is no image, no daemon.
- **Safe by construction.** The component has no system interface except what the runner gives it. There is no path check to get wrong: a path that was not granted does not exist for it.
- **Proven.** Zed, Lapce, Shopify Functions and Extism isolate third-party code this way.

The runner is part of Papote's trusted code, like the core. Containers or micro-VMs on the desktop were not used (Linux tools only, heavy, an administrator step); the container is the hosted work box ([[Deployment]]), where the runner runs inside it unchanged.

## The shape
```mermaid
flowchart LR
    S[App shell] -->|handler calls| C[Core]
    C -->|"start with the grant;<br/>JSON-RPC over stdio"| R["Runner<br/>(papote-plugin-runner, WASI host)"]
    R <-->|"only what the host gives"| B["Plugin backend<br/>(WebAssembly component)"]
    R -->|"granted programs,<br/>clean environment"| G[Programs]
    R -->|"files, network, secrets<br/>after the checks"| N[Disk and network]
    G -->|"HTTPS_PROXY + the plugin's credential"| P[Core proxy]
    P --> N
    R -.->|"activity: every call and refusal"| C
    classDef shell fill:#6496f026,stroke:#6496f0
    classDef core fill:#5abe7826,stroke:#5abe78
    classDef plugin fill:#c86ec826,stroke:#c86ec8
    class S shell
    class C,P,R core
    class B,G plugin
```
The runner is drawn green: it is trusted code, like the core. The component and the programs are purple: they are the plugin's.

The channel between core and runner is the channel any plugin has: JSON-RPC over stdio, MCP `initialize`, `tools/list` and `tools/call`, handler calls, the notifications `status.changed` and `view.event`, `notifications/cancelled`, the timeouts and the tool-list cache ([[Plugin runtime]]).

### From Add to a call
```mermaid
sequenceDiagram
    autonumber
    actor P as Person (shell)
    participant C as Core (gateway, engine)
    participant S as SQLite store
    participant H as Host (papote-plugin-host)
    participant K as Compiler (runner --compile)
    participant R as Runner (papote-plugin-runner)
    participant W as Component (wasm)

    rect rgba(100, 150, 240, 0.12)
    Note over P,K: 1. Add
    P->>C: Add (the plan the person saw)
    Note over C: same_grants: the plan now must equal the plan shown
    C->>C: PluginGrant::of, program paths, component SHA-256
    C->>S: record the grant (permissions, backend kind, SHA-256, program paths)
    C->>H: set_added
    H-->>K: precompile in the background: --compile component cache
    K->>K: write compiled/id/ (written then renamed)
    K-->>H: the SHA-256 of the bytes compiled (last line of stdout)
    end

    rect rgba(90, 190, 120, 0.12)
    Note over P,W: 2. First call
    P->>C: a tool call
    C->>H: tools/call
    Note over H: grant.allows(kind): the manifest's kind must be the recorded one
    H->>H: wait for the compile (a failure is the start's error)
    Note over H: only then take the start lock
    H->>H: start_config from the recorded grant, never the manifest
    H->>R: spawn through papote-process
    H->>R: first stdin line = the start configuration
    end

    rect rgba(200, 110, 200, 0.12)
    Note over R,W: 3. Runner start
    R->>R: refuse a granted folder reached through a link inside a read-write grant
    R->>R: prepare: open each granted folder, record its identity, canonicalise
    Note over R: overlap with app data and compiled root, a failed check ends the runner here
    R->>R: build the WASI context once, verify wasmtime's handles
    R->>R: load the compiled component from the cache
    R->>W: instantiate with the 256 MiB cap and the epoch deadline
    H->>R: initialize, then tools/list
    R->>W: rpc.handle(message)
    W-->>R: answer
    R-->>H: answer (one line)
    end

    rect rgba(240, 190, 90, 0.14)
    Note over P,W: 4. Calls
    H->>R: tools/call
    R->>W: rpc.handle(message)
    W-->>R: answer
    Note over R: same id, result xor error, at most MAX_LINE
    R-->>H: answer relayed
    W->>R: host.notify (status.changed, view.event)
    R-->>H: notification relayed (only a true notification)
    H-->>C: result
    C-->>P: the tool's answer
    end

    alt the call runs past its limit, or traps
        Note over R,W: the epoch deadline interrupts the guest
        R->>R: take the WASI context of the failed store
        R->>W: instantiate again, same pre-opened handles, no folder reopened by path
        R-->>H: error -32005 (timeout, or unavailable for a trap)
        P->>C: the next call, answered by the fresh instance (in-memory state gone)
    end
```

- **Two checks of one grant.** The host's `grant.allows` checks the backend kind, and the runner's `prepare` checks the folders as the disk shows them at the start. A refusal of either is the plugin's error, shown on its state. When a check fails at the runner's start, the runner exits and the host shows its stderr as the plugin's error.
- **Reload during a compile** returns at once with `Ok`; the start goes on in the background when the compile ends ([[Plugin sandbox#The compiled-code cache]]).

## The runner
`papote-plugin-runner` (`crates/papote-plugin-runner`) is a small binary built for each OS from one code base. It embeds **wasmtime** and runs one component.

- **One runner process per plugin per workspace**, started on demand by the core through `papote-process` ([[Plugin runtime]]). Restart and `plugin.restart` act on the runner; stopping it ends the component and every program it started. A plugin that is idle with no program running is stopped with its runner, unless `backend.keepAlive`.
- **Where the binary lives:** beside the server's executable, as `papote-server` does, so an update replaces both together. When it is missing, starting the plugin fails with an error that names the path looked at.
- **It is given the plugin's effective grant at start.** The core computes it (`papote-core::plugin::sandbox::start_config`, a `StartConfig`) from the **recorded grant** (`PluginGrant.permissions` in SQLite), never from the manifest on disk, so an edited manifest changes nothing ([[Plugin sandbox#The grant pins the backend]]). A malformed recorded grant fails the computation. It holds:
  - the plugin, the workspace slug, the component's path and the compiled-code cache folder;
  - the `files.*` roots, resolved to absolute paths ([[Plugin sandbox#The workspace folder and the data folders]]) and given fixed names ([[Plugin sandbox#Names inside the component]]);
  - the programs: each granted name with the path recorded in the grant ([[Plugin sandbox#Grants and recorded paths]]);
  - the network allowlist and the secrets the plugin declared;
  - the memory cap and the limits ([[Plugin sandbox#Limits]]);
  - the address of the core proxy and the plugin's **proxy credential**, issued per plugin start ([[Plugin sandbox#The proxy and its credential]]).
- **The configuration is the first line on stdin.** The runner reads it once, before any JSON-RPC message, so it never appears in a file or in a process list (a command line is visible to other users; the proxy credential must not be).
- **It is the broker.** The core does not sit between the component and the disk or the network; the runner does, and the core is told: a notification `activity` (`papote-core::plugin::activity`) with interface, target, outcome, bytes and a reason. The runner does not say which plugin or workspace: the host fills them in from the process, so a component cannot send its own `activity`. The core logs it and passes it to the event sink's `plugin_activity`.
- **It is trusted.** A bug in wasmtime or in the runner would break the wall ([[Threat model]]).

### Activity in the core
`papote-core::plugin::activity_log`: the plugin host's event sink is an `ActivitySink` that hands every `activity` to an `ActivityLog`, which numbers and dates it and publishes it on the topic `workspace/<slug>/activity`; the core proxy's reports go to the same log.

- **Stored in SQLite.** Recording numbers the entry, keeps it in the in-memory window (the newest **1000** per workspace, the topic's snapshot, seeded from SQLite at start) and queues it; the server writes the queue in batches every 500 ms, so the runner's reports never wait on the disk. Numbering continues across restarts.
- **Retention** is a workspace setting: `activityKeepDays` (default 30) and `activityMaxEntries` (default 10,000), on Settings › This workspace. Pruning takes the oldest, after each batch, at start, hourly and when the setting changes.
- Read with `sub` or `activity.list` ([[Backend design]]); shown in [[App shell and workspace]].

### Grant changes in Activity
`crates/papote-core/src/plugin/grant_log.rs`: the person can read when what a plugin may touch grew or shrank, next to what it reached.
- **Interface `grant`**, with two outcomes: `allowed` for an **Always allow** (the core's command tool included, as plugin `papote`) and `revoked` for a `plugin.revoke`.
- **One entry per entry changed.** `target` is the entry (a folder, host, program, secret id or host capability); `reason` is the grant field it was in (`files.read`, `files.write`, `files.cache`, `programs.always`, `programs.detect`, `network`, `embed`, `secrets`, `host`); `access` is set for a file root.
- Not counted in usage ([[Plugin sandbox#Usage counts]]) and never raise a card. The kind is in the row's JSON body, so there is no migration.

## The workspace folder and the data folders
Three path variables of a grant resolve per workspace:

| Variable | Resolves to |
|---|---|
| `${workspace}` | The workspace's **folder**, an absolute path that is **optional**: set in **Settings › This workspace › Folder**. |
| `${data}` | `<app data>/plugin-data/<workspace>/<plugin id>/` |
| `${cache}` | `<app data>/plugin-cache/<workspace>/<plugin id>/` |

- **A workspace without a folder.** A `wasm` plugin whose grant names `${workspace}` does **not start** there; the failure says to set the workspace's folder. The add card and the plugin list warn before that (`noFolder`, [[Plugin sandbox#What the person sees before the start: unusableHere]]), and when the folder is set or cleared the host restarts the running plugins that use it and publishes their views again. A plugin whose grant never names it starts as usual.
- **Per workspace and plugin.** `${data}` and `${cache}` carry the workspace slug and the plugin id, so the same plugin in two workspaces has two folders and never shares state, and two plugins never share one. The runner pre-opens them as `/data` and `/cache`.
- The compiled-code cache is a different folder, `<app data>/compiled/<plugin id>/`, never pre-opened ([[Plugin sandbox#The compiled-code cache]]).

## Which file roots are allowed
Code: `papote-core::plugin::permissions` (`check_path`), `sandbox_roots.rs` and `sandbox.rs` (`overlap`), and again in the runner (`config.rs`). A `files.read`, `files.write` or `files.cache` entry is checked when the manifest is read (shape) and again when the start configuration is computed (place).

**The shape of a root.**
- It is a path variable (`${workspace}`, `${home}`, `${cache}`, `${data}`) alone or followed by `/` and folders, or a literal absolute root: `/…` or `<letter>:/…`. `//server` and `/\server` (UNC) are refused as a literal root.
- No segment contains `<` `>` `:` `"` `|` `?` `*` or a control character, and none is a Windows device name (`CON`, `PRN`, `AUX`, `NUL`, `COM1`…`COM9`, `LPT1`…`LPT9`), with or without an extension. `..` is refused.
- **There are no globs** in `files.*`: `${workspace}/**` is a refused root.
- **A variable root must stay inside its variable's folder**, compared folder by folder. The **base itself may be any absolute path**, a network share (UNC) included: it is the person's folder, not the plugin's text. A literal root is the plugin's text, so it is held to more: a plain drive (`C:`) or a leading `/`, never UNC or `\\?\`.

**A root that only one OS can use.** A literal `/…` root is valid in a manifest but **cannot be used on Windows**, and `C:/…` **cannot be used on macOS or Linux**. The plugin is not refused when added; **its start fails** with, for example, `the file root /opt/tool cannot be used on Windows` (`GrantError::NotOnThisOs`). A plugin that wants a folder on every OS uses a variable.

**Papote's app data is out of reach.** A grant, read or write, is **refused** when it contains, equals or lies inside `<app data>` (the server's `--data-dir`: the store, every plugin's `${data}` and `${cache}`, the compiled code, the undo copies), **except the plugin's own `${data}` and `${cache}` folders and what is below them**. A grant inside the compiled-code folder `<app data>/compiled`, or **containing it**, is refused too: its files are machine code the runner loads. Order of the checks, so the error names the case best: inside the compiled code, then the app data, then containing the compiled code.

- **`${home}` is refused when the app data is under the home**, which is the usual case on Windows (`%APPDATA%`). Plugins name narrower roots: `${home}/.cargo`, not `${home}`.
- **Why read-only is not an exception:** reading Papote's store or another plugin's folders is a leak too.
- **Two checks.** The core checks **lexically**, with no disk access (`GrantError::AppDataReachable` and `CacheReachable`). The runner checks again after **resolving links and letter case**, so a root that reaches the app data only through a link, or through another case on Windows, is refused at start.

**The check holds for the opened folders, across every instantiation.** The runner opens each granted folder once, checks that its resolved path still names the folder opened, and runs the check above on that path. It builds the WASI context once from those folders and checks that each handle wasmtime-wasi opened is the folder checked, by its identity (volume and file index on Windows, device and inode elsewhere). Every instance after a trap reuses that same context, with the same handles. **A granted folder is never opened again by its path**, so a folder swapped for a link after the start is not followed. wasmtime-wasi 36 takes a pre-open only as a path (`preopened_dir`), which is why the runner checks wasmtime's handles after the fact (`papote-plugin-runner/src/preopen.rs`). The same "is A inside B" rule (folder by folder, ignoring letter case on Windows) serves the core's check, `unusableHere` and the runner's check, so the add card and the start agree.

**Nested roots.** A root inside another root **written under the same variable**, or both literal, whose access is not larger is not pre-opened again: the plugin reaches it through its parent (`${home}/.tool/cfg` under a read-write `${home}/.tool` is `/roots/.tool/cfg`). A root nested across variables keeps its own name. A read-write root inside a read-only one stays a pre-open of its own, since it adds access.

**A granted folder reached through a link inside a read-write grant fails the start.** When a granted folder lies inside a read-write one (`${workspace}` inside a read-write `${home}/projects`), the plugin can rename the inner folder and, on Unix, leave a link in its place; at the next start (idle stop, **Reload**, a restart) the runner would open the link's target, and the identity checks, which compare a folder opened with itself, would pass. So before any folder is opened, the runner reads every level of every granted folder's path without following links; a level that is a link (on Windows any reparse point, junctions included) whose parent lies, once resolved, inside a read-write granted folder stops the start with a message naming both grants (`papote-plugin-runner/src/nested_links.rs`, called from `config.rs` `prepare` after the folders are checked or created). A link above every read-write grant is the person's own and is followed as before.

**A granted folder whose identity cannot be checked fails the start.** On a file system whose file index is 0 (FAT, exFAT, some network shares) a swapped folder would pass the identity checks unseen, so the runner refuses it (`preopen.rs`, `checkable`) with a message naming the folder and its guest name: grant a folder on a local NTFS or ReFS drive instead.

**A missing granted folder fails the start** with a message that names the folder and its guest name (`the folder granted as … does not exist or is not a folder`). The runner does not create a granted folder: starting with less than the grant would hide it. Two exceptions are created: the plugin's own `/data` and `/cache`, and a **read-write root below `${workspace}`** (`/workspace/…`, such as `${workspace}/.papote/dashboard`; `crates/papote-plugin-runner/src/workspace_folders.rs`). That one is made level by level from the workspace folder, which must already exist (the workspace folder itself is never created); a link or junction at any level, a `..` or a host path that does not match the guest name stops the start instead of being followed; a read-only grant, a `${home}` root and an absolute root are never created. Once every granted folder is there, the link check above runs before any is opened.

### What the person sees before the start: unusableHere
The roots a plugin would fail to start with on this machine are computed by the core (`HostPlace::unusable_roots`, from the OS, the app data folder and the home that the server passes through the plugin host's `place`) as `UnusableRoot { root, reason }`, each root once, in manifest order. `reason`:

| Reason | A `files.*` root that… |
|---|---|
| `os` | only another OS can use |
| `appData` | reaches the app data |
| `noHome` | is `${home}` or `${home}/…` on a machine known to have no home folder (`HostPlace.home` is `HostHome { Unknown, Missing, At }`; unknown is not judged) |
| `noFolder` | is `${workspace}` or `${workspace}/…` in a workspace with no folder |

When several hold, the first wins, in that order. Only a `wasm` backend is judged: an added plugin on the kind its grant recorded (not the manifest's current one); a plugin whose manifest has no backend is not judged. `${data}` and `${cache}` are never flagged. A workspace folder that contains the app data is refused only at start.

The field `unusableHere: UnusableRoot[]` is on `AddPluginData` (frozen when the card is proposed), `PlannedPlugin` (the add plan) and `PluginView`. On `PluginDetails` it is **never `noFolder`**, since `plugin.details` takes no workspace; the store page therefore uses the workspace's `PluginView` for any plugin the topic lists, and falls back to the details only when there is no view. When a folder is set or cleared the host publishes `set ["plugins", <id>]` again on `workspace/<slug>/plugins` for the wasm plugins that name `${workspace}`, so the plugin list follows. The add card, the confirmation, the store page and the plugin list show it; for `noHome` the shell says "Can't be used: this machine has no home folder".

## The grant pins the backend
Code: `papote-core::plugin::added` (`PluginGrant::allows`) and `papote-plugin-host/src/start.rs`. The start configuration comes from the recorded grant, so the grant also records which kind of backend the person agreed to.

- `PluginGrant.backend` (`BackendKind`, required) is the kind the manifest had when the plugin was added. `componentSha256` is the SHA-256 of the component, for a `wasm` plugin only; **adding a `wasm` plugin whose component cannot be read is refused**.
- `PluginGrant.power` records whether the manifest had `power` ([[Plugin sandbox#Power plugins]]).
- **At start,** a manifest whose kind differs from the recorded one is refused with "add it again" (remove it from the workspace and add it: the person grants the new kind), and a `wasm` grant without a hash is refused. A native start under a grant without `power` is refused the same way (`BackendChanged::NotPower`). So an edited `plugin.json` cannot turn a sandboxed plugin into a native one.
- **A changed component hash is an update, not a refusal:** the plugin starts under the same grant, and the host logs both hashes. The grant is about what the plugin may reach, and an updated component of the same plugin is expected; the log keeps the change visible.
- A plugin added without a backend is recorded as `wasm` with no hash, so a `wasm` backend it gains later does not start under that grant.
- No grant is read in an older shape: store migration 8 removed every plugin added to a workspace, and no plugin is seeded. The plugins' `${data}` and `${cache}` folders stay on disk.

## Host interfaces
The component sees WebAssembly System Interface (WASI) interfaces of the component model, version 0.2, and Papote's own interfaces in the `plugin` world of `crates/papote-plugin-runner/wit/plugin.wit` (`papote:plugin@0.1.0`). Anything not listed is not there.

| Import | Holds |
|---|---|
| `host` | `notify`, the push to the core ([[Plugin sandbox#The protocol inside the component]]) |
| `timers` | `set`, `clear`: the plugin's own clock ([[Plugin sandbox#The protocol inside the component]]) |
| `process` | granted programs |
| `secrets` | `read` |
| `settings` | `get`: the plugin's resolved settings as JSON text, relayed as the request `settings.get`; not an Activity entry ([[Plugin manifest]]) |
| `slots` | `call` and `contributions`, only for the plugin's own slots ([[Plugin runtime]]) |
| `claude` | `status`: what the core's Claude Code provider knows, read-only, no credential |
| `browser` | `request`: the core's `browser.*` requests, answered only for a plugin granted `permissions.host: ["browser"]`; the page acted on is the caller's, never named by the plugin |
| `terminal` | `request`: the core's `terminal.*` requests (`list_profiles`, `list_sessions`, `create`, `close`, `write`, `read`, `resize`, `share`, `hold`, `release`), answered only for a plugin granted `permissions.host: ["terminal"]`, checked by the host at each request; the sessions live in the core, and whose request it is (an agent's conversation, or the person's view with `terminal.person`) is never the plugin's to say ([[Terminal plugin#The runner's relay]]) |
| `trash` | the system trash |

The component exports `rpc`. Besides these, the runner links the WASI interfaces below.

### `wasi:filesystem`
| | |
|---|---|
| Serves | Files and folders. |
| From the grant | The **pre-opened directories are exactly**: the `files.read` roots (read-only); the `files.write` roots, the `files.cache` roots and `${data}` (read-write). Which roots are allowed: [[Plugin sandbox#Which file roots are allowed]]. |
| Refuses | Everything else. A path outside a pre-open does not exist for the component, so there is no path check of the plugin's own to get wrong; the pre-open mechanism (cap-std inside wasmtime-wasi) refuses `..` out, drive letters, `C:x`, `\\?\`, UNC paths, the device names `NUL`, `CON`, `aux`, and **every junction**, even one that points inside the root. |
| Applies | A new file grant takes effect **when the plugin next starts**, because pre-opens are fixed when the component is instantiated. The card says so and offers **Reload**. |

**The wrapped host.** Stock wasmtime-wasi does not show the runner a refused open, so the runner links its own `wasi:filesystem/types` and `preopens` in place of the stock ones (`crates/papote-plugin-runner/src/{files,files_descriptor,file_report}.rs`, linker shadowing). **Every call is handed unchanged to wasmtime-wasi's host**, so the pre-opens and cap-std's refusals hold. Around it the runner maps each descriptor to the host path it stands for and reports `activity` with `interface: "filesystem"`, `target` the **host path**, `access` `read` or `write`:
- **reported when allowed and when refused:** an open (`write` when it creates, truncates, or asks for write or directory mutation; `read` otherwise), and making, removing, renaming (both names) or linking an entry (`write`);
- **reported only when refused:** a stat, a readlink, a metadata hash, a change of times by path;
- **a refusal** is a call that fails with `not-permitted`, with `reason` "<name> is granted read-only" for a write in a read-only root, else "outside the folders granted to the plugin". Other failures (a missing file) are not reported. A path under **no** pre-open name (`/home/x`, a host path) never reaches the host, because the component's libc refuses it itself, so it is not reported.
- **Folding, not one line per open:** per window of **2 s**, the first **8** distinct uses of each outcome (allowed, refused) go out at once, one line each; every further use of the window, repeats included, is counted per granted folder, access and outcome, and sent when the window closes as one line whose `target` is the folder's host path and `count` the number of uses (`Activity.count`, 1 otherwise). A refusal is never held behind allowed opens. The window closes on a timer and when the runner ends.

#### Names inside the component
A pre-open has a fixed name inside the component, and host paths stay out of the plugin. The plugin sees and writes only these names; the runner maps them back to host paths to display them on the card and to report `activity`. Fixed names make a plugin the same on every OS and in every workspace, and keep the person's folder layout and user name out of the plugin.

| Root | Name in the component | Access |
|---|---|---|
| The workspace folder | `/workspace` | as granted (`files.read` or `files.write`) |
| `${cache}` and a `files.cache` root written under it | `/cache`, and `/cache/<rest>` for a root below it | read-write |
| `${data}` | `/data` | read-write |
| Another granted root under `${workspace}`, `${cache}` or `${data}` (a `files.cache` entry written under `${workspace}` is `/workspace/…`, not `/cache`) | The variable's name plus the rest of the path: `${workspace}/.git` → `/workspace/.git`, `${cache}/git` → `/cache/git` | as granted |
| A root under `${home}` or elsewhere | `/roots/<name>`; `${home}` → `/roots/home`, `${home}/.cargo` → `/roots/.cargo`, a drive root `D:/` → `/roots/d` (the letter, lowercase, no colon); a clash gets `-2`, `-3` | as granted |

- A nested root that adds no access over its parent is reached through its parent's name ([[Plugin sandbox#Which file roots are allowed]]).
- `<name>` for `/roots/` comes **from the grant's text, not the host path**, so the person's user name never shows.
- `PAPOTE_WORKSPACE` is the workspace slug.
- A missing `/data` or `/cache` folder is created at start, and so is a missing read-write folder under `${workspace}`; any other missing granted folder fails the start.

#### Measured on Windows
Reached: files and folders under the root with `/` or `\`, any case, `sub/../x` that stays inside, `x::$DATA` and alternate data streams in a read-write root, and **a hard link to a file outside the root** (its content is readable; an accepted risk, [[Threat model]]). Refused (`not-permitted`): the escapes above, writes in a read-only root, symlinks created from the component. On Windows a pre-opened folder, and every folder above it, cannot be renamed or deleted while the runner holds it: wasmtime-wasi opens it without `FILE_SHARE_DELETE` (`papote-plugin-runner/tests/preopen.rs`). **On Unix a component can create symbolic links** in a read-write root, with a relative target (`../../..`; `symlink_at` refuses only absolute targets). Links are resolved within the pre-open they are in, and the runner never reopens a pre-open by its path, so within one runner's life such a link reaches nothing outside the grant. Across starts, a link left in place of a granted folder nested inside a read-write grant would be followed when the runner opens its folders by path; that start fails instead, naming both grants (`papote-plugin-runner/src/nested_links.rs`; on Windows any reparse point counts as a link).

### `wasi:http` (outgoing handler)
| | |
|---|---|
| Serves | HTTP and HTTPS requests. The host does DNS and TLS. |
| From the grant | `permissions.network`: `https://host` allows `host:443`; `http://host` allows `host:80` ([[Plugin runtime]]). |
| Checks | The `host:port` of the request against the grant; **every redirect again**; the host connects **to the address it checked**, so a name cannot change between check and connection. |
| Refuses | A host not granted. A granted name that **resolves to a loopback, link-local or private address**, unless the grant names that address or `localhost`. |
| Secrets | A header value written `secret:<plugin id>/<secret id>` is **resolved by the host**: the plugin never sees the value. A reference to an undeclared secret, or to another plugin's, is refused. |
| Applies | At once: a new network grant needs no restart. |

The runner's own send handler (`crates/papote-plugin-runner/src/network.rs`) checks **every hop** against the allowlist, resolves `secret:` headers, does TLS with `webpki-roots` and counts bytes. The stock handler of wasmtime-wasi-http would connect to `127.0.0.1` for a granted name that resolved there, which is why the private-address rule and the connection to the checked address need the runner's own handler. After the grant check it connects with `papote_proxy::dial(&entry.host, &host, port)`, which resolves the name once, applies the rule and connects to the address it checked. A dial refusal (`DialError::Internal`) is an `internal-error` with the text "refused by the Papote sandbox: …" (so the plugin gets a readable message and not a generic host error), a not-found name `DestinationNotFound`, other failures `ConnectionRefused`, a timeout `ConnectionTimeout`. A refusal is reported as `activity`. Tests: `network_tests.rs` (a granted name resolving inside, `papote-test.localhost`, needs a resolver that follows RFC 6761, is refused and its text says "loopback"). `wasi:http` is linked for every component.

### `wasi:sockets`
| | |
|---|---|
| Serves | Plain TCP, for databases, SSH and the like. |
| From the grant | `tcp://host:port` entries of `permissions.network`. |
| Checks and refuses | The same as `wasi:http`: the name is checked against the grant, resolved once, and the private-address rule applies. |

`sockets.rs`: a connect is allowed for a `tcp://` grant, **by resolution at connect time**. Name lookups are on **only when the grant has a `tcp://` entry**. There is no bind and no UDP. The component's own DNS lookups are not checked ([[Threat model]]).

### `papote:process`
Code: the `process` interface of `crates/papote-plugin-runner/wit/plugin.wit`, `process_host.rs`, `programs.rs`, `child.rs`.

| | |
|---|---|
| Serves | Running a **granted program by name**, writing to its stdin, reading its output as streams, and killing it. The component never gets a PID or a handle. |
| From the grant | `permissions.programs`, with the recorded paths. Rules and environment: [[Plugin sandbox#Programs]]. |
| Refuses | A name not granted (`not-granted`); no recorded path or nothing there (`program-missing`); a `cwd` outside a pre-open (`cwd-refused`); a refused `env` entry (`env-refused`); more than 8 runs at once for the plugin (`busy`). Each is reported as `activity`. |

| Item | Shape |
|---|---|
| `record request` | `program`, `args`, `cwd` (option, by its name in the component), `env` (list of name and value), `timeout-ms` (option) |
| `record exit-status` | `exit-code: option<s32>`, `timed-out`, `killed` |
| `spawn(request)` | `result<child, run-error>` |
| `run(request, stdin)` | `result<run-output, run-error>`: to completion, built on `spawn`, output capped at 4 MiB per stream |
| `resource child` | `write-stdin`, `close-stdin`, `read-stdout(max, wait-ms)`, `read-stderr`, `wait`, `status`, `kill` |

- **Reading a stream:** an empty list means nothing yet within `wait-ms`; `none` means the stream ended; at most 1 MiB per read. A program that is not read can block on a full pipe.
- **Dropping a `child` kills its whole tree.** A trap or a timeout of the component drops its children, so it kills its programs.
- **Defaults:** 120 s timeout, at most 8 runs at once, working folder `/data`, a per-run home and temp under `${data}/.papote-runs/`, removed after the run ([[Plugin sandbox#Grants and recorded paths]]).
- **Arguments** substitute `${workspace}`, `${data}` and `${cache}`, not `${home}`.
- **Two `activity` reports per run:** started, and the end.

### `papote:secrets`
The `secrets` interface of the same world.

| | |
|---|---|
| Serves | `read { id }`: the value of one secret, for a plugin whose own code needs it (an in-process database driver, say). |
| From the grant | `permissions.secrets` ([[Secrets]]). |
| Refuses | An id the plugin did not declare. **Every read is logged**, never the value. |
| Note | The `secret:` reference in a header or an `env` value is the preferred path: the plugin never holds the value. |
| Where the runner gets a value | It sends the core the request `secret.read`, one per use; the host answers it from the **recorded grant** and its secret source (`papote-plugin-host/src/requests.rs`). The source is the real store ([[Secrets]]): a value set through `secrets.set` is read, an unset one is unset, and a **locked** store answers an error saying so (code -32001) and raises a `notice`. |

Besides `secret.read`, the host answers a plugin's requests `settings.get`, `slot.call` and `slot.list` (any plugin; the last two through the `slots` import) and `claude.status`; every other request is answered `-32601`.

### `papote:trash`
Delete goes to the **system trash**, with **Undo**, for the person and for an agent's delete ([[Files plugin]]). A component cannot reach the trash through `wasi:filesystem` (it only unlinks), so the runner does it. Code: `crates/papote-plugin-runner/src/trash.rs`, the WIT `interface trash`, the `Host` impl in `state.rs`. The runner's import is declared `async` (`plugin.rs`) and the move runs in `spawn_blocking`, since the OS trash blocks (COM on Windows); the OS move is done by the `trash` crate 5.4. **The host never deletes for good**: when the system trash fails the item stays and the error is answered.

| | |
|---|---|
| Serves | Moving a file or folder to the system trash, and restoring it from the host's own copy |
| From the grant | The path (a guest path, `/workspace/src/a.rs`) must be inside a **read-write** pre-open (`Broker::locate`, `Access::ReadWrite`). The pre-open's root itself is refused (`not-granted`), and so is a path with a **link on the way** (every folder between the root and the item must be a real folder). A link **at the end** is the item: it is trashed itself, never followed |
| Refuses | `not-granted`, `not-found`, `unsupported`, `exists`, `expired`, `failed` |

```wit
interface trash {
  variant trash-error { not-granted(string), not-found(string), unsupported(string),
                        exists(string), expired, failed(string) }
  trash:   func(path: string) -> result<option<string>, trash-error>;
  restore: func(token: string) -> result<_, trash-error>;
}
```

| Item | Shape |
|---|---|
| `trash(path)` | `result<option<string>, trash-error>`: an opaque **token** (32 hex characters), or **none** when no undo copy was kept (over the size cap, or not copyable) |
| `restore(token)` | `result<_, trash-error>`. `expired`: unknown or expired token (and a token is used once). `exists`: something is at the original place; **nothing is overwritten and the token is kept**, so a later restore works once the place is free. `not-granted` if a folder on the way became a link; `failed` if the move fails |

| Error | When |
|---|---|
| `not-granted` | Not in a read-write pre-open; the root itself; a link on the way |
| `not-found` | Nothing at the path (or a folder on the way is missing or is not a folder); an item gone while the call ran |
| `unsupported` | A UNC network share (checked before the call: Windows may delete there with no Recycle Bin, so the runner refuses with "this drive has no trash: nothing was deleted"), or a message of the `trash` crate that says no trash, unsupported or cannot be recycled |
| `exists`, `expired` | `restore` only, as above |
| `failed` | Anything else, with the OS message |

**Undo works on every OS: the runner keeps its own copy.**
- **Where:** `<app data>/undo/<workspace id>/<plugin id>/<token>/`, a folder no pre-open reaches (the runner's start refuses a root that contains or lies inside the app data).
- **What and how much:** before the move, an item of **at most 256 MiB** (`UNDO_MAX_BYTES`) made only of plain files and folders is copied. A link inside it, a special file or a copy that fails means **no copy**: the item is still trashed, and `trash` answers none. Over the cap the same; the plugin tells the person.
- **How long:** **10 minutes** (`UNDO_LIFE`). Expired copies are swept on each `trash` and `restore` call (no timer). Both limits are constants.
- **Tokens are in memory** for the runner's run. At the runner's start the plugin's whole undo folder is removed (`Undo::clear_leftovers`), since the tokens of the previous run are gone.
- **Restore** moves the copy back (a rename, or across volumes a copy then a removal), makes a missing parent folder, then removes the token's folder. Because the copy is the runner's own, **the item also stays in the OS trash**, which the person may empty.
- **Failed trash:** the copy made for it is removed and the item stays where it was.
- **Activity:** each call is reported as a `filesystem` entry with **write** access: allowed (reason `trash` or `restore`), refused for `not-granted`, `exists` and `expired`, failed for the rest (reason `trash: <message>` / `restore: <message>`). A refusal for a path outside a read-write pre-open is also reported as not granted. A folder is trashed whole; its unsaved buffers are the editor's concern.

### What else a component sees
Clocks and random numbers are given. Standard error goes to the runner, which keeps it as the core keeps a plugin's stderr ([[Plugin runtime]]). The environment holds only `PAPOTE_WORKSPACE` and `PAPOTE_PLUGIN`. There is nothing else: no ambient file, network or process reach.

**WASI components are single-threaded.** A plugin cannot start threads; authors use asynchronous code.

## The protocol inside the component
Code: `crates/papote-plugin-runner/wit/plugin.wit`, package `papote:plugin@0.1.0`. The component **exports one function**, `rpc.handle(message: string) -> option<string>`, that takes a JSON-RPC message and returns one (`none` for a notification), and **imports** `host.notify(message: string)` to send a notification to the core. The runner relays both to the stdio channel. Every message of [[Plugin runtime]] keeps its shape: MCP for tools, handler calls, `status.changed`, `view.event`, `notifications/cancelled`. A typed WIT interface for tools and handlers was not used: it would put a second description of MCP beside MCP, and the SDK already speaks JSON-RPC ([[Plugin SDK]]).

**The component's answers are checked.** The answer to a request must be a JSON object with the request's `id`, no `method`, and exactly one of `result` and `error`; it is re-sent on one line. Anything else (no answer, not JSON, not an object, another id, a request instead of an answer, both or neither of result and error) is answered `-32005` with reason `protocol`, and **the component is kept**. Why: the core settles requests by `id`, so an answer carrying another request's id would settle that request with forged data, and a line that is not JSON makes the core drop the plugin. An answer to a notification is dropped (and logged). The runner accepts only true notifications from `host.notify`, and sends the component's standard output to its standard error, so a stray `console.log` cannot corrupt the channel. **A line may hold at most 4 MiB** (`MAX_LINE` in `papote_core::plugin::mcp`, one constant for the host and the runner): an answer over it is answered `-32005` with reason `protocol` and the component is kept, and a notification over it is dropped and logged.

**Timers.** The import `papote:plugin/timers` (`set(id, every-ms)`, `clear(id)`) has the runner hand the component the notification `papote/timer` `{ id }` through `rpc.handle` on the plugin's own clock, between the core's messages, so it can push without being called. An id is a letter then letters, digits, `_` or `.` (at most 64); a period is at least 50 ms; at most 16 timers. A tick due while the component is busy comes once it is free, the missed ones skipped. Timers end when the component is started again and with the runner ([[Plugin runtime]]).

## Limits
The memory cap and the timeouts are in `papote-core::plugin::sandbox` (`MEMORY_BYTES`, `TOOL_CALL_MS`, `HANDLER_CALL_MS`).

| Limit | Value | Why |
|---|---|---|
| Memory per component | 256 MiB | A leak or a bomb ends the call, not the machine. |
| Tool call | 120 s | The plugin host's timeout ([[Plugin runtime]]). |
| One line of the channel | 4 MiB | `MAX_LINE`, shared by host and runner. |
| Compile | 10 minutes | Stopped and counted as failed. |
| Handler call | 15 s | The plugin host's timeout. |
| Concurrent program runs | 8 per plugin per workspace | Bounds a fork-happy plugin. |
| Output of a program | 4 MiB per stream for `run`; 1 MiB per `read-stdout`; whole tree killed on timeout | Caps and tree kill come from `papote-process`. |
| Program timeout | 120 s by default, per request `timeout-ms` | A program that never ends is killed with its tree. |

**Timeouts are enforced by wasmtime's epoch interruption**, so a loop inside the component ends the call and **the runner stays up**; the next call works. A call that waits on the host (a program, the network) keeps the core's own timeout.

### Timeouts, memory and state
- **Timeout.** A loop with a 2 s limit ended at 2.036 s. The runner answered `-32005` (`timeout`) and instantiated the component again in 2.7 ms.
- **State is lost.** A component that trapped cannot be re-entered, so a timeout or a trap restarts it **with its in-memory state gone**. A plugin keeps anything that matters in `${data}`, not in memory ([[Plugin SDK]]).
- **Memory.** At about 240 MiB the plugin gets a **catchable out-of-memory error**: no trap, and its state survives (tested end to end in the runner). WebAssembly linear memory never shrinks, so the memory stays taken until the component restarts.
- **Calls are serialised per plugin.** The runner handles one call at a time per plugin, so a long tool call (up to 120 s) blocks handler calls (15 s timeout) and `notifications/cancelled` until it ends.

## Refusals and the card
A refusal is a normal result for the component (an error value the plugin can read), not a crash.

1. The host refuses a file open, a program, a network host or a secret.
2. The runner reports it with `activity`; it marks a refusal a grant would cure (`notGranted`) and one made while it served a `tools/call` (`inToolCall`).
3. The core raises a `permission-refused` card ([[Core tools and cards]]) with `resource` `file`, `program`, `network` or `secret`; a refusal outside any turn is shown as a `notice` notification instead.
4. The person chooses **Allow once**, **Always allow** or **Keep refused**. **Always allow** adds to the plugin's recorded grant in this workspace.

Network, program and secret grants apply at once. A file grant applies at the plugin's next start, so a file card offers no **Allow once**, and after **Always allow** offers **Reload**. A card is raised once per plugin, resource and target in a turn.

**`grant.update`.** A running runner takes the core's `grant.update` notification `{ network, programs, secrets }` (`papote-core::plugin::live_grant::LiveGrant`), read by its stdin router even while the component is inside a call and never relayed to the component, and replaces its three lists with it. The host sends one when a recorded grant changes (**Always allow**) and when what **Allow once** lends changes (`PluginHost::set_allowed_once`), and its answers to `secret.read` follow. Files are never in it. The programs a runner already started keep their proxy credential, scoped to the network of the runner's start.

**Taking an entry back.** The plugin's settings page, `/settings/plugins/<id>?ws=<ws>`, lists the recorded grant under **What it may touch** (anchor `#plugin-grants`), each entry with a **Revoke** confirmed in a dialog, which calls `plugin.revoke`. The refusal card links there. A running plugin loses network, programs and secrets at once (`grant.update`); a revoked file root restarts the plugin at once if it is starting or running. The next need of a revoked entry is refused like any never granted, and the card offers it again. An **Allow once** loan lasts until its turn ends, and programs already started keep their proxy network until the next start. A revoke is recorded in Activity ([[Plugin sandbox#Grant changes in Activity]]).

## Programs
Plugins run programs: git, cargo, pnpm, a scanner, a browser. A program is not a component, so the runner's wall does not cover it. **There is no OS wall around a program, on any OS**: the runner runs it **as the person**, the same on Windows, Linux and macOS, through the broker's checks, and says so. A wall around real programs did not hold up on Windows (the AppContainer prototype: git cannot open `NUL`, cargo and rust-analyzer fail below Rust 1.89, Node children with piped stdio hang), and a wall that exists on one OS only is not a design.

### Grants and recorded paths
- `program` is a **granted name**: a `permissions.programs.always` entry, or a `programs.detect` entry granted in this workspace ([[Plugin runtime]]). A plugin never names a binary.
- At add time each name is **resolved on `PATH`**, its **version checked** by running `<program> --version` ([[Plugin sandbox#Detect again and the --version check]]), and the **path recorded in the grant**: `PluginGrant.programPaths`, a map from name to path, filled for the `always` and the `detect` names, at add, at **Detect again** and at **Always allow** of a program. A changed `PATH` changes nothing afterwards. The start configuration takes each program's path from the grant; the core computes nothing from `PATH` at start.
- `cwd` must lie in a granted root.
- `args` are passed **verbatim**. They are never interpreted; path variables are replaced as plain text. (Arguments are visible to other users in process lists: a secret never goes there.)
- The broker runs a granted program from its recorded path with `cwd` inside a pre-open.
- **Run folders.** Each run folder is named `<pid>-<n>` after the process that made it (`papote-process::run_folders`). When a runner starts (after its start configuration is checked), it removes, in the background, the folders under its plugin's `${data}/.papote-runs/` whose owner process is gone (a runner that crashed). It spares the folders of its own process and of any process still running, and anything not named `<pid>-<n>` or not a plain folder. A folder it cannot remove (a file still locked on Windows) is logged on stderr and left for the next start. The server does the same, when it starts, for the core command tool's folders under `<app data>/.papote-runs/papote/`.
- Timeout: 120 s by default, no upper bound beyond the plugin's own life. A run dies with its runner; a running program keeps its plugin from being stopped idle.
- On Windows the run is in a Job object, elsewhere in a process group; stopping kills the whole tree.
- The core knows **nothing of git, docker or any tool**: only that the name was granted and where it was found.

### The clean environment
The environment is **built, never inherited**: `Spec::env_clear()` in `papote-process` starts a program from an empty environment, and `run_with_input()` runs one with a given standard input. The core's own variables are never passed.

| Variable | Value |
|---|---|
| `PATH` | Only the folders of the granted programs. |
| `HOME`, `USERPROFILE` | A folder under `${data}/.papote-runs/`, per run, removed after. |
| `TEMP`, `TMP`, `TMPDIR` | A folder under `${data}/.papote-runs/`, per run, removed after. |
| `SystemRoot` | Passed on Windows (programs need it). |
| `HTTPS_PROXY`, `HTTP_PROXY`, `ALL_PROXY` | The core proxy, **with the plugin's credential** (one per plugin start). |
| Values of the call's `env` | A literal value is accepted, except for a denylisted name (below). An absolute path must be a folder inside a read-write pre-open, by its name in the component (`CARGO_HOME=/cache/cargo`). A value `secret:…` is resolved by the host and refused unless the plugin declared the secret. |
| Anything else | Absent. |

**The denylist** (names compared without regard to case): `PATH`, `HOME`, `USERPROFILE`, `TEMP`, `TMP`, `TMPDIR`, `SystemRoot`, the proxy variables (`HTTPS_PROXY`, `HTTP_PROXY`, `ALL_PROXY`, `NO_PROXY`, `FTP_PROXY`, `SOCKS_PROXY`, `SOCKS5_PROXY`), `PATHEXT`, `windir`, `SystemDrive`, `ComSpec`, `HOMEDRIVE`, `HOMEPATH`, and any name starting `LD_`, `DYLD_` or `PAPOTE_`. Plain literal values are allowed (a tool's own switches, `GIT_TERMINAL_PROMPT=0`); only names that would change where the program looks, what it trusts or how it reaches the network are refused, and folder values are still checked against the read-write pre-opens. The code is `papote-core::plugin::program_env`.

### The proxy and its credential
The crate `papote-proxy` serves **programs**, and the proxy variables of the **native backends** of power plugins. Plugin code does not use it: the runner's host checks every connection itself.

- **One loopback port speaks two protocols:** HTTP (`CONNECT`, and plain requests, one per connection) and SOCKS5 with username and password.
- **The credential is issued per plugin start.** It is withdrawn when the plugin exits, restarts, fails to start or is removed. Without it another local process cannot use the proxy; with it the proxy knows **which plugin's allowlist applies**.
- **A missing or wrong credential gets 407, a host outside the grant 403.** Credentials are compared in constant time.
- **What each protocol matches:** HTTP only `https://` and `http://` grants (`https://host` covers `CONNECT host:443`); SOCKS5 only `tcp://` grants.
- **`dial.rs` resolves the name once**, applies the private-address rule, and connects to the address it checked.
- **A native backend** (power plugins only) gets `HTTPS_PROXY`, `HTTP_PROXY` and `ALL_PROXY` (lowercase too outside Windows) with its own credential scoped to `permissions.network`, and loses any inherited `NO_PROXY`. They are advisory: it has no other broker.
- **`HTTPS_PROXY` is advisory.** A program may ignore it and connect directly. This is an accepted risk ([[Threat model]]).
- The proxy's connections are reported to the Activity log and counted as usage ([[Plugin sandbox#Usage counts]]).

### Usage counts
Code: `crates/papote-core/src/plugin/usage.rs`, `activity_store.rs`, `crates/papote-server/src/activity_rpc.rs`; the shell side is `ui/settings/StoreUsage.tsx`.

- **What is counted:** totals over the workspace's Activity log, **per plugin and per workspace**, of **network requests, program runs, secret reads, file accesses and refusals**, with **bytes**. The core proxy's connections count as the plugin's, apart from its own `network`.
- **Window:** 24 hours, 7 days, or all the log retains.
- **The method:** `activity.usage { workspace, plugin?, window: "24h" | "7d" | "all" }` returns `{ window, plugins: PluginUsage[] }` (one per plugin with an entry in the window, sorted by id; `plugin` may be `papote` for the core's command tool). A `PluginUsage` has `network`, `proxy`, `programs`, `secrets`, `files`, `refusals` and `failures`, each `{ count, bytes }`, **summed in SQLite with `json_extract`** over the stored log.
- **Where it is shown:** on the plugin's **store page**, in a **Usage** section with tiles for each count and a link to Activity filtered to the plugin (`?rpane=activity&plugin=files`), and in Activity ([[App shell and workspace]]).

### Large permissions
Programs are flagged by name, from a known list, matched on the **file name without extension**, without regard to case. A plugin cannot understate them.

| Class | Names | The card says |
|---|---|---|
| Daemon and cluster clients | `docker`, `podman`, `nerdctl`, `kubectl`, `helm` | full control of the machine |
| Shells | `sh`, `bash`, `zsh`, `cmd`, `powershell`, `pwsh` | can run any code |
| Interpreters | `node`, `deno`, `bun`, `python`, `python3`, `ruby`, `perl`, `php` | can run any code |
| Remote access | `ssh`, `scp` | remote access |
| Elevation | `sudo`, `doas`, `runas` | elevation |

Every program, large or not, also shows **can run commands as you**.

`papote-core::plugin::large::classify_program` gives the class (`LargePermission`: `machine-control`, `any-code`, `remote-access`, `elevation`); `PlannedPlugin` (`plugin.addPlan`) and `AddPluginData` (the `add-plugin` card) carry `programFlags` (`{ name, large | null }` for every program of `programs.always` then `programs.detect`, each once) and `backend` (`wasm`, `native` or `null`), both computed from the manifest found, never from its words, ignored when a plan is compared, and empty in a card written before them.

### Detect again and the `--version` check
Code: `crates/papote-plugin-host/src/versions.rs`, `crates/papote-core/src/plugin/{program_check,missing_program}.rs`; the shell side is `ui/settings/StorePrograms.tsx`.
- **`plugin.detectPrograms { workspace, plugin }`** finds the plugin's declared programs again, updates `PluginGrant.programPaths` and returns `ProgramCheck[]` `{ name, requires?, path?, version?, state }`. `state` is `found`, `missing`, `too-old`, `too-new` or `unknown-version`.
- **Only `found` and `unknown-version` programs get a path recorded.** A program in the wrong version is **held back**: no path is recorded, and the plugin gets `program-missing` until a fitting version is installed and **Detect again** is pressed.
- **`PluginGrant.programChecks`** is stored in the grant's JSON, so there is no migration.
- **`--version`** runs for all programs **in parallel**, with a **5 s timeout**, through `papote-process`, **from the system's temporary folder**. The environment holds only `PATH` (the program's own folder) and `SystemRoot`. The **first `x.y[.z]`** of the output is the version.
- **When:** at add, at **Detect again**, and at **Always allow** of a program. A running runner gets the new paths through `grant.update`.
- **`plugin.addPlan`** runs the checks (`PlannedPlugin.programChecks`); **`plugin.details`** takes an optional `workspace` and then fills `programChecks`, beside `programFlags`.
- **The store page** has a "Programs in <workspace>" part with **Detect again**, and the missing-program toast and bell entry come from the `notice`'s `programMissing`.

### A missing program
A recorded program that is no longer there: the component gets a **`program-missing`** result, and the person a notification with **Detect again**. Papote **does not install programs**: the person does, then detects again.

The runner answers (`crates/papote-plugin-runner/src/programs.rs`) `program-missing: <name> is no longer at <path>: detect the programs again`, `<name> has no usable recorded path: detect the programs again` or `… was not found when the plugin was added: …`. The `notice` carries `programMissing { plugin, program, reason }`, **once per workspace, plugin, program and reason**; its action is **Detect again**. A plugin added before its `detect` programs were recorded must be added again, or **Detect again** pressed.

## The compiled-code cache
A compiled component is cached: compiling takes about 1.25 s and the result is about 50 MiB, so the compiled code is cached and a start then takes milliseconds (8 ms from spawn to first answer, measured on Windows).

- **Not under `${data}`.** A plugin can write to `${data}` and could plant native code that the runner would then load. The cache lives in the app's data folder, **per plugin: `<app data>/compiled/<plugin id>/`**, never pre-opened.
- **Entries.** An entry is keyed by the **SHA-256 of the component** plus **wasmtime's compatibility hash**, **written then renamed** (a half-written file is never read), and an entry that cannot be used is **recompiled**.
- **Compile at add.** The runner has a compile-only mode, `papote-plugin-runner --compile <component> <cache>`: it writes the cache, loads nothing to run, and prints the SHA-256 of the bytes it compiled, which is the digest the host logs. The host (`papote-plugin-host/src/compile.rs`) runs it in the background when a `wasm` plugin is added and when the server loads the added plugins. There is **one compile per plugin, shared by all workspaces**, reused until the component file's path, size or modification time changes.
- **A start waits for a compile under way** before it takes the plugin's start lock, and its 20 s timeout counts **from the spawn**, so it does not cover a compile. **Reload during a compile returns at once** (`plugin.restart` answers `Ok`): the start goes on in the background once the compile ends, with the grant and folder as they are then, and a failure shows only on the plugin's state; outside a compile, Reload still returns the start's error. A compile failure is the plugin's start error and is tried again at the next start; a compile is stopped after 10 minutes.
- **Pruning.** When a new `.cwasm` is written, the plugin's other `.cwasm` files (an older component or an older runner) and its `.tmp*` files older than 5 minutes are removed, best effort.
- The core refuses a grant that lies inside the compiled-code folder or contains it, and the runner checks again after resolving links ([[Plugin sandbox#Which file roots are allowed]]).

## Power plugins
Some plugins ask for extended rights: no sandbox, any language, and code that **modifies the whole shell**. An ordinary plugin's backend is a wasm component in the sandbox, or it has none. A **power plugin** may have a **native backend** (any language, run as the person, without a sandbox) and/or shell code. The manifest flag is `power` ([[Plugin manifest]]).

- **The manifest reader is strict** (`check_backend` in `crates/papote-core/src/plugin/manifest.rs`): the default `kind` is `wasm`, `run` without `"kind": "native"` is refused, a `wasm` backend names its `component`, contradictory keys are refused, and a native backend is refused unless the manifest has `"power": true` ("a native backend runs as the person with no Papote sandbox, so only a power plugin may have one").
- **The native backend** is a program started from `backend.run` (`Inner::process` in `crates/papote-plugin-host/src/start.rs`), **as the person**, with **no broker**. It does its own IO, starts its own programs, and receives its declared secrets **at call time** ([[Secrets]]). The manifest's `permissions` are parsed and recorded as granted, not enforced, except that it is given the **advisory proxy variables** with a credential scoped to `permissions.network` ([[Plugin sandbox#The proxy and its credential]]). It finds its `run` program on `PATH` at spawn, not from a recorded path. It may ask the core `settings.get`, `slot.call` and `slot.list` ([[Plugin runtime#Slots that plugins offer]]); any other request (`secret.read`, `claude.status`, `browser.*`, `terminal.*`…) is answered `-32601` (`the core answers no "<method>"`, `native()` in `crates/papote-plugin-host/src/requests.rs`). The host draws that line; the core enforces nothing by backend kind.
- **Its environment.** An empty environment plus an allow-list (`crates/papote-plugin-host/src/native_env.rs`, `environment()` in `start.rs`: `env_clear()`, then Windows `SystemRoot`, `SystemDrive`, `windir`, `TEMP`, `TMP`, `PATH`, `PATHEXT` and `COMSPEC` (case-insensitive), or Unix `PATH`, `HOME`, `TMPDIR`, `LANG` and `LC_*`, plus **every `PAPOTE_*` variable by prefix**; then the host sets `PAPOTE_WORKSPACE`, `PAPOTE_PLUGIN` and, for a native backend, the proxy variables). `USERPROFILE`, `APPDATA` and `LOCALAPPDATA` are not kept; an inherited `NO_PROXY` is removed. The wasm runner process gets the same list.
- **The grant pins it.** The grant records `backend` and `power`; a manifest whose kind or `power` differs is refused with "add it again" ([[Plugin sandbox#The grant pins the backend]]). A native plugin whose stored grant has `power` false is refused until it is removed and added again.
- **Shell code.** A power plugin adds code that runs in the shell itself: an ES module imported into the shell's window, with a documented, versioned `papote` host API object. An ordinary view, by contrast, runs in a Web Worker drawn through [[Remote rendering]] and never sees the socket or its token. Like the native backend, shell code is not mediated by the runner.
- **The add card** shows "Power plugin: runs on your computer as you, with no Papote sandbox" (`shell/src/state/sandboxLines.ts`, `NoSandboxNote.tsx`); the card is the confirmation.
- Why it exists: the person's main case is a plugin they write for themself, so what they trust is their own code. The sandbox protects against plugins the person did not write. No shipped plugin is native.
- Accepted risk: [[Threat model]], [[Plugin isolation]].

## What the add card says
The card and the store page list what the plugin may touch ([[Plugin manifest]]). The sandbox adds these lines, drawn by `shell/src/ui/plugins/GrantList.tsx` and read by `shell/src/state/sandboxLines.ts`:

| Line | When |
|---|---|
| *Runs in the Papote sandbox. It can only reach what is listed.* | A `wasm` backend: under the list's head, in the muted tone. |
| **Can run commands as you** | Next to **each program**, on every OS (the pending tone); matched on the name without its version. |
| *Full control of the machine* / *can run any code* / *remote access* / *elevation* | A program of the large list (the warning tone); a flagged program takes a line of its own. |
| **Power plugin: runs on your computer as you, with no Papote sandbox** | The native backend of a power plugin. |
| The files, hosts and secrets it may reach | The recorded grant. |

They show wherever a plan is shown: the `add-plugin` card (the plugin and each of its `requires`), the Add confirmation of Settings › Marketplace and of a store page (`plugin.addPlan`). A plan or card without `backend` or `programFlags` gets none of these lines. The store page's **Permissions** section shows them too: `plugin.details` (`PluginDetails`) carries the same computed `programFlags` and `backend`, and `shell/src/ui/settings/StoreSections.tsx` draws them.

## Crates
| Crate | Holds |
|---|---|
| `papote-plugin-runner` | wasmtime, the relay, pre-opens, limits, the compiled-code cache and its compile-only mode; the broker: `network.rs` (`wasi:http` send handler), `sockets.rs`, `process_host.rs`, `programs.rs` and `child.rs` (`papote:process`), `core.rs` (requests to the core, `activity`), `files.rs`, `files_descriptor.rs` and `file_report.rs` (the wrapped `wasi:filesystem`), `trash.rs`. |
| `papote-core` | `plugin::sandbox::start_config`; `plugin::network` (allowlist matching), `program_env` (the denylist), `secrets` (`secret.read`), `activity` and `activity_log`, `large` (the large list), `refused`, `refused_desk` and `live_grant` (the `permission-refused` card and what a running runner is sent). |
| `papote-plugin-host` | Compiling at add (`compile.rs`), starting a `wasm` plugin as the runner, answering `secret.read` (`requests.rs`), filling in plugin and workspace on `activity`, the proxy credential per start, the `permission-refused` card and `grant.update`. |
| `papote-proxy` | The loopback proxy for programs and native backends: HTTP and SOCKS5 on one port, credentials, the allowlist, `dial.rs`. |
| `papote-process` | `Spec::env_clear()` and `run_with_input()`; process groups, Job objects, run folders. On Windows a `.bat` or `.cmd` program (any case, trailing dots and spaces ignored) is refused on the paths that build their own command line, ConPTY and extra pipes (`windows/block.rs` `is_batch_file`): `cmd.exe` would run what follows `&` or `\|` in its arguments ("BatBadBut"). Every other spawn, plugin programs included, goes through std's `Command`, which runs a batch file as `cmd.exe /c` with each argument quoted, `"` doubled and `%` not expanded, and refuses only an argument holding `\r` or `\n` (std 1.88, `library/std/src/sys/process/windows.rs:265-287` and `make_bat_command_line` in `sys/args/windows.rs`; test `a_batch_file_program_gets_its_arguments_as_text` in `crates/papote-plugin-runner/src/programs_spawn_tests.rs`). A run's output gets at most `OUTPUT_GRACE` (1 s) after the child's exit or kill; then the run returns what was read, with `Finished.cut` set (`run.rs`), so a process that left the tree cannot hold the pipes open for ever. |

The flow: [[Backend design]].

## Tests and versions
- **Tests** run against a Rust test component, `crates/papote-plugin-runner/test-plugin/`, built for `wasm32-wasip2` and committed as `tests/fixtures/test-plugin.wasm`; the wasm end-to-end tests live in `crates/papote-plugin-runner/tests/`. A freshness stamp (`tests/fixtures/test-plugin.sha256`, test `fixture_fresh.rs`, rewritten with `PAPOTE_WRITE_FIXTURE_STAMP=1`) catches a stale fixture; `*.wasm` and `*.cwasm` are marked binary in `.gitattributes`. The test of the `\\localhost\C$` share runs only with `PAPOTE_TEST_SHARES=1`, since probing a share can block for the SMB timeout. The runner's tests run on Windows only; the plugin-host tests that start a real native process need `node` on the PATH.
- **Versions.** wasmtime, wasmtime-wasi and wasmtime-wasi-http are pinned at **36.0.20** (an LTS release, minimum Rust 1.86; 38 is the last release on Rust 1.88, the workspace's toolchain). The component imports WASI **0.2.12** (`wasi:http` 0.2.10), which wasmtime 36 links by semver matching. The WIT package is `papote:plugin@0.1.0`; an import added to the world keeps the version, and a component built before it still links.
- **Measured on Windows:** the runner executable is 19 MiB; a runner idles at 27 MiB working set (122 MiB while compiling); instantiating takes 2.7–4 ms and a call 0.1–0.5 ms.
