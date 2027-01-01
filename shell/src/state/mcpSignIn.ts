// The OAuth sign-in of an MCP link, shared by every surface that offers it (Settings › MCP
// servers' row and page, the `link-mcp` card, a conversation's notice; wiki: External MCP servers
// › OAuth 2.1; mockups mcp-links/detail.html "A sign-in is running", notice.html).
//
// `mcp.signIn` answers the authorize address at once; the shell opens it in the system browser
// (https only, `openInSystemBrowser`: never the Browser tab). The link has no "signing in" status: the shell keeps "a sign-in is
// running" itself, from the link's status and `checkedAt` when it started, and ends it when the
// topic `mcpLinks` shows either change (connected, or needs sign-in with the failure's words), when
// the link is gone, or on Cancel. An address that cannot be opened cancels the sign-in at once.

import type { LinkStatus } from "@bindings/LinkStatus";
import type { McpLinkView } from "@bindings/McpLinkView";
import type { Timestamp } from "@bindings/Timestamp";
import { createStore, produce } from "solid-js/store";
import { readNotFound } from "../api/errorData";
import { RpcFailure, codes } from "../api/rpc";
import type { OpenResult } from "./external";
import { mcpRefusalOf } from "./mcpLinkRules";

/** One link's sign-in, as the surfaces draw it. */
export interface SignInEntry {
  /** `starting` while `mcp.signIn` is asked; `waiting` once the browser was opened. */
  phase: "idle" | "starting" | "waiting";
  /** The status and time of last check when it started: a change of either ends it. */
  from: { state: LinkStatus["state"]; checkedAt: Timestamp | null } | null;
  /** Why the last attempt could not start or open, in words; null when none. */
  error: string | null;
}

export interface SignInDeps {
  signIn: (link: string) => Promise<{ address: string }>;
  cancel: (link: string) => Promise<void>;
  open: (url: string) => Promise<OpenResult>;
  /** A locked secret store: the caller opens the unlock prompt. Answers whether the error was that. */
  locked: (error: unknown, workspace: string) => boolean;
  messageOf: (error: unknown) => string;
  /** The words for each failure the flow names itself. */
  words: SignInWords;
}

export interface SignInWords {
  notOauth: string;
  notFound: string;
  refused: string;
  openFailed: string;
  failed: (message: string) => string;
}

const IDLE: SignInEntry = { phase: "idle", from: null, error: null };

/** A failed `mcp.signIn` in words (the locked store is answered by the caller's prompt first). */
export function signInErrorText(error: unknown, words: SignInWords, messageOf: (error: unknown) => string): string {
  if (error instanceof RpcFailure) {
    if (error.code === codes.notFound && readNotFound(error.data) === "unknown-mcp-link") return words.notFound;
    if (error.code === codes.invalidParams) return words.notOauth;
  }
  // The server's words are for the person ("this server needs a client id: ask its owner for one").
  if (mcpRefusalOf(error)?.reason === "failed") return words.failed(messageOf(error));
  return messageOf(error);
}

/** Whether the view moved on from where the sign-in started: its status or time of check changed. */
export function signInEnded(from: NonNullable<SignInEntry["from"]>, view: McpLinkView | undefined): boolean {
  return view?.status.state !== from.state || view.checkedAt !== from.checkedAt;
}

export function createSignInFlow(deps: SignInDeps) {
  const [state, setState] = createStore<Record<string, SignInEntry>>({});

  const entry = (link: string): SignInEntry => state[link] ?? IDLE;
  /** Whether a sign-in of `link` is asked or waits for the browser. */
  const running = (link: string): boolean => entry(link).phase !== "idle";
  /** Whether any is: the topic is watched only then. */
  const anyRunning = (): boolean => Object.values(state).some((e) => e.phase !== "idle");

  function end(link: string, error: string | null = null): void {
    setState(link, { phase: "idle", from: null, error });
  }

  /** Starts (or restarts: the server's second sign-in replaces the first) the sign-in of `view`. */
  async function start(view: McpLinkView, workspace: string): Promise<void> {
    const link = view.id;
    if (entry(link).phase === "starting") return;
    // A copy: the view is a live proxy of the topic, and this is where the sign-in starts from.
    const from = { state: view.status.state, checkedAt: view.checkedAt };
    setState(link, { phase: "starting", from, error: null });
    let address: string;
    try {
      address = (await deps.signIn(link)).address;
    } catch (error) {
      const text = deps.locked(error, workspace) ? deps.messageOf(error) : signInErrorText(error, deps.words, deps.messageOf);
      end(link, text);
      return;
    }
    // Cancelled while the server answered: nothing opens.
    if (entry(link).phase !== "starting") return;
    const opened = await deps.open(address);
    if (opened === "refused" || opened === "failed") {
      end(link, opened === "refused" ? deps.words.refused : deps.words.openFailed);
      await deps.cancel(link).catch(() => undefined);
      return;
    }
    if (entry(link).phase === "starting") setState(link, "phase", "waiting");
  }

  /** Cancel: the server closes its listener; no sign-in running is no error. */
  async function cancel(link: string): Promise<void> {
    if (!running(link)) return;
    end(link);
    await deps.cancel(link).catch(() => undefined);
  }

  /** The topic's links: a sign-in whose link changed status or time of check, or is gone, ends. */
  function observe(views: readonly McpLinkView[]): void {
    setState(produce((s) => {
      for (const [link, e] of Object.entries(s)) {
        if (e.phase === "idle" || e.from === null) continue;
        if (signInEnded(e.from, views.find((v) => v.id === link))) s[link] = { ...IDLE };
      }
    }));
  }

  /** Forgets the last error of `link` (the person moved on). */
  function clearError(link: string): void {
    if (state[link]?.error) setState(link, "error", null);
  }

  return { state, entry, running, anyRunning, start, cancel, observe, clearError };
}

export type SignInFlow = ReturnType<typeof createSignInFlow>;


/**
 * What a conversation's notice about a link offers (mockup mcp-links/notice.html): **Sign in** for
 * an OAuth link that needs it, **Set token…** for a bearer or header one, **Review** for a
 * connected link with a tool not approved (the held-back notice); null when the link is not in
 * the topic or needs nothing. Read from the status, never from the notice's words.
 */
export type NoticeAction = "signIn" | "setToken" | "review";

export function noticeActionOf(view: McpLinkView | undefined): NoticeAction | null {
  if (view === undefined) return null;
  if (view.status.state === "needsSignIn") {
    if (view.auth === "oauth") return "signIn";
    return view.auth === "bearer" || view.auth === "header" ? "setToken" : null;
  }
  if (view.status.state === "connected" && view.tools.some((t) => !t.approved)) return "review";
  return null;
}
