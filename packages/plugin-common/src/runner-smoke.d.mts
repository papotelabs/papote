/** The runner's executable, or its command followed by arguments (`["node", "fake-runner.mjs"]`). */
export type RunnerCommand = string | string[];

export type Check = (name: string, ok: boolean, detail?: string) => void;

export interface Lab {
  /** The lab folder. */
  dir: string;
  /** Joins path parts under the lab folder. */
  p: (...parts: string[]) => string;
  /** Deletes the lab folder. */
  remove: () => void;
}

export interface Checker {
  /** Prints `ok   name`, or `FAIL name: detail`, and counts the failure. */
  check: Check;
  /** How many checks failed so far. */
  readonly failed: number;
}

export interface StartConfigOptions {
  /** The workspace folder the plugin is granted: relative to the lab, and its guest path. Default `ws` at `/workspace`. */
  grant?: { folder: string; guest: string };
  network?: unknown[];
  programs?: { name: string; path: string | null }[];
  secrets?: string[];
  handlerCallMs?: number;
  proxy?: { address: string; credential: string };
}

export interface RunnerReply {
  result?: unknown;
  error?: { code: number; message: string };
}

export interface RunnerMessage {
  jsonrpc?: string;
  id?: number;
  method?: string;
  params?: unknown;
  result?: unknown;
  error?: { code: number; message: string };
}

export interface SessionOptions {
  runner: RunnerCommand;
  /** The start configuration, written as the first stdin line. */
  config: object;
  /** What the runner's `settings.get` answers, and the `initialize` settings. */
  settings: object;
  /** How long `request` waits for a line from the runner, unless the request gives its own limit. */
  timeoutMs: number;
  /** Answers the runner's requests other than `settings.get`; undefined is the error -32601. */
  onRequest?: (method: string, params: unknown) => RunnerReply | undefined;
}

export interface Session {
  /**
   * Sends a request and resolves with the message that answers it; rejects when the runner is silent
   * for `timeoutMs` (default: the session's) or ends.
   */
  request: (method: string, params: unknown, timeoutMs?: number) => Promise<RunnerMessage>;
  notify: (method: string, params: unknown) => void;
  initialize: () => Promise<RunnerMessage>;
  /** `tools/call`: the first text of the answer ("" when none), and whether it is an error. */
  callTool: (name: string, toolArguments: unknown, meta?: unknown) => Promise<{ text: string; isError: boolean }>;
  /** The notifications the runner sent, in order. */
  notifications: RunnerMessage[];
  /** What the runner wrote on stderr so far. */
  readonly stderr: string;
  /** How many `settings.get` the runner sent. */
  readonly settingsAsked: number;
  /** Ends the runner's stdin and waits for it to exit; kills it after `graceMs` (10 s by default). */
  stop: (graceMs?: number) => Promise<void>;
}

/** The runner Cargo builds in the repository's target folder. Throws when cargo cannot say where. */
export function defaultRunnerPath(): string;

/** The absolute path of the program `name` on PATH (PATHEXT on Windows), or undefined. */
export function findProgram(name: string): string | undefined;

/** A temp folder named from `prefix` with `ws`, `app/data`, `app/cache`, `app/compiled` and `extraFolders`. */
export function createLab(prefix: string, extraFolders?: string[]): Lab;

/** A printer of checks that counts its failures. */
export function createChecker(): Checker;

/** Runs `--compile` of `component` into the lab for `plugin`, records the "compile" check, and says whether it passed. */
export function compile(options: { runner: RunnerCommand; component: string; lab: Lab; plugin: string; check: Check }): boolean;

/** The start configuration of `plugin`'s `component` in `lab`, with the shared defaults and `options` over them. */
export function startConfig(lab: Lab, plugin: string, component: string, options?: StartConfigOptions): Record<string, unknown>;

/** Starts the runner with `config` and speaks JSON-RPC with it, answering its own requests. */
export function startSession(options: SessionOptions): Session;
