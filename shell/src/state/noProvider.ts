// "No AI provider found" (mockup generic/no-provider*.html; wiki: Providers): the dialog Home
// shows after every boot while new conversations would start on the demo because nothing usable
// was found. Shown when `providers.list` says the default is the demo, nothing forces it
// (`PAPOTE_PROVIDER`, `--provider`), and none of Claude Code, the Anthropic API and Gemini CLI is available.
// Detect again is the Settings page's `providers.detect` (state/providers.ts). The dialog closes
// only on the person's word: Continue with the demo, Escape, the Settings link, or Start.

import type { ProviderProblem } from "@bindings/ProviderProblem";
import type { ProviderStatus } from "@bindings/ProviderStatus";
import type { ProvidersView } from "@bindings/ProvidersView";
import { createSignal, type Accessor } from "solid-js";
import { isLoopbackHost } from "../api/launch";
import { formatTime } from "./format";
import { createProvidersPage, type ProvidersDeps, type ProvidersPageState } from "./providers";
import { pt, type ProviderStringKey } from "./providerStrings";
import { withoutTrailingDots } from "./trailingDots";

/** The providers the dialog offers, in its order: the easiest first. */
export const NP_PROVIDERS = ["claude-code", "anthropic", "gemini-cli"] as const;
export type NpProvider = (typeof NP_PROVIDERS)[number];

/** Each one's official setup guide, opened as a web link (the Browser tab or the system browser). */
export const SETUP_GUIDES: Record<NpProvider, string> = {
  "claude-code": "https://docs.claude.com/en/docs/claude-code/setup",
  anthropic: "https://docs.claude.com/en/api/getting-started",
  "gemini-cli": "https://github.com/google-gemini/gemini-cli#readme",
};

function isOffered(id: string): id is NpProvider {
  return (NP_PROVIDERS as readonly string[]).includes(id);
}

/** The dialog's rows: Claude Code, the Anthropic API then Gemini CLI, those the view lists. */
export function offeredRows(view: ProvidersView): (ProviderStatus & { id: NpProvider })[] {
  return NP_PROVIDERS.flatMap((id) => view.providers.filter((p): p is ProviderStatus & { id: NpProvider } => p.id === id));
}

/** The provider new conversations now start on, when it is one the dialog offers; else the first of them available. */
export function usableProvider(view: ProvidersView): ProviderStatus | null {
  const rows = offeredRows(view).filter((p) => p.state === "available");
  return rows.find((p) => p.isDefault) ?? rows[0] ?? null;
}

/** Whether the dialog is due: the demo is the default, unforced, and nothing usable was found. */
export function needsProvider(view: ProvidersView): boolean {
  if (view.forcedBy !== null) return false;
  const used = view.providers.find((p) => p.isDefault);
  if (used !== undefined && used.kind !== "demo") return false;
  return usableProvider(view) === null;
}

/** What the dialog shows: as first shown, while Detect again runs, after it, or ready. */
export type NpPhase =
  | { kind: "first" }
  | { kind: "detecting" }
  | { kind: "again" }
  | { kind: "failed"; message: string }
  | { kind: "ready"; provider: ProviderStatus };

export function phaseOf(input: { view: ProvidersView; detecting: boolean; detected: boolean; error: string | null }): NpPhase {
  if (input.detecting) return { kind: "detecting" };
  const usable = usableProvider(input.view);
  if (usable !== null) return { kind: "ready", provider: usable };
  if (input.error !== null) return { kind: "failed", message: input.error };
  return input.detected ? { kind: "again" } : { kind: "first" };
}

/**
 * Where the server runs, as far as the shell can tell: detection runs there, with its environment
 * (wiki: Deployment, "never assume the same machine"), so the setup lines say where to act.
 * `host` is named when known.
 */
export type ServerPlace = { kind: "local" } | { kind: "remote"; host: string | null };

export const LOCAL_SERVER: ServerPlace = { kind: "local" };

const isLoopback = isLoopbackHost;

/** The longest host name a server's `hello` may add to its address in the dialog. */
const MAX_HELLO_NAME = 64;

/**
 * Local when the Tauri app started the server as its sidecar, or when the connection address
 * (`host`, from the launch url) is loopback; remote otherwise. A remote server is named by the address
 * the shell connects to, with the host name its `hello` gave (`helloHost`) after it in parentheses
 * when it differs (a server can claim any name); locality never depends on the host name. A launch that
 * says `remote` (the app connected to a saved remote backend) is remote even at a loopback address:
 * that is an SSH tunnel to another machine's server.
 */
export function serverPlace(input: { sidecar: boolean; host: string | null; helloHost?: string | null; remote?: boolean }): ServerPlace {
  if (input.sidecar) return LOCAL_SERVER;
  const address = input.host?.trim() ?? "";
  if (input.remote !== true && address !== "" && isLoopback(address)) return LOCAL_SERVER;
  // Named by the address the shell connects to: the server's own `hello` can claim any name. What
  // it says follows in parentheses when it differs.
  const named = (input.helloHost?.trim() ?? "").slice(0, MAX_HELLO_NAME);
  if (address === "") return { kind: "remote", host: named === "" ? null : named };
  const differs = named !== "" && named.toLowerCase() !== address.toLowerCase();
  return { kind: "remote", host: differs ? `${address} (${named})` : address };
}

/**
 * How to set a provider up, by where the server runs and what is wrong with it. Claude Code and
 * Gemini CLI have a line per problem they can have, the Anthropic API one for a locked secret
 * store; no problem (or one that is not theirs) gives their "not found" or "no key" line.
 */
export function howKey(id: NpProvider, place: ServerPlace, problem: ProviderProblem | null = null): ProviderStringKey {
  const suffix = place.kind === "local" ? "" : ".remote";
  if (id === "claude-code" && (problem === "too-old" || problem === "not-signed-in" || problem === "check-failed")) {
    return `np.how.claude-code.${problem}${suffix}`;
  }
  if (id === "gemini-cli" && problem === "not-signed-in") return `np.how.gemini-cli.not-signed-in${suffix}`;
  if (id === "anthropic" && problem === "locked") return `np.how.anthropic.locked${suffix}`;
  return `np.how.${id}${suffix}`;
}

/** The note on what Detect again sees and what needs a restart, by where the server runs. */
export function envKey(place: ServerPlace): ProviderStringKey {
  return place.kind === "local" ? "np.env" : "np.env.remote";
}

/** "the server (host)", or "the server's machine" when its host is unknown; empty when local. */
export function serverWords(place: ServerPlace): string {
  if (place.kind === "local") return "";
  return place.host === null ? pt("np.server") : pt("np.server.named", { host: place.host });
}

/** A time of day, "14:02", in the locale. `at` in milliseconds. */
export function clockTime(at: number, locale?: string): string {
  return formatTime(at, locale);
}

/** The status line above the actions. */
export function statusLine(phase: NpPhase, detectedAt: number | null, place: ServerPlace, locale?: string): string {
  const time = detectedAt === null ? "" : clockTime(detectedAt, locale);
  switch (phase.kind) {
    case "detecting": return pt("np.detecting");
    case "failed": return pt("detect.failed", { error: withoutTrailingDots(phase.message.trim()) });
    case "again": return pt("np.again", { time });
    case "ready":
      switch (phase.provider.id) {
        case "claude-code": return pt("np.found.claude-code", { time });
        case "gemini-cli": return pt("np.found.gemini-cli", { time });
        default: return pt("np.found", { time, provider: phase.provider.label });
      }
    case "first":
      if (detectedAt === null) return pt("np.checkedNever");
      return pt(place.kind === "local" ? "np.checked" : "np.checked.remote", { time });
  }
}

/** "on your Claude subscription", "pay as you go, with an API key". */
export function kindLine(id: string): string | null {
  return isOffered(id) ? pt(`np.kind.${id}`) : null;
}

export interface NoProvider {
  /** Whether the dialog is open. */
  open: Accessor<boolean>;
  /** The Settings page's state: the view, Detect's busy flag and its failure. */
  state: ProvidersPageState;
  phase: () => NpPhase | null;
  /** Lists the providers once per session, until one answer has decided whether to open. */
  start: () => void;
  detect: () => void;
  /** A list the server pushed (`providers.changed`): a provider found elsewhere turns the dialog to ready. */
  take: (view: ProvidersView) => void;
  /** Continue with the demo, Escape, the Settings link, Start: closed for this session. */
  close: () => void;
}

/** The dialog's state; `deps` are the Settings page's calls. */
export function createNoProvider(deps: ProvidersDeps): NoProvider {
  const [open, setOpen] = createSignal(false);
  const [detected, setDetected] = createSignal(false);
  let decided = false;
  /** The first list to arrive, asked or pushed, decides whether the dialog opens. */
  const decide = (view: ProvidersView) => {
    if (decided) return;
    decided = true;
    setOpen(needsProvider(view));
  };
  const page = createProvidersPage({
    ...deps,
    list: () => deps.list().then((view) => {
      decide(view);
      return view;
    }),
  });
  const s = page.state;
  return {
    open,
    state: s,
    phase: () => {
      const view = s.view;
      if (view === null) return null;
      const error = s.actionError?.kind === "detect" ? s.actionError.message : null;
      return phaseOf({ view, detecting: s.busy?.kind === "detect", detected: detected(), error });
    },
    start: () => { if (!decided) page.load(); },
    detect: () => {
      setDetected(true);
      page.detect();
    },
    take: (view) => {
      decide(view);
      page.take(view);
    },
    close: () => { setOpen(false); },
  };
}
