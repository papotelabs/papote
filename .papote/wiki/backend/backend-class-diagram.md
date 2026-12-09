# Backend class diagram

The Rust workspace in `crates/`, drawn from the code: one section per crate, with the main types and how they connect. For whoever needs to know where a type lives and what it talks to. What each part does is in [[Backend design]]; the provider layers are in [[Providers]] and [[Agent protocol]]. Fields and methods are abridged.

## Hexagonal design

`papote-core` holds the domain and the agent loop (`Engine`) and does no IO. Everything it needs from outside is a trait defined in the core (a port), implemented by an outer crate (an adapter). Dependencies point inward: adapters depend on the core, never the reverse. The `PluginGateway`, also in the core, is a separate thing: the route from the server to plugins.

```mermaid
flowchart LR
    shell["SolidJS shell"]
    app["papote-app (Tauri)"]
    subgraph server["papote-server (composition root)"]
        rpc["JSON-RPC / WebSocket"]
        hub["Hub"]
        sys["SystemClock, UlidIds"]
    end
    subgraph core["papote-core (no IO)"]
        engine(["Engine"])
        store{{"Store"}}
        provider{{"Provider"}}
        pluginhost{{"PluginHost"}}
        sink{{"EventSink"}}
        clock{{"Clock"}}
        idgen{{"IdGen"}}
    end
    sqlite["papote-store-sqlite"]
    layered["papote-provider-anthropic<br/>LayeredProvider: Presentation, Network, Parsing"]
    claude["papote-provider-claude-code<br/>ClaudeCodeProvider: OutsideAgent, one claude -p per segment"]
    host["papote-plugin-host"]
    proxy["papote-proxy<br/>loopback HTTP + SOCKS5 proxy"]
    proc["papote-process"]

    shell -- "JSON-RPC over WebSocket" --> rpc
    app -. "starts" .-> server
    rpc --> engine
    engine --> store & provider & pluginhost & sink & clock & idgen
    store -.-> sqlite
    provider -.-> layered
    provider -.-> claude --> proc
    pluginhost -.-> host --> proc
    host --> proxy
    sink -.-> hub
    hub -- "patches" --> shell
    clock -.-> sys
    idgen -.-> sys
```

Solid arrows are calls, dotted arrows are "implemented by". `papote-server` is the composition root: it builds the adapters and hands them to the `Engine` as `Ports`.

**Testing.** The same `Engine` runs against the fakes of `papote-core`'s `fakes` feature (`MemoryStore`, `ScriptedProvider`, `FakeClock`, and the others), so the agent loop is tested without disk or network.

**Enforcement.** `papote-guards` has no code, only tests run by `cargo test --workspace`. They fail if `papote-core` gains an IO dependency, if a process is spawned outside `papote-process`, or if a Rust file exceeds 500 lines.

## Stereotypes

Each class carries one stereotype for its architectural role. They are the same in every diagram.

| Stereotype | Meaning | Classes |
|---|---|---|
| `<<port>>` | A trait defined by `papote-core` that the core calls and an outer crate implements. `Starter` and `Running` are ports local to `papote-app`. | `Store`, `Provider`, `EventStream`, `OutsideAgent`, `SegmentStream`, `PluginHost`, `EventSink`, `Clock`, `IdGen`; `Starter`, `Running` |
| `<<port layer>>` | One of the provider traits that `LayeredProvider` composes into a `Provider`. | `Presentation`, `Network`, `RawStream`, `Parsing`, `Parser` |
| `<<adapter>>` | An implementation of a port. Only a few are drawn with it; the others are in the table at the end. | `LayeredProvider`, `ClaudeCodeProvider` |
| `<<service>>` | Behaviour with no identity of its own: the agent loop and the plugin entry point. | `Engine`, `PluginGateway` |
| `<<aggregate>>` | A record with an id and a lifecycle that owns other records. | `Workspace`, `Conversation` |
| `<<entity>>` | A record with an id and a lifecycle, owned by an aggregate. | `Message`, `Turn`, `Card` |
| `<<value object>>` | An immutable value, bundle or closed set of variants with no identity. | `Block`, `CardBody`, `CardAnswer`, `ChangeSet`, `Ports`, `ProviderSet`, `EngineConfig`, `EngineError` |
| `<<event>>` | A message the core receives or emits. | `ProviderEvent` |

Classes without a stereotype are internal to their crate (helpers, wire types, process types).

## The crates

Sixteen crates. One line each:

| Crate | What it is |
|---|---|
| `papote-app` | Tauri window and supervisor of the server sidecar |
| `papote-server` | WebSocket and JSON-RPC endpoint, and the wiring of everything |
| `papote-core` | Rules, `Engine` and ports, no IO |
| `papote-store-sqlite` | `Store` over SQLite |
| `papote-provider-anthropic` | `Provider` over Anthropic's HTTP API and SSE |
| `papote-provider-claude-code` | `Provider` and `OutsideAgent` over the `claude` CLI |
| `papote-secret-store` | `SecretStore` over one encrypted file |
| `papote-mcp-client` | `McpClient` and `OAuthSignIn` over HTTP, for MCP links |
| `papote-plugin-host` | `PluginHost` over plugin processes |
| `papote-plugin-runner` | Binary that runs a wasm plugin in its sandbox |
| `papote-proxy` | Credentialed loopback proxy for plugin network access |
| `papote-process` | The only place processes are spawned |
| `papote-browser` | The browser engine behind the Browser plugin |
| `papote-artifacts` | Release repository and the `papote-publish` binary |
| `papote-plugin-sdk` | What a plugin backend links to speak the protocol |
| `papote-plugin-common` | What the language-server plugins share |
| `papote-guards` | Architecture tests, no code |

```mermaid
flowchart TD
    app["papote-app"]
    server["papote-server"]
    core["papote-core"]
    store["papote-store-sqlite"]
    anth["papote-provider-anthropic"]
    claude["papote-provider-claude-code"]
    secret["papote-secret-store"]
    host["papote-plugin-host"]
    proxy["papote-proxy"]
    runner["papote-plugin-runner"]
    proc["papote-process"]
    browser["papote-browser"]
    artifacts["papote-artifacts"]
    sdk["papote-plugin-sdk"]
    common["papote-plugin-common"]
    guards["papote-guards"]
    backends["plugin backends (plugins/*/backend)"]

    app --> core
    app --> proc
    app -. "starts the papote-server binary" .-> server
    server --> core
    server --> store
    server --> anth
    server --> claude
    server --> secret
    server --> host
    server --> proxy
    server --> proc
    server --> browser
    server --> artifacts
    store --> core
    anth --> core
    claude --> core
    claude --> proc
    secret --> core
    host --> core
    host --> proc
    host --> proxy
    host -. "starts the runner binary" .-> runner
    runner --> core
    runner --> proc
    runner --> proxy
    browser --> core
    browser --> proc
    proxy --> core
    artifacts --> core
    artifacts --> host
    common --> sdk
    backends -.-> sdk
    backends -.-> common
    guards -. "checks the workspace" .-> core
```

Dependencies are the `papote-*` entries under `[dependencies]` of each `Cargo.toml`. The dotted arrows are not Cargo dependencies: `papote-app` runs the `papote-server` executable beside its own as a sidecar, `papote-plugin-host` runs the `papote-plugin-runner` executable, `papote-guards` reads the sources, and plugin backends under `plugins/` build against the two plugin crates. Tests also use `papote-plugin-host` from `papote-plugin-runner` and `papote-server`.

The shape is a core with ports: `papote-core` defines the traits, the other crates implement them, and `papote-server` is the only place that plugs implementations into the `Engine`. See [[Backend design]].

## papote-core

The domain and the agent loop. No IO. Ids, time and randomness come in through ports (`IdGen`, `Clock`). `Engine` holds the `Ports` and an `EngineConfig`, and exposes the actions the server calls. Each step is persisted through `Store` as one `ChangeSet` and published through `EventSink`.

```mermaid
classDiagram
    direction LR
    class Engine {
        <<service>>
        -ports: Ports
        -config: EngineConfig
        -busy: Mutex~Busy~
        -gateway: PluginGateway
        +new(Ports, EngineConfig)
        +send(id, text) RunId
        +answer_card()
        +stop()
        +recover() usize
        +conversation_snapshot()
        +workspace_snapshot()
    }
    class Ports {
        <<value object>>
        +store: Arc~dyn Store~
        +providers: ProviderSet
        +plugins: Arc~dyn PluginHost~
        +clock: Arc~dyn Clock~
        +ids: Arc~dyn IdGen~
        +sink: Arc~dyn EventSink~
    }
    class EngineConfig {
        <<value object>>
        +system_prompt: String
        +max_tokens: u32
    }
    class EngineError {
        <<value object>>
        NotFound
        Invalid
        Conflict
        WorkspaceRunning
        Busy
        Store
        Provider
    }
    class Store {
        <<port>>
        +workspace(slug)
        +conversation(id)
        +messages(id)
        +cards(id)
        +turn(id)
        +turns_with_status(status)
        +commit(ChangeSet)
        +added_plugins(slug)
        +agent_defaults(slug)
    }
    class ChangeSet {
        <<value object>>
        +workspaces
        +conversations
        +messages
        +turns
        +cards
    }
    class Provider {
        <<port>>
        +name() str
        +price(model) ModelPrice
        +models() ModelOption[]
        +kind() ProviderKind
        +outside() OutsideAgent
        +stream(ModelRequest) EventStream
    }
    class ProviderSet {
        <<value object>>
        +current() Providers
        +replace(Providers)
        +get(id) Provider
    }
    class OutsideAgent {
        <<port>>
        +new_session_id() String
        +start(SegmentRequest) SegmentStream
    }
    class SegmentStream {
        <<port>>
        +next_event() SegmentEvent
    }
    class EventStream {
        <<port>>
        +next_event() ProviderEvent
    }
    class PluginHost {
        <<port>>
        +tools(ws)
        +call_tool(ws, plugin, tool, input)
        +call_handler()
        +restart()
        +set_added(ws, grants)
    }
    class PluginGateway {
        <<service>>
        -store: Arc~dyn Store~
        -host: Arc~dyn PluginHost~
        -clock: Arc~dyn Clock~
        +add() remove()
        +list() snapshot()
        +call()
        +restart()
    }
    class EventSink {
        <<port>>
        publish patches and events
    }
    class Clock { <<port>> }
    class IdGen { <<port>> }

    Engine *-- Ports
    Engine *-- EngineConfig
    Engine ..> EngineError : returns
    Ports o-- Store
    Ports o-- ProviderSet
    ProviderSet ..> Provider : holds
    Provider ..> OutsideAgent : outside()
    OutsideAgent ..> SegmentStream : creates
    Ports o-- PluginHost
    Ports o-- Clock
    Ports o-- IdGen
    Ports o-- EventSink
    Store ..> ChangeSet : commit
    Provider ..> EventStream : creates
    PluginGateway o-- Store
    PluginGateway o-- PluginHost
    PluginGateway o-- Clock
```

`Engine` has more state than drawn (a refusal desk, a secret source, optional command and notification ports). `ProviderSet` is a replaceable handle: Detect swaps the whole set without a restart, and a turn resolves its provider once when it starts. A provider whose `kind()` is `OutsideAgent` runs whole turns: the engine calls `outside()` and never `stream()`. The implementations of the ports are in [[Backend class diagram#Implementations of the ports]]. Also in the core, not drawn: the MCP links' ports (`link/ports.rs`, **built 2026-12-08**): `LinkStore`, `McpClient`, `OAuthSignIn` and, beside them, `LinkSecrets` and `LinkPlugins`, with the `LinkRegistry` that holds a turn's links ([[External MCP servers#Where it sits]]); the table at the end names their adapters. Also not drawn: `ProcessOwners` (`process_owners.rs`), the registry of who owns each process Papote started, with its `Registration` guards, written by the adapters that spawn and read by the plugin host ([[Backend design#Crates]]).

### Domain records

The records the `Store` keeps and the topics send. They are serde and ts-rs types, so the shell gets generated TypeScript twins.

```mermaid
classDiagram
    direction LR
    class Workspace {
        <<aggregate>>
        slug: WorkspaceSlug
        settings: WorkspaceSettings
        folder: Option~path~
    }
    class Conversation {
        <<aggregate>>
        id: ConversationId
        workspace: Option~WorkspaceSlug~
        title
        state: ConversationState
        provider
        model
        cost_micros: u64
    }
    class ConversationState {
        <<enum>>
        YourTurn
        Working
        NeedsYou
        Ended
    }
    class Turn {
        <<entity>>
        id: RunId
        status: TurnStatus
    }
    class Message {
        <<entity>>
        role: Role
        status: MessageStatus
        blocks: Block[]
    }
    class Block {
        <<value object>>
        Text
        Thinking
        ToolUse
        ToolResult
    }
    class Card {
        <<entity>>
        id: CardId
        owner
        tool_call_id
        turn_id: RunId
        body: CardBody
        status: CardStatus
        outcome: CardOutcome
    }
    class CardBody {
        <<value object>>
        Question
        BudgetPaused
        TurnFailed
        Plugin
    }
    class CardAnswer { <<value object>> }
    class ProviderEvent { <<event>> }

    Workspace "1" o-- "*" Conversation
    Conversation "1" o-- "*" Message
    Conversation "1" o-- "*" Turn
    Conversation "1" o-- "*" Card
    Conversation *-- ConversationState
    Message *-- Block
    Card *-- CardBody
    Card ..> CardAnswer : answered by
    Turn "1" ..> "*" Message : produces
```

`Block` and `CardBody` variants are abridged; see `message.rs` and `card.rs`. The cards are in [[Core tools and cards]], the manifest types in [[Plugin manifest]].

### The provider in three layers

`LayeredProvider<P, N, R>` is the `Provider` implementation in the core. It is generic over three layer traits, so only the Network layer does IO and the other two are pure and testable alone.

```mermaid
classDiagram
    direction LR
    class Provider { <<port>> }
    class LayeredProvider~P N R~ {
        <<adapter>>
        -name: String
        -prices: PriceTable
        -presentation: P
        -network: N
        -parsing: R
    }
    class Presentation {
        <<port layer>>
        +present(ModelRequest) Value
    }
    class Network {
        <<port layer>>
        +open(body) RawStream
    }
    class RawStream {
        <<port layer>>
        +next_frame() RawFrame
    }
    class Parsing {
        <<port layer>>
        +parser() Parser
    }
    class Parser {
        <<port layer>>
        +feed(RawFrame) ProviderEvent[]
        +finish() ProviderEvent[]
    }

    Provider <|.. LayeredProvider
    LayeredProvider o-- Presentation
    LayeredProvider o-- Network
    LayeredProvider o-- Parsing
    Network ..> RawStream : opens
    Parsing ..> Parser : creates
```

`LayeredProvider::stream()` returns a `LayeredStream`, the `EventStream` of this provider.

## papote-store-sqlite

`SqliteStore` implements `Store` over one SQLite connection (`open(path)`, `open_in_memory()`). A `ChangeSet` is written in one transaction. See [[Backend design]].

## papote-provider-anthropic

The three layers of [[Providers]] for Anthropic's HTTP API. `AnthropicProvider` is a type alias: `LayeredProvider<AnthropicPresentation, AnthropicNetwork, AnthropicParsing>`. `AnthropicNetwork` opens an `SseStream`; `AnthropicParser` turns its frames into `ProviderEvent`s.

## papote-provider-claude-code

Claude Code as a provider ([[Claude Code provider]]). `ClaudeCodeProvider` is an outside agent: it implements both `Provider` and `OutsideAgent`. Each segment of a turn is one `claude -p` process started through `papote-process`.

```mermaid
classDiagram
    direction LR
    class Provider { <<port>> }
    class OutsideAgent { <<port>> }
    class SegmentStream { <<port>> }
    class ClaudeCodeProvider {
        <<adapter>>
        -shared: Arc~Shared~
        +new(Config)
        +models() ModelOption[]
    }
    class Config {
        program: Option~path~
        data_dir
        prices: PriceTable
        start_timeout
        idle_timeout
        max_processes
    }
    class Shared {
        config: Config
        slots: Semaphore
        endpoint: OnceCell~Endpoint~
    }
    class Endpoint {
        loopback MCP server
        +start()
    }
    class Segment {
        child: Supervised
        route: Route
    }
    class Parser {
        +feed(line, now) Parsed[]
    }
    class Supervised

    Provider <|.. ClaudeCodeProvider
    OutsideAgent <|.. ClaudeCodeProvider
    SegmentStream <|.. Segment
    ClaudeCodeProvider *-- Shared
    Shared *-- Config
    Shared o-- Endpoint : started on first segment
    ClaudeCodeProvider ..> Segment : start() creates
    Segment o-- Endpoint
    Segment *-- Supervised : the claude process
    Segment *-- Parser
```

`Segment`, `Parser`, `Endpoint` and `Shared` are crate-private. The types a segment exchanges with the engine (`SegmentRequest`, `SegmentEvent`, `SessionStart`) are in `papote-core`'s `outside.rs`.

## papote-secret-store

`FileSecretStore` implements the core's `SecretStore` over one encrypted file, `secrets.json`, in the app data folder. Its key is held by a `KeyVault` (`OsVault`, or `MemoryVault` in tests) or wrapped by a master password. See [[Secrets]].

```mermaid
classDiagram
    direction LR
    class SecretStore { <<port>> }
    class KeyVault { <<trait>> }
    class FileSecretStore {
        <<adapter>>
        -path: PathBuf
        -vault: Arc~dyn KeyVault~
        -params: KdfParams
    }
    class OsVault
    class MemoryVault

    SecretStore <|.. FileSecretStore
    FileSecretStore o-- KeyVault
    KeyVault <|.. OsVault
    KeyVault <|.. MemoryVault
```

## papote-proxy

The proxy for plugin network access ([[Plugin sandbox]]). One loopback port speaks HTTP and SOCKS5. Each start of a plugin gets a random credential, and the credential says whose allowlist applies.

```mermaid
classDiagram
    direction LR
    class Proxy {
        -handle: ProxyHandle
        -task: JoinHandle
        +start(Report) Proxy
        +handle() ProxyHandle
    }
    class ProxyHandle {
        -address: SocketAddr
        -credentials: Arc~Credentials~
        +address()
        +credentials()
        +access(ws, plugin, network) ProxyAccess
    }
    class Credentials {
        -issued: Mutex~Vec~
        +issue(ws, plugin, network) String
        +issue_for_run(ws, owner, network)
        +withdraw(credential)
        +revoke(ws, plugin)
    }
    class Grant {
        workspace
        plugin: GrantOwner
        network: NetworkEntry[]
        watch: Option~RefusedHosts~
    }
    class RefusedHosts {
        +take() String[]
    }
    class Report {
        <<fn alias>>
    }
    class Activity

    Proxy *-- ProxyHandle
    ProxyHandle o-- Credentials
    Credentials "1" *-- "*" Grant
    Grant o-- RefusedHosts
    Proxy ..> Report : each connection
    Report ..> Activity : reports
```

## papote-process

The only crate that spawns processes. A `Spec` describes the command; `spawn` gives a `Supervised` child whose whole tree is killed on drop; `run` is the bounded one-shot form. Once the child has exited or been killed, `run` waits at most `OUTPUT_GRACE` (1 s, exported by the crate) for its output to end, then returns what it read with `Finished.cut` set: a process that left the tree may hold the pipes open for ever.

```mermaid
classDiagram
    class Spec {
        program
        args
        env
        cwd
        stdin: Io
        stdout: Io
        stderr: Io
        +new(program)
    }
    class Io { <<enum>> }
    class Supervised {
        +id()
        +take_stdin()
        +take_stdout()
        +take_stderr()
        +wait()
        +try_wait()
        +kill()
    }
    class Limits {
        timeout
        max_output
    }
    class Finished {
        status
        stdout
        stderr
        dropped
        cut
        +timed_out()
    }
    class ProcessError { <<enum>> }

    Spec *-- Io
    Spec ..> Supervised : spawn(spec)
    Spec ..> Finished : run(spec, Limits)
    Limits ..> Finished
    Supervised ..> ProcessError
```

## papote-plugin-host

`Host` implements the core's `PluginHost` port. It reads plugin folders into a `Catalog`, keeps one `Slot` per (workspace, plugin) and starts each plugin's process on demand; a `Client` speaks JSON-RPC over the process's stdio. See [[Plugin runtime]]. The diagram shows its internals; `Slot` and `SlotState` are crate-private.

```mermaid
classDiagram
    class Inner {
        catalog: Catalog
        sink: Arc~dyn EventSink~
        slots: Map~(WorkspaceSlug, key), Slot~
        timeouts: Timeouts
        version: String
    }
    class Catalog {
        +entries: Entry[]
        +load(dirs) (Catalog, warnings)
    }
    class Entry {
        dir
        folder
        manifest: Result~Manifest, String~
        +key()
    }
    class Slot {
        ws
        dir
        manifest
        state: SlotState
    }
    class SlotState {
        phase: PluginState
        error
        client: Arc~Client~
        tools
        values
        generation
    }
    class Client {
        +stderr: StderrTail
        +start(Spec, ...)
    }
    class StderrTail
    class Event {
        <<enum>>
        Notification
        Exited
    }
    class Timeouts
    class Supervised
    class EventSink { <<port>> }
    class Manifest

    Inner *-- Catalog
    Inner *-- Timeouts
    Inner o-- EventSink
    Inner "1" *-- "*" Slot
    Catalog "1" *-- "*" Entry
    Entry o-- Manifest
    Slot *-- SlotState
    SlotState o-- Client
    Client *-- StderrTail
    Client *-- Supervised : owns the process
    Client ..> Event : emits
```

## papote-plugin-runner

A binary, not a library. It runs a plugin's WebAssembly component with wasmtime and relays the plugin's JSON-RPC over stdio ([[Plugin sandbox]]). `papote-plugin-host` starts it for a `wasm` plugin, from beside the server's executable, with the configuration as the first stdin line. The `Broker` checks every file, network and program request against the plugin's grant.

```mermaid
classDiagram
    direction LR
    class State {
        wasi: WasiCtx
        http: WasiHttpCtx
        +limits: MemoryCap
        lines: Lines
        broker: Arc~Broker~
        timers: Timers
    }
    class Broker
    class MemoryCap
    class Timers
    class Lines

    State o-- Broker
    State *-- MemoryCap
    State o-- Timers
    State o-- Lines
```

Other modules: `compiled` (compiled-code cache, `--compile`), `config` (start configuration), `preopen` and `files` (the folders a plugin sees), `network` and `sockets`, `programs` and `child` (programs a plugin runs), `trash`, `timers`.

## papote-server

The `papote-server` binary and library: a WebSocket endpoint speaking JSON-RPC 2.0. `app(...)` is the composition root: it builds the `Hub`, the `Host`, the `PluginGateway` and the `Engine`, and returns the `App` the methods act on. `serve(...)` accepts connections on `127.0.0.1` and checks each handshake with a `Gate` (port, per-launch `Token`, allowed origins) before `hello`. The transport (topics, snapshots, patches) is in [[Backend design]].

```mermaid
classDiagram
    direction LR
    class App {
        +engine: Arc~Engine~
        +hub: Arc~Hub~
        +plugins: PluginGateway
        +activity: Arc~ActivityLog~
        +providers: Arc~ProviderAdmin~
        +call(conn, outbox, Request)
    }
    class Gate {
        port
        token: Token
        origins
    }
    class Token
    class Request
    class RpcError
    class Engine { <<service>> }
    class PluginGateway { <<service>> }
    class ProviderAdmin {
        -set: ProviderSet
        -detector: Detector
        -factory: ProviderFactory
    }
    class RealFactory
    class EngineError
    class PluginError
    class GatewayError

    App o-- Engine
    App *-- PluginGateway
    App o-- ProviderAdmin
    ProviderAdmin o-- RealFactory : ProviderFactory
    Gate *-- Token
    EngineError ..> RpcError : From
    PluginError ..> RpcError : From
    GatewayError ..> RpcError : From
    App ..> Request : handles
```

`ProviderAdmin` serves Settings › Providers & models: Detect, the default, and a `ProviderFactory` (`RealFactory`) that builds the Anthropic, Claude Code and demo providers into the engine's `ProviderSet`. `DemoProvider` is the key-less stand-in selected with `--provider demo`. The `Hub` is the `EventSink`.

## papote-app

The Tauri 2 half. It does not link `papote-server`: it starts the `papote-server` executable that sits beside it (a sidecar), with a fresh random `LaunchToken`, waits for its ready line, and hands the port and token to the shell. If the sidecar stops, a `RestartPolicy` decides whether and when to start it again. See [[Backend design]] and [[Boot screen]].

```mermaid
classDiagram
    direction LR
    class Handle {
        -status: watch Receiver~Status~
        -stop: Arc watch Sender
        +launch(wait) Launch
        +status() Status
        +shutdown(wait)
    }
    class Status {
        <<enum>>
        Starting
        Ready(Launch)
        Restarting
        GaveUp
        Stopped
    }
    class Launch {
        +port: u16
        +token: LaunchToken
    }
    class LaunchToken
    class Starter {
        <<port>>
        +start(token) (port, Running)
    }
    class Running {
        <<port>>
        +exited() String
        +stop(grace)
    }
    class RestartPolicy {
        delays
        max_failures
        healthy_after
    }
    class Next {
        <<enum>>
        RestartAfter
        GiveUp
    }

    Handle ..> Status : publishes
    Status o-- Launch
    Launch *-- LaunchToken
    Starter ..> Running : returns
    RestartPolicy ..> Next : decides
    Handle ..> RestartPolicy : supervise() uses
    Handle ..> Starter : supervise() uses
```

`supervise(...)` builds the loop and returns the `Handle` plus a future the caller spawns. `SidecarStarter` and `Sidecar` are the real `Starter` and `Running`; `Sidecar` owns a `Supervised` process from `papote-process`.

## papote-browser

The browser engine behind the Browser plugin ([[Browser plugin]]). It finds a Chromium-based browser, starts it headless on Papote's shared profile (or, since 2026-12-09, on a temporary profile when another browser holds the shared one: `profile.rs`, [[Browser plugin#The engine]]) with the debugging channel on a pipe (`CdpPipe`, no port), and stops it when idle. `Browser` implements the core's `BrowserSource` port.

```mermaid
classDiagram
    direction LR
    class BrowserSource { <<port>> }
    class Browser {
        <<adapter>>
        -service: BrowserService
    }
    class BrowserService {
        +start()
        +touch()
        +hold()
    }
    class EngineConfig
    class CdpPipe

    BrowserSource <|.. Browser
    Browser *-- BrowserService
    BrowserService o-- EngineConfig
    BrowserService ..> CdpPipe : start() gives
```

## papote-artifacts

The release tool: a library and the `papote-publish` binary that edit Papote's release repository, a TUF repository of static files. See [[Updates and distribution]]. Nothing in the running backend depends on it except `papote-server`, which links it to read the remote catalogue.

## papote-plugin-sdk

What a plugin backend links to speak the protocol. A backend implements the `Plugin` trait and exports it with `export_plugin!`; a `Server` serves its tools and handlers, and an `Outbox` carries its events. See [[Plugin runtime]].

```mermaid
classDiagram
    direction LR
    class Plugin {
        <<trait>>
        +tools() Value
        +call_tool(ToolCall, Outbox) ToolResult
        +handle(method, params, Outbox) Value
    }
    class Server~P~
    class Outbox
    class ToolCall
    class ToolResult

    Server o-- Plugin
    Plugin ..> ToolCall : receives
    Plugin ..> ToolResult : returns
    Plugin ..> Outbox : writes events
```

## papote-plugin-common

What the Rust and TypeScript plugins share, so each writes only what is its own. A plugin implements the small `Server` trait (its name, how its language server starts); `Session` is the LSP client of one started server, and `Backend` starts it on demand and holds the tools and handlers. `Host` and `Pipe` are traits over the runner, so the logic runs natively in tests. Plain Rust over `papote-plugin-sdk`.

```mermaid
classDiagram
    direction LR
    class Server { <<trait>> }
    class Backend~S~
    class Session~S~
    class Host { <<trait>> }
    class Pipe { <<trait>> }

    Backend o-- Session
    Backend ..> Server : S
    Session ..> Server : S
    Session o-- Host
    Host ..> Pipe : opens
```

## papote-guards

No types. Its `tests/guards.rs` enforces rules the compiler does not: `papote-core` depends on no IO crate, no source file exceeds 500 lines, and only `papote-process` spawns processes.

## Implementations of the ports

What implements each port. Test fakes live in `papote-core` behind the `fakes` feature, except those of `papote-app`, which are test-only.

| Port | Adapters (crate) | Test fake |
|---|---|---|
| `Store` | `SqliteStore` (papote-store-sqlite) | `MemoryStore` |
| `Provider` | `LayeredProvider` (papote-core), `ClaudeCodeProvider` (papote-provider-claude-code), `DemoProvider` (papote-server, demo) | `ScriptedProvider` |
| `OutsideAgent` | `ClaudeCodeProvider` (papote-provider-claude-code) | none |
| `SegmentStream` | `Segment` (papote-provider-claude-code, crate-private) | none |
| `EventStream` | `LayeredStream` (papote-core), `Words` (papote-server, demo) | `ScriptStream` |
| `PluginHost` | `Host` (papote-plugin-host), `NoPlugins` (papote-core) | `FakePlugins` |
| `SecretStore` | `FileSecretStore` (papote-secret-store), `NoStore` (papote-core) | `MemorySecretStore` |
| `BrowserSource` | `Browser` (papote-browser), `NoBrowser` (papote-core) | none |
| `LinkStore` | `SqliteStore` (papote-store-sqlite, `links.rs`), wrapped by `PublishingLinkStore` (papote-core) to publish the topic `mcpLinks` | `FakeLinkStore` |
| `McpClient` | `HttpMcpClient` (papote-mcp-client) | `FakeMcpClient` |
| `OAuthSignIn` | `HttpSignIn` (papote-mcp-client) | `FakeOAuthSignIn` |
| `LinkSecrets` | `SecretService` (papote-core, `secret_store/links.rs`) | `FakeLinkSecrets` |
| `LinkPlugins` | `ServerLinkPlugins` (papote-server, `mcp_links.rs`) | `FakeLinkPlugins` |
| `EventSink` | `Hub` (papote-server) | `RecordingSink` |
| `Clock` | `SystemClock` (papote-server) | `FakeClock` |
| `IdGen` | `UlidIds` (papote-server) | `CountingIds` |
| `Presentation` | `AnthropicPresentation` (papote-provider-anthropic) | none |
| `Network` | `AnthropicNetwork` (papote-provider-anthropic) | none |
| `RawStream` | `SseStream` (papote-provider-anthropic) | none |
| `Parsing` | `AnthropicParsing` (papote-provider-anthropic) | none |
| `Parser` | `AnthropicParser` (papote-provider-anthropic) | none |
| `Starter` (papote-app) | `SidecarStarter` | `Fake` |
| `Running` (papote-app) | `Sidecar` | `FakeRunning` |

Types not drawn (the cards' payload structs, the manifest and permissions types, view and topic types such as `Topic` and `PatchOp`, the RPC parameter structs) are left out for readability.
