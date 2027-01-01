// The `link-mcp` card's flow while it waits (wiki: External MCP servers › The card `link-mcp`;
// mockup mcp-links/card.html): the sign-in kind the person picks, the header name, the local
// address ticked, the last Test, the tools ticked, the errors by field, and what Link sends.
//
// Nothing is contacted before Test or Link. **Link** of a new link tests first when no Test with
// the fields as they are connected, then answers with the tools that Test listed, ticked. A Link
// that fails (a field, an unconfirmed address, the server, a locked store) keeps the card pending
// with the words by their field. The secret is never in this store: the caller reads it from its
// field for each request. OAuth has no Test (no token before the sign-in): Link saves the link
// with no tool, needing sign-in, and the person signs in from the settled card or its page.

import type { CardAnswer } from "@bindings/CardAnswer";
import type { CardOutcome } from "@bindings/CardOutcome";
import type { DraftTest } from "@bindings/DraftTest";
import type { LinkAuth } from "@bindings/LinkAuth";
import type { LinkDraft } from "@bindings/LinkDraft";
import type { LinkMcpData } from "@bindings/LinkMcpData";
import type { LinkMcpOutcome } from "@bindings/LinkMcpOutcome";
import type { LocalAddress } from "@bindings/LocalAddress";
import { createStore, produce } from "solid-js/store";
import { RpcFailure, codes } from "../api/rpc";
import { testStateOf, type TestState } from "./mcpAddFlow";
import { draftOf, invalidFieldOf, mcpRefusalOf, takesSecret } from "./mcpLinkRules";

/** Where a refusal is shown: by its field, by the local confirmation, or on the card. */
export type CardErrorKey = "headerName" | "secret" | "local" | "form";

export interface LinkCardState {
  auth: LinkAuth;
  headerName: string;
  /** The person ticked *Connect to <address> …* for the address shown. */
  localConfirmed: boolean;
  /** An address a Test asked to confirm (a name that resolved to one), when the card's data had none. */
  asked: LocalAddress | null;
  test: TestState;
  /** The tools of the connected Test, by the name Papote offers, ticked or not. */
  ticked: Record<string, boolean>;
  errors: Partial<Record<CardErrorKey, string>>;
  busy: "test" | "link" | "decline" | null;
  /** An answer was taken: the card stays busy until the patch settles it. */
  taken: boolean;
}

export interface LinkCardDeps {
  test: (draft: LinkDraft) => Promise<DraftTest>;
  answer: (answer: CardAnswer) => Promise<void>;
  /** A locked secret store: the caller opens the unlock prompt. Answers whether the error was that. */
  locked: (error: unknown) => boolean;
  messageOf: (error: unknown) => string;
  /** The sign-in kind the person picked before (kept by the caller); none: the card's guess. */
  keptAuth?: LinkAuth | null;
  /** Told each sign-in kind the person picks, to keep it. */
  onAuth?: (auth: LinkAuth) => void;
}

/** The outcome of a `link-mcp` card, read; null for another shape. */
export function linkMcpOutcomeOf(outcome: CardOutcome | null): LinkMcpOutcome | null {
  if (outcome === null || !("decision" in outcome) || !("tools" in outcome) || "alsoAdded" in outcome) return null;
  const d: unknown = outcome.decision;
  return d === "linked" || d === "declined" || d === "failed" ? outcome : null;
}

/** The address the person is asked to confirm: the card's, else the one a Test met. */
export function localOf(data: LinkMcpData, state: Pick<LinkCardState, "asked">): LocalAddress | null {
  return data.local ?? state.asked;
}

/** The draft Link and Test send: the card's id, name and address, the person's sign-in and tick. */
export function cardDraft(data: LinkMcpData, state: LinkCardState, secret: string): LinkDraft {
  const local = localOf(data, state);
  return draftOf(
    {
      id: data.id,
      name: data.name,
      url: data.url,
      auth: state.auth,
      headerName: state.headerName,
      localAddress: state.localConfirmed && local !== null ? local.address : null,
      timeout: "",
      clientId: "",
    },
    secret,
  );
}

/** Where a `-32602` of Link or Test is shown: the local confirmation, a sign-in field, or the card. */
export function errorKeyOf(error: unknown): CardErrorKey {
  const field = invalidFieldOf(error);
  // Without a named field, an unconfirmed address is told in words.
  if (field === null && error instanceof RpcFailure && error.code === codes.invalidParams && /confirmation|localconfirmed/i.test(error.message)) return "local";
  if (field === "localAddress") return "local";
  // id and name have no field on the card, nor does tools: they show at card level.
  return field === "headerName" || field === "secret" ? field : "form";
}

export function createLinkCard(data: () => LinkMcpData, deps: LinkCardDeps) {
  const first = data();
  const [state, setState] = createStore<LinkCardState>({
    // The agent's guess is where the choice starts; only what the person leaves picked counts.
    auth: deps.keptAuth ?? first.auth,
    headerName: "",
    localConfirmed: false,
    asked: null,
    test: { kind: "idle" },
    ticked: {},
    errors: {},
    busy: null,
    taken: false,
  });

  /** The last Test no longer speaks for the card. */
  const stale = (s: LinkCardState) => {
    if (s.test.kind !== "testing") s.test = { kind: "idle" };
    s.ticked = {};
  };

  function setAuth(auth: LinkAuth): void {
    setState(produce((s) => {
      s.auth = auth;
      stale(s);
      s.errors = {};
    }));
    deps.onAuth?.(auth);
  }

  function setHeaderName(name: string): void {
    setState(produce((s) => {
      s.headerName = name;
      stale(s);
      delete s.errors.headerName;
      delete s.errors.form;
    }));
  }

  function secretChanged(): void {
    setState(produce((s) => {
      stale(s);
      delete s.errors.secret;
      delete s.errors.form;
    }));
  }

  function confirmLocal(on: boolean): void {
    setState(produce((s) => {
      s.localConfirmed = on;
      delete s.errors.local;
    }));
  }

  function tick(tool: string, on: boolean): void {
    setState("ticked", tool, on);
  }

  /** Puts a failure by its field or on the card; a locked store opens the unlock prompt. */
  function fail(error: unknown): void {
    if (deps.locked(error)) {
      setState("errors", "form", deps.messageOf(error));
      return;
    }
    const refusal = mcpRefusalOf(error);
    if (refusal?.reason === "needs-confirmation") {
      setState(produce((s) => {
        if (data().local === null) s.asked = refusal.local;
        s.localConfirmed = false;
      }));
      return;
    }
    setState("errors", errorKeyOf(error), deps.messageOf(error));
  }

  /** Runs a Test; answers whether it connected. */
  async function runTest(secret: string): Promise<boolean> {
    setState(produce((s) => { s.test = { kind: "testing" }; s.errors = {}; }));
    try {
      const next = testStateOf(await deps.test(cardDraft(data(), state, secret)));
      setState(produce((s) => {
        if (next.kind === "confirm") {
          if (data().local === null) s.asked = next.local;
          s.localConfirmed = false;
          s.test = { kind: "idle" };
        } else {
          s.test = next;
        }
        // Every tool comes back off: the card shows them on, for the person to untick.
        s.ticked = next.kind === "connected" ? Object.fromEntries(next.result.tools.map((t) => [t.name, true])) : {};
      }));
      return next.kind === "connected";
    } catch (error) {
      setState("test", { kind: "idle" });
      fail(error);
      return false;
    }
  }

  async function test(secret: string): Promise<void> {
    if (state.busy !== null || state.taken || !testable()) return;
    setState("busy", "test");
    try {
      await runTest(secret);
    } finally {
      setState("busy", null);
    }
  }

  /** A local address is shown and not ticked: Link stays off. */
  const needsTick = () => localOf(data(), state) !== null && !state.localConfirmed;

  async function send(answer: CardAnswer): Promise<void> {
    try {
      await deps.answer(answer);
      setState("taken", true);
    } catch (error) {
      fail(error);
    }
  }

  async function link(secret: string): Promise<void> {
    if (state.busy !== null || state.taken || needsTick()) return;
    const local = localOf(data(), state) !== null ? { localConfirmed: true } : {};
    if (data().existing) {
      setState(produce((s) => { s.busy = "link"; s.errors = {}; }));
      try {
        await send({ kind: "link-mcp", choice: "link", ...local });
      } finally {
        setState("busy", null);
      }
      return;
    }
    setState(produce((s) => { s.busy = "link"; s.errors = {}; }));
    try {
      if (!testable()) {
        // Saved needing sign-in, with no tool: they are read once the person signs in.
        await send({ kind: "link-mcp", choice: "link", draft: cardDraft(data(), state, ""), tools: [], ...local });
        return;
      }
      if (state.test.kind !== "connected" && !(await runTest(secret))) return;
      if (state.test.kind !== "connected") return;
      const tools = state.test.result.tools.map((t) => t.name).filter((name) => state.ticked[name] === true);
      await send({ kind: "link-mcp", choice: "link", draft: cardDraft(data(), state, secret), tools, ...local });
    } finally {
      setState("busy", null);
    }
  }

  async function decline(reason: string): Promise<void> {
    if (state.busy !== null || state.taken) return;
    const r = reason.trim();
    setState(produce((s) => { s.busy = "decline"; s.errors = {}; }));
    try {
      await send(r === "" ? { kind: "link-mcp", choice: "decline" } : { kind: "link-mcp", choice: "decline", reason: r });
    } finally {
      setState("busy", null);
    }
  }

  /** Whether Test is offered: not for OAuth, which has no token before its sign-in. */
  const testable = () => state.auth !== "oauth";

  /** The secret field is drawn: a sign-in kind that takes one, on a new link. */
  const showsSecret = () => !data().existing && takesSecret(state.auth);

  return { state, setAuth, setHeaderName, secretChanged, confirmLocal, tick, test, link, decline, needsTick, showsSecret, testable };
}

export type LinkCard = ReturnType<typeof createLinkCard>;
